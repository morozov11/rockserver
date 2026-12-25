"""Bounded cancellation and background cleanup for recording commits."""

import asyncio
import logging

from . import media

_LOGGER = logging.getLogger(__name__)


async def await_cleanup_after_cancel(coroutine):
    """Run cleanup to completion while absorbing repeated task cancellations."""
    task = asyncio.create_task(coroutine)
    while not task.done():
        try:
            await asyncio.shield(task)
        except asyncio.CancelledError:
            # Preserve the original cancellation for re-raise in _commit but
            # never abandon shielded cleanup halfway through.
            continue
        except Exception:
            break
    if task.done() and not task.cancelled():
        try:
            task.exception()
        except Exception:
            pass


def _observer_done(manager, task):
    manager._commit_observers.discard(task)
    if task.cancelled():
        return
    try:
        task.exception()
    except asyncio.CancelledError:
        pass


def spawn_commit_observer(manager, rec, commit_io):
    """Track a background observer that settles a timed-out cancelled commit.

    The observer is independent of connection close budgets so a hung/shielded
    disk thread can never publish an orphan final after close.
    """

    async def observe():
        try:
            try:
                await asyncio.shield(commit_io)
            except media.MediaError as error:
                await manager._cleanup_commit_failure(rec, error.code)
            except asyncio.CancelledError:
                await manager._cleanup_commit_failure(rec, "commit_failed")
            except Exception:
                await manager._cleanup_commit_failure(rec, "commit_failed")
            else:
                await manager._rollback_published(rec)
        except Exception as error:
            _LOGGER.warning(
                "RockServer bridge commit observer failed (%s)", type(error).__name__
            )

    task = asyncio.create_task(observe())
    manager._commit_observers.add(task)
    task.add_done_callback(lambda done: _observer_done(manager, done))


async def settle_cancelled_commit(manager, rec, commit_io, grace_seconds):
    """Wait a bounded grace period for a shielded commit, then hand off cleanup."""
    loop = asyncio.get_running_loop()
    deadline = loop.time() + grace_seconds
    while True:
        remaining = deadline - loop.time()
        if remaining <= 0:
            spawn_commit_observer(manager, rec, commit_io)
            return
        try:
            await asyncio.wait_for(asyncio.shield(commit_io), timeout=remaining)
        except asyncio.TimeoutError:
            spawn_commit_observer(manager, rec, commit_io)
            return
        except asyncio.CancelledError:
            # A repeated cancellation must not cancel commit_io or skip
            # rollback/cleanup; keep waiting until the bounded grace deadline.
            continue
        except media.MediaError as error:
            await await_cleanup_after_cancel(
                manager._cleanup_commit_failure(rec, error.code)
            )
            return
        except Exception:
            await await_cleanup_after_cancel(
                manager._cleanup_commit_failure(rec, "commit_failed")
            )
            return
        else:
            await await_cleanup_after_cancel(manager._rollback_published(rec))
            return
