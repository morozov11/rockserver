"""Commit acknowledgement, rollback and cancellation safety tests."""

import asyncio
import hashlib
import sys
import threading
import time
import unittest
import uuid
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
from support import media, recordings
from recording_support import RecordingTestCase, wait_until


def rid(index):
    return str(uuid.UUID(int=index))


class CommitSafetyTests(RecordingTestCase):
    async def prepare_ready(self, harness, recording_id, relative, payload):
        final_path = self.media_root / relative
        part_path = final_path.with_name(final_path.name + ".part")
        digest = hashlib.sha256(payload).hexdigest()
        harness.start(recording_id, relative)
        harness.chunk(recording_id, 0, payload)
        harness.finish(
            recording_id, source_duration_ms=30000,
            expected_byte_size=len(payload), expected_sha256=digest,
        )
        await harness.wait_for(lambda sent: any(
            item.get("type") == "recording.ready"
            and item.get("recording_id") == recording_id for item in sent
        ))
        return final_path, part_path

    async def test_successful_committed_send_keeps_final_despite_late_flags(self):
        harness = self.harness()
        recording_id = rid(800)
        payload = b"successful-commit-payload"
        final_path, part_path = await self.prepare_ready(
            harness, recording_id, "recordings/commit/success.mp3", payload
        )
        original_send = harness.manager.send
        entered = asyncio.Event()
        release = asyncio.Event()

        async def slow_send(frame):
            if frame.get("type") == "recording.committed":
                entered.set()
                await release.wait()
            await original_send(frame)

        harness.manager.send = slow_send
        harness.commit(recording_id)
        await wait_until(entered.is_set, message="committed send entered")
        self.assertTrue(final_path.exists())
        harness.discard(recording_id, "timeout")
        harness.manager.begin_closing()
        release.set()
        committed = await harness.wait_type("recording.committed")
        self.assertEqual(committed["recording_id"], recording_id)
        await wait_until(lambda: harness.manager.active_count == 0)
        self.assertTrue(final_path.exists())
        self.assertEqual(final_path.read_bytes(), payload)
        self.assertFalse(part_path.exists())
        harness.discard(recording_id, "late")
        self.assertTrue(final_path.exists())

    async def test_committed_send_error_rolls_back_final_and_cleans_part(self):
        harness = self.harness()
        recording_id = rid(801)
        payload = b"failed-send-payload"
        final_path, part_path = await self.prepare_ready(
            harness, recording_id, "recordings/commit/fail-send.mp3", payload
        )
        original_send = harness.manager.send

        async def failing_send(frame):
            if frame.get("type") == "recording.committed":
                raise ConnectionError("send failed")
            await original_send(frame)

        harness.manager.send = failing_send
        harness.commit(recording_id)
        await wait_until(
            lambda: harness.manager.active_count == 0
            and not final_path.exists() and not part_path.exists()
            and not harness.manager._background,
            message="send failure rollback",
        )
        self.assertNotIn("recording.committed", harness.sent_types())

    async def test_cancel_during_atomic_commit_thread_rolls_back_without_orphans(self):
        real_commit = media.atomic_commit
        entered = threading.Event()
        release = threading.Event()

        def delayed_commit(part_path, final_path):
            entered.set()
            if not release.wait(3.0):
                raise OSError("test delay timeout")
            return real_commit(part_path, final_path)

        harness = self.harness()
        recording_id = rid(802)
        payload = b"cancel-during-commit"
        final_path, part_path = await self.prepare_ready(
            harness, recording_id, "recordings/commit/cancel-atomic.mp3", payload
        )
        try:
            with mock.patch.object(media, "atomic_commit", delayed_commit):
                harness.commit(recording_id)
                await wait_until(entered.is_set, message="atomic commit entered delay")
                task = harness.manager._active[recording_id].commit_task
                task.cancel()
                release.set()
                await asyncio.gather(task, return_exceptions=True)
                await wait_until(
                    lambda: harness.manager.active_count == 0
                    and not final_path.exists() and not part_path.exists()
                    and not harness.manager._background
                    and not harness.manager._commit_observers,
                    message="cancel during atomic commit cleanup",
                )
        finally:
            release.set()
        self.assertNotIn("recording.committed", harness.sent_types())

    async def test_close_timeout_cancel_of_commit_waits_and_rolls_back(self):
        real_commit = media.atomic_commit
        entered = threading.Event()
        release = threading.Event()

        def delayed_commit(part_path, final_path):
            entered.set()
            if not release.wait(3.0):
                raise OSError("test delay timeout")
            return real_commit(part_path, final_path)

        harness = self.harness()
        recording_id = rid(803)
        payload = b"close-cancel-during-commit"
        final_path, part_path = await self.prepare_ready(
            harness, recording_id, "recordings/commit/close-cancel.mp3", payload
        )
        loop = asyncio.get_running_loop()
        try:
            with mock.patch.object(media, "atomic_commit", delayed_commit), \
                    mock.patch.object(recordings, "CLOSE_WAIT_SECONDS", 0.05):
                harness.commit(recording_id)
                await wait_until(entered.is_set, message="atomic commit entered delay")
                loop.call_later(0.15, release.set)
                await harness.manager.close()
        finally:
            release.set()
        self.assertFalse(final_path.exists())
        self.assertFalse(part_path.exists())
        self.assertEqual(harness.manager.active_count, 0)
        self.assertFalse(any(not task.done() for task in harness.manager._background))
        self.assertFalse(harness.manager._commit_observers)

    async def test_close_bounded_on_hung_commit_observer_cleans_after_release(self):
        real_commit = media.atomic_commit
        entered = threading.Event()
        release = threading.Event()

        def delayed_commit(part_path, final_path):
            entered.set()
            if not release.wait(3.0):
                raise OSError("test delay timeout")
            return real_commit(part_path, final_path)

        harness = self.harness()
        recording_id = rid(807)
        payload = b"hung-commit-payload"
        final_path, part_path = await self.prepare_ready(
            harness, recording_id, "recordings/commit/hung-close.mp3", payload
        )
        started = time.monotonic()
        try:
            with mock.patch.object(media, "atomic_commit", delayed_commit), \
                    mock.patch.object(recordings, "CLOSE_WAIT_SECONDS", 0.05), \
                    mock.patch.object(recordings, "COMMIT_CANCEL_GRACE_SECONDS", 0.05):
                harness.commit(recording_id)
                await wait_until(entered.is_set, message="atomic commit entered delay")
                await harness.manager.close()
        finally:
            release.set()
        elapsed = time.monotonic() - started
        self.assertLess(elapsed, 1.0)
        self.assertEqual(harness.manager.active_count, 0)
        self.assertEqual(len(harness.manager._commit_observers), 1)
        await wait_until(
            lambda: not final_path.exists() and not part_path.exists()
            and not harness.manager._commit_observers,
            message="background commit observer rollback",
        )
        self.assertNotIn("recording.committed", harness.sent_types())

    async def test_repeated_cancel_during_commit_grace_still_rolls_back(self):
        real_commit = media.atomic_commit
        entered = threading.Event()
        release = threading.Event()

        def delayed_commit(part_path, final_path):
            entered.set()
            if not release.wait(3.0):
                raise OSError("test delay timeout")
            return real_commit(part_path, final_path)

        harness = self.harness()
        recording_id = rid(808)
        payload = b"repeated-cancel-payload"
        final_path, part_path = await self.prepare_ready(
            harness, recording_id, "recordings/commit/repeated-cancel.mp3", payload
        )
        try:
            with mock.patch.object(media, "atomic_commit", delayed_commit), \
                    mock.patch.object(recordings, "COMMIT_CANCEL_GRACE_SECONDS", 0.5):
                harness.commit(recording_id)
                await wait_until(entered.is_set, message="atomic commit entered delay")
                task = harness.manager._active[recording_id].commit_task
                task.cancel()
                await asyncio.sleep(0.03)
                task.cancel()
                await asyncio.sleep(0.05)
                release.set()
                await asyncio.gather(task, return_exceptions=True)
                await wait_until(
                    lambda: harness.manager.active_count == 0
                    and not final_path.exists() and not part_path.exists()
                    and not harness.manager._background
                    and not harness.manager._commit_observers,
                    message="repeated cancel rollback",
                )
        finally:
            release.set()
        self.assertNotIn("recording.committed", harness.sent_types())

    async def test_cancel_during_committed_send_rolls_back_final(self):
        harness = self.harness()
        recording_id = rid(804)
        payload = b"cancel-during-send"
        final_path, part_path = await self.prepare_ready(
            harness, recording_id, "recordings/commit/cancel-send.mp3", payload
        )
        original_send = harness.manager.send
        entered = asyncio.Event()
        release = asyncio.Event()

        async def blocking_send(frame):
            if frame.get("type") == "recording.committed":
                entered.set()
                await release.wait()
            await original_send(frame)

        harness.manager.send = blocking_send
        try:
            harness.commit(recording_id)
            await wait_until(entered.is_set, message="committed send entered")
            self.assertTrue(final_path.exists())
            task = harness.manager._active[recording_id].commit_task
            task.cancel()
            release.set()
            await asyncio.gather(task, return_exceptions=True)
            await wait_until(
                lambda: harness.manager.active_count == 0
                and not final_path.exists() and not part_path.exists()
                and not harness.manager._background,
                message="cancel during send rollback",
            )
        finally:
            release.set()
        self.assertNotIn("recording.committed", harness.sent_types())

    async def test_close_during_successful_committed_send_keeps_final(self):
        harness = self.harness()
        recording_id = rid(806)
        payload = b"close-successful-commit"
        final_path, part_path = await self.prepare_ready(
            harness, recording_id, "recordings/commit/close-success.mp3", payload
        )
        original_send = harness.manager.send
        entered = asyncio.Event()
        release = asyncio.Event()

        async def slow_send(frame):
            if frame.get("type") == "recording.committed":
                entered.set()
                await release.wait()
            await original_send(frame)

        harness.manager.send = slow_send
        loop = asyncio.get_running_loop()
        try:
            harness.commit(recording_id)
            await wait_until(entered.is_set, message="committed send entered")
            loop.call_later(0.05, release.set)
            await harness.manager.close()
        finally:
            release.set()
        self.assertTrue(final_path.exists())
        self.assertEqual(final_path.read_bytes(), payload)
        self.assertFalse(part_path.exists())
        self.assertIn("recording.committed", harness.sent_types())

    async def test_close_during_blocked_send_with_failure_rolls_back(self):
        harness = self.harness()
        recording_id = rid(805)
        payload = b"close-during-send"
        final_path, part_path = await self.prepare_ready(
            harness, recording_id, "recordings/commit/close-send.mp3", payload
        )
        original_send = harness.manager.send
        entered = asyncio.Event()
        release = asyncio.Event()

        async def closing_send(frame):
            if frame.get("type") == "recording.committed":
                entered.set()
                await release.wait()
                raise ConnectionError("closed during send")
            await original_send(frame)

        harness.manager.send = closing_send
        loop = asyncio.get_running_loop()
        try:
            harness.commit(recording_id)
            await wait_until(entered.is_set, message="blocked send entered")
            loop.call_later(0.05, release.set)
            await harness.manager.close()
        finally:
            release.set()
        self.assertFalse(final_path.exists())
        self.assertFalse(part_path.exists())
        self.assertEqual(harness.manager.active_count, 0)
        self.assertNotIn("recording.committed", harness.sent_types())


if __name__ == "__main__":
    unittest.main()
