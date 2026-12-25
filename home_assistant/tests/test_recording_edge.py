"""Edge cases: late frames, no-clobber commit, delayed open/write and commit races."""

import hashlib
import sys
import threading
import time
import unittest
import uuid
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
from support import binary_chunk, media
from recording_support import RecordingTestCase, wait_until


def rid(index):
    return str(uuid.UUID(int=index))


def malformed_frames(recording_id):
    return [
        bytes([2]) + binary_chunk(recording_id, 1, b"x")[1:],
        binary_chunk(recording_id, 1, b""),
        binary_chunk(recording_id, 1, b"x" * (16 * 1024 + 1)),
        binary_chunk(recording_id, 99, b"late-seq"),
    ]


class RecordingEdgeTests(RecordingTestCase):
    async def test_late_malformed_frames_after_finish_or_ready_are_ignored(self):
        harness = self.harness()
        recording_id = rid(700)
        relative = "recordings/late/first.mp3"
        final_path = self.media_root / relative
        payload = b"late-frame-track"
        digest = hashlib.sha256(payload).hexdigest()
        harness.start(recording_id, relative)
        harness.chunk(recording_id, 0, payload)
        harness.finish(
            recording_id, source_duration_ms=30000,
            expected_byte_size=len(payload), expected_sha256=digest,
        )
        await harness.wait_type("recording.ready")
        for raw in malformed_frames(recording_id):
            harness.raw_chunk(raw)
        self.assertEqual(harness.sent_types().count("recording.error"), 0)
        harness.commit(recording_id)
        await harness.wait_type("recording.committed")
        self.assertEqual(final_path.read_bytes(), payload)
        self.assertFalse(final_path.with_name("first.mp3.part").exists())

        second_id = rid(701)
        second_relative = "recordings/late/second.mp3"
        second_final = self.media_root / second_relative
        second_payload = b"second-late-track"
        second_digest = hashlib.sha256(second_payload).hexdigest()
        harness.start(second_id, second_relative)
        harness.chunk(second_id, 0, second_payload)
        harness.finish(
            second_id, source_duration_ms=30000,
            expected_byte_size=len(second_payload), expected_sha256=second_digest,
        )
        # Finishing state (before ready) also ignores bad/late binary frames.
        harness.raw_chunk(malformed_frames(second_id)[0])
        await harness.wait_for(lambda sent: any(
            item.get("type") == "recording.ready" and item.get("recording_id") == second_id
            for item in sent
        ))
        self.assertEqual(harness.sent_types().count("recording.error"), 0)
        harness.commit(second_id)
        await harness.wait_for(lambda sent: any(
            item.get("type") == "recording.committed" and item.get("recording_id") == second_id
            for item in sent
        ))
        self.assertEqual(second_final.read_bytes(), second_payload)

    async def test_malformed_frame_while_streaming_still_fails_recording(self):
        harness = self.harness()
        recording_id = rid(702)
        relative = "recordings/late/streaming-error.mp3"
        harness.start(recording_id, relative)
        harness.chunk(recording_id, 0, b"prefix")
        harness.raw_chunk(binary_chunk(recording_id, 1, b""))
        error = await harness.wait_type("recording.error")
        self.assertEqual(error["code"], "invalid_chunk")
        await wait_until(
            lambda: harness.manager.active_count == 0
            and not (self.media_root / relative).with_name("streaming-error.mp3.part").exists()
        )

    async def test_commit_never_clobbers_file_created_after_ready(self):
        harness = self.harness()
        recording_id = rid(703)
        relative = "recordings/noclobber/track.mp3"
        final_path = self.media_root / relative
        part_path = final_path.with_name("track.mp3.part")
        payload = b"new-recording"
        digest = hashlib.sha256(payload).hexdigest()
        harness.start(recording_id, relative)
        harness.chunk(recording_id, 0, payload)
        harness.finish(
            recording_id, source_duration_ms=30000,
            expected_byte_size=len(payload), expected_sha256=digest,
        )
        await harness.wait_type("recording.ready")
        final_path.parent.mkdir(parents=True, exist_ok=True)
        final_path.write_bytes(b"external-existing-final")
        harness.commit(recording_id)
        error = await harness.wait_type("recording.error")
        self.assertEqual(error["code"], "target_exists")
        await wait_until(
            lambda: harness.manager.active_count == 0 and not part_path.exists()
        )
        self.assertEqual(final_path.read_bytes(), b"external-existing-final")
        self.assertNotIn("recording.committed", harness.sent_types())

    async def test_discard_during_commit_before_and_after_rename_removes_final(self):
        real_commit = media.atomic_commit
        for index, delay_after_rename in enumerate((False, True)):
            entered = threading.Event()
            release = threading.Event()

            def delayed_commit(part_path, final_path, delay_after=delay_after_rename):
                if not delay_after:
                    entered.set()
                    if not release.wait(3.0):
                        raise OSError("test delay timeout")
                    return real_commit(part_path, final_path)
                result = real_commit(part_path, final_path)
                entered.set()
                if not release.wait(3.0):
                    raise OSError("test delay timeout")
                return result

            harness = self.harness()
            recording_id = rid(704 + index)
            relative = f"recordings/commit/discard-during-commit-{index}.mp3"
            final_path = self.media_root / relative
            part_path = final_path.with_name(f"discard-during-commit-{index}.mp3.part")
            payload = b"commit-race-payload"
            digest = hashlib.sha256(payload).hexdigest()
            harness.start(recording_id, relative)
            harness.chunk(recording_id, 0, payload)
            harness.finish(
                recording_id, source_duration_ms=30000,
                expected_byte_size=len(payload), expected_sha256=digest,
            )
            await harness.wait_type("recording.ready")
            try:
                with mock.patch.object(media, "atomic_commit", delayed_commit):
                    harness.commit(recording_id)
                    await wait_until(entered.is_set, message="commit entered delay")
                    if delay_after_rename:
                        self.assertTrue(final_path.exists())
                    harness.discard(recording_id, "timeout")
                    release.set()
                    await wait_until(
                        lambda: harness.manager.active_count == 0
                        and not final_path.exists() and not part_path.exists(),
                        message="discard during commit cleanup",
                    )
            finally:
                release.set()
            self.assertNotIn("recording.committed", harness.sent_types())
            self.assertNotIn("recording.error", harness.sent_types())

    async def test_commit_without_hardlink_support_fails_explicitly(self):
        harness = self.harness()
        recording_id = rid(707)
        relative = "recordings/nolink/track.mp3"
        final_path = self.media_root / relative
        part_path = final_path.with_name("track.mp3.part")
        payload = b"nolink-payload"
        digest = hashlib.sha256(payload).hexdigest()
        harness.start(recording_id, relative)
        harness.chunk(recording_id, 0, payload)
        harness.finish(
            recording_id, source_duration_ms=30000,
            expected_byte_size=len(payload), expected_sha256=digest,
        )
        await harness.wait_type("recording.ready")
        with mock.patch.object(media.os, "link", side_effect=OSError("hardlinks unsupported")):
            harness.commit(recording_id)
            error = await harness.wait_type("recording.error")
        self.assertEqual(error["code"], "commit_failed")
        await wait_until(lambda: harness.manager.active_count == 0 and not part_path.exists())
        self.assertFalse(final_path.exists())

    async def test_slow_disk_write_delay_and_write_error(self):
        real_write = media.write_and_hash

        def slow_write(file_handle, hasher, payload):
            time.sleep(0.06)
            real_write(file_handle, hasher, payload)

        harness = self.harness()
        recording_id = rid(705)
        relative = "recordings/disk/slow.mp3"
        payload = b"slow-disk-payload"
        digest = hashlib.sha256(payload).hexdigest()
        started = time.monotonic()
        with mock.patch.object(media, "write_and_hash", slow_write):
            harness.start(recording_id, relative)
            harness.chunk(recording_id, 0, payload)
            harness.finish(
                recording_id, source_duration_ms=30000,
                expected_byte_size=len(payload), expected_sha256=digest,
            )
            await harness.wait_type("recording.ready")
        self.assertGreaterEqual(time.monotonic() - started, 0.05)
        self.assertEqual((self.media_root / relative).with_name("slow.mp3.part").read_bytes(), payload)

        def failing_write(file_handle, hasher, payload):
            raise media.MediaError("io_error")

        harness2 = self.harness()
        recording_id2 = rid(706)
        relative2 = "recordings/disk/failing.mp3"
        with mock.patch.object(media, "write_and_hash", failing_write):
            harness2.start(recording_id2, relative2)
            harness2.chunk(recording_id2, 0, b"data")
            error = await harness2.wait_type("recording.error")
        self.assertEqual(error["code"], "io_error")
        await wait_until(
            lambda: harness2.manager.active_count == 0
            and not (self.media_root / relative2).with_name("failing.mp3.part").exists()
        )
        self.assertFalse((self.media_root / relative2).exists())

    async def test_discard_or_cancel_during_delayed_open_closes_and_removes_part(self):
        for index, mode in enumerate(("discard", "cancel")):
            real_open = media.open_part_file
            entered = threading.Event()
            release = threading.Event()
            handles = []

            def delayed_open(part_path):
                entered.set()
                if not release.wait(3.0):
                    raise media.MediaError("io_error")
                handle = real_open(part_path)
                handles.append(handle)
                return handle

            harness = self.harness()
            recording_id = rid(710 + index)
            relative = f"recordings/open-{mode}/track.mp3"
            final_path = self.media_root / relative
            part_path = final_path.with_name("track.mp3.part")
            try:
                with mock.patch.object(media, "open_part_file", delayed_open):
                    harness.start(recording_id, relative)
                    await wait_until(entered.is_set, message="delayed open entered")
                    if mode == "discard":
                        harness.discard(recording_id, "interrupted")
                    else:
                        harness.manager._active[recording_id].task.cancel()
                    release.set()
                    await wait_until(
                        lambda: harness.manager.active_count == 0
                        and not part_path.exists()
                        and len(handles) == 1 and handles[0].closed,
                        message=f"{mode} during open cleanup",
                    )
            finally:
                release.set()
            self.assertFalse(final_path.exists())
            self.assertFalse(part_path.exists())


if __name__ == "__main__":
    unittest.main()
