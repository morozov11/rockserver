"""Shared lifecycle, cleanup and queue plumbing for one active recording."""

import asyncio
import hashlib
import logging

from . import media, protocol

_LOGGER = logging.getLogger(__name__)

SENTINEL = object()
CHUNK_QUEUE_SIZE = 32


class RecordingFailure(Exception):
    """Internal bounded failure raised by a recording worker."""

    def __init__(self, code):
        super().__init__(code)
        self.code = protocol.bound_code(code)


class BaseRecording:
    """One recording with a bounded chunk queue and executor-backed I/O."""

    def __init__(self, manager, request):
        self.manager = manager
        self.request = request
        self.id = request.recording_id
        self.mode = request.storage_mode
        self.output_format = request.output_format
        self.relative_path = request.relative_path
        self.queue = asyncio.Queue(maxsize=manager.chunk_queue_size)
        self.state = "streaming"
        self.next_seq = 0
        self.finish_info = None
        self.task = None
        self.helper_tasks = set()
        self.final_path = None
        self.part_path = None
        self.directory = None
        self.file = None
        self._open_task = None
        self.proc = None
        self.stdout_task = None
        self.stderr_task = None
        self.committed = False
        self.commit_task = None
        self.discard_after_commit = False
        self.reported = False
        self.suppress_error = False
        self._cleaning = False
        self._cleaned = False
        self.written = 0
        self.hasher = hashlib.sha256()
        self.last_disk_check = 0

    def start(self):
        """Schedule the per-recording worker task."""
        self.task = asyncio.create_task(self._run_wrapper())

    def enqueue_chunk(self, payload):
        """Queue one binary chunk without waiting; returns ``False`` on overflow."""
        try:
            self.queue.put_nowait(payload)
            return True
        except asyncio.QueueFull:
            return False

    def enqueue_finish(self, info):
        """Record finish metadata and append the end-of-stream sentinel in order."""
        if self.state != "streaming":
            return False
        self.finish_info = info
        self.state = "finishing"
        try:
            self.queue.put_nowait(SENTINEL)
        except asyncio.QueueFull:
            task = asyncio.create_task(self.queue.put(SENTINEL))
            self.helper_tasks.add(task)
            task.add_done_callback(self._helper_done)
        return True

    def _helper_done(self, task):
        self.helper_tasks.discard(task)
        if not task.cancelled():
            try:
                task.exception()
            except asyncio.CancelledError:
                pass

    async def _run_wrapper(self):
        """Run one recording worker and report a bounded failure once."""
        code = None
        try:
            await self._run()
        except asyncio.CancelledError:
            await self._cleanup()
            raise
        except RecordingFailure as error:
            code = protocol.bound_code(error.code)
        except Exception as error:
            _LOGGER.warning("RockServer bridge recording worker failed (%s)", type(error).__name__)
            code = "internal_error"
        else:
            return
        self.state = "failed"
        self.manager.forget(self)
        await self._cleanup()
        if not self.suppress_error:
            self.manager.report_error(self, code)

    async def _run(self):
        raise NotImplementedError

    async def _prepare_target(self):
        """Resolve the safe media target and open the ``.part`` file."""
        try:
            resolved = await asyncio.to_thread(
                media.prepare_target, self.manager.media_root, self.relative_path, self.output_format
            )
        except media.MediaError as error:
            raise RecordingFailure(error.code) from error
        self.final_path = resolved.final_path
        self.part_path = resolved.part_path
        self.directory = resolved.directory
        open_task = asyncio.create_task(asyncio.to_thread(media.open_part_file, resolved.part_path))
        self._open_task = open_task
        try:
            self.file = await asyncio.shield(open_task)
        except asyncio.CancelledError:
            # Keep the task referenced: cleanup awaits it, closes any returned file and
            # unlinks the .part so cancellation during thread open cannot orphan a fd/path.
            raise
        except media.MediaError as error:
            self._open_task = None
            raise RecordingFailure(error.code) from error
        except Exception as error:
            self._open_task = None
            raise RecordingFailure("io_error") from error
        self._open_task = None
        return resolved

    async def _maybe_check_disk(self):
        """Check the free-space reserve periodically while writing."""
        if self.written - self.last_disk_check < media.DISK_CHECK_INTERVAL_BYTES:
            return
        self.last_disk_check = self.written
        try:
            await asyncio.to_thread(media.ensure_space, str(self.directory))
        except media.MediaError as error:
            raise RecordingFailure(error.code) from error

    async def _send_ready(self, byte_size, sha256, duration_ms):
        """Publish the validated ready report and enter the ready state."""
        if not protocol.valid_report_fields(byte_size, duration_ms):
            raise RecordingFailure("invalid_output")
        self.state = "ready"
        try:
            await self.manager.send(
                protocol.ready_frame(self.id, byte_size, sha256, duration_ms)
            )
        except asyncio.CancelledError:
            raise
        except Exception as error:
            self.state = "failed"
            raise RecordingFailure("send_failed") from error

    async def abort(self):
        """Cancel the worker, kill subprocesses and remove this ``.part`` only."""
        self.suppress_error = True
        if self.state != "committing":
            self.state = "aborted"
        self.manager.forget(self)
        task = self.task
        if task is not None and not task.done():
            if not self._cleaning:
                task.cancel()
            await asyncio.gather(task, return_exceptions=True)
        await self._cleanup()

    async def _cleanup(self):
        """Idempotently kill ffmpeg, close pipes/files and unlink ``.part``."""
        if self._cleaned:
            return
        self._cleaning = True
        try:
            current = asyncio.current_task()
            for task in list(self.helper_tasks):
                if task is not current and not task.done():
                    task.cancel()
            proc = self.proc
            if proc is not None:
                try:
                    if proc.stdin is not None:
                        proc.stdin.close()
                except Exception:
                    pass
                if proc.returncode is None:
                    try:
                        proc.kill()
                    except (ProcessLookupError, OSError):
                        pass
            pump_tasks = [self.stdout_task, self.stderr_task]
            tasks = [
                task for task in list(self.helper_tasks) + pump_tasks
                if task is not None and task is not current and not task.done()
            ]
            for task in tasks:
                task.cancel()
            if tasks:
                await asyncio.gather(*tasks, return_exceptions=True)
            self.helper_tasks.clear()
            self.stdout_task = None
            self.stderr_task = None
            if proc is not None and proc.returncode is None:
                try:
                    await asyncio.wait_for(proc.wait(), 2.0)
                except asyncio.TimeoutError:
                    try:
                        proc.kill()
                    except (ProcessLookupError, OSError):
                        pass
                    try:
                        await asyncio.wait_for(proc.wait(), 2.0)
                    except (asyncio.TimeoutError, OSError):
                        pass
                except OSError:
                    pass
            open_task = self._open_task
            self._open_task = None
            if open_task is not None:
                try:
                    opened = await open_task
                except asyncio.CancelledError:
                    opened = None
                except Exception:
                    opened = None
                if opened is not None:
                    if self.file is None:
                        self.file = opened
                    else:
                        await asyncio.to_thread(media.close_file_quiet, opened)
            file_handle = self.file
            self.file = None
            if file_handle is not None:
                await asyncio.to_thread(media.close_file_quiet, file_handle)
            if self.part_path is not None and not self.committed:
                await asyncio.to_thread(media.unlink_quiet, self.part_path)
        finally:
            self._cleaned = True
            self._cleaning = False
        self.manager.forget(self)
