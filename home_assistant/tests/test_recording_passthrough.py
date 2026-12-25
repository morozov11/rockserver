"""Passthrough recording flow, limits, errors and parallel recordings."""

import hashlib
import sys
import unittest
import uuid
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
from support import media
from recording_support import RecordingTestCase, wait_until


def rid(index):
    return str(uuid.UUID(int=index))


class PassthroughRecordingTests(RecordingTestCase):
    async def test_mp3_happy_path_writes_part_then_commits_atomically(self):
        harness = self.harness()
        recording_id = rid(1)
        relative = "recordings/station-a/2026-track.mp3"
        payload = b"A" * 100 + b"B" * 200
        digest = hashlib.sha256(payload).hexdigest()
        final_path = self.media_root / relative
        part_path = final_path.with_name(final_path.name + ".part")
        harness.start(recording_id, relative)
        harness.chunk(recording_id, 0, payload[:100])
        harness.chunk(recording_id, 1, payload[100:])
        await wait_until(part_path.exists, message="part file")
        harness.finish(
            recording_id,
            source_duration_ms=60000,
            expected_byte_size=len(payload),
            expected_sha256=digest,
        )
        ready = await harness.wait_type("recording.ready")
        self.assertEqual(ready, {
            "type": "recording.ready",
            "recording_id": recording_id,
            "byte_size": len(payload),
            "sha256": digest,
            "duration_ms": 60000,
        })
        self.assertTrue(part_path.exists())
        self.assertFalse(final_path.exists())
        self.assertEqual(part_path.read_bytes(), payload)
        harness.commit(recording_id)
        committed = await harness.wait_type("recording.committed")
        self.assertEqual(committed, {"type": "recording.committed", "recording_id": recording_id})
        self.assertTrue(final_path.exists())
        self.assertFalse(part_path.exists())
        self.assertEqual(final_path.read_bytes(), payload)
        self.assertEqual(harness.manager.active_count, 0)

    async def test_aac_passthrough_supports_aac_extension(self):
        harness = self.harness()
        recording_id = rid(2)
        relative = "recordings/station-b/track.aac"
        payload = b"\xff\xf1" + b"A" * 50
        digest = hashlib.sha256(payload).hexdigest()
        harness.start(
            recording_id, relative, source_codec="aac", output_format="aac",
            mime="audio/aac", bitrate_bps=64000,
        )
        harness.chunk(recording_id, 0, payload)
        harness.finish(
            recording_id, source_duration_ms=30000,
            expected_byte_size=len(payload), expected_sha256=digest,
        )
        ready = await harness.wait_type("recording.ready")
        self.assertEqual(ready["byte_size"], len(payload))
        self.assertEqual(ready["sha256"], digest)
        harness.commit(recording_id)
        await harness.wait_type("recording.committed")
        self.assertEqual((self.media_root / relative).read_bytes(), payload)

    async def test_discard_while_streaming_and_after_ready_removes_only_part(self):
        for index, after_ready in ((3, False), (4, True)):
            harness = self.harness()
            recording_id = rid(index)
            relative = f"recordings/station/discard-{index}.mp3"
            final_path = self.media_root / relative
            part_path = final_path.with_name(final_path.name + ".part")
            payload = b"audio-bytes"
            harness.start(recording_id, relative)
            harness.chunk(recording_id, 0, payload)
            if after_ready:
                digest = hashlib.sha256(payload).hexdigest()
                harness.finish(
                    recording_id, source_duration_ms=30000,
                    expected_byte_size=len(payload), expected_sha256=digest,
                )
                await harness.wait_type("recording.ready")
                self.assertTrue(part_path.exists())
            else:
                await wait_until(part_path.exists, message="part file")
            before = len(harness.sent)
            harness.discard(recording_id, "interrupted")
            await wait_until(
                lambda: harness.manager.active_count == 0 and not part_path.exists(),
                message="discard cleanup",
            )
            self.assertFalse(final_path.exists())
            self.assertEqual(len(harness.sent), before)

    async def test_size_and_checksum_mismatch_report_bounded_errors(self):
        payload = b"mismatch-payload"
        digest = hashlib.sha256(payload).hexdigest()
        for index, kwargs, code in (
            (5, {"expected_byte_size": len(payload) + 1, "expected_sha256": digest}, "size_mismatch"),
            (6, {"expected_byte_size": len(payload), "expected_sha256": "0" * 64}, "checksum_mismatch"),
        ):
            harness = self.harness()
            recording_id = rid(index)
            relative = f"recordings/station/mismatch-{index}.mp3"
            final_path = self.media_root / relative
            part_path = final_path.with_name(final_path.name + ".part")
            harness.start(recording_id, relative)
            harness.chunk(recording_id, 0, payload)
            harness.finish(recording_id, source_duration_ms=30000, **kwargs)
            error = await harness.wait_type("recording.error")
            self.assertEqual(error, {
                "type": "recording.error",
                "recording_id": recording_id,
                "code": code,
            })
            await wait_until(lambda: not part_path.exists() and harness.manager.active_count == 0)
            self.assertFalse(final_path.exists())

    async def test_empty_recording_is_rejected(self):
        harness = self.harness()
        recording_id = rid(7)
        relative = "recordings/station/empty.mp3"
        harness.start(recording_id, relative)
        harness.finish(
            recording_id, source_duration_ms=30000,
            expected_byte_size=1, expected_sha256=hashlib.sha256(b"").hexdigest(),
        )
        error = await harness.wait_type("recording.error")
        self.assertEqual(error["code"], "invalid_output")
        self.assertFalse((self.media_root / relative).exists())
        self.assertFalse((self.media_root / relative).with_suffix(".mp3.part").exists())

    async def test_commit_before_ready_and_duplicate_commit_are_bounded(self):
        harness = self.harness()
        recording_id = rid(8)
        relative = "recordings/station/early-commit.mp3"
        final_path = self.media_root / relative
        part_path = final_path.with_name(final_path.name + ".part")
        harness.start(recording_id, relative)
        harness.chunk(recording_id, 0, b"abc")
        await wait_until(part_path.exists, message="part file")
        harness.commit(recording_id)
        error = await harness.wait_type("recording.error")
        self.assertEqual(error["code"], "not_ready")
        await wait_until(lambda: not part_path.exists())
        self.assertFalse(final_path.exists())
        harness.commit(recording_id)
        harness.discard(recording_id, "late")
        await wait_until(lambda: harness.manager.active_count == 0)
        self.assertEqual(harness.sent_types().count("recording.error"), 1)

    async def test_parallel_interleaved_recordings_commit_independently(self):
        harness = self.harness()
        id_a, id_b = rid(9), rid(10)
        payload_a = b"A0-A1"
        payload_b = b"B0-B1-B2"
        digest_a = hashlib.sha256(payload_a).hexdigest()
        digest_b = hashlib.sha256(payload_b).hexdigest()
        path_a = "recordings/a/parallel-a.mp3"
        path_b = "recordings/b/parallel-b.mp3"
        harness.start(id_a, path_a)
        harness.start(id_b, path_b)
        harness.chunk(id_a, 0, payload_a[:3])
        harness.chunk(id_b, 0, payload_b[:3])
        harness.chunk(id_a, 1, payload_a[3:])
        harness.chunk(id_b, 1, payload_b[3:6])
        harness.chunk(id_b, 2, payload_b[6:])
        harness.finish(
            id_a, source_duration_ms=30000,
            expected_byte_size=len(payload_a), expected_sha256=digest_a,
        )
        harness.finish(
            id_b, source_duration_ms=45000,
            expected_byte_size=len(payload_b), expected_sha256=digest_b,
        )
        await harness.wait_type("recording.ready", start=0)
        await wait_until(lambda: sum(1 for item in harness.sent if item["type"] == "recording.ready") == 2)
        harness.discard(id_a, "skip")
        harness.commit(id_b)
        await harness.wait_type("recording.committed")
        part_a = (self.media_root / path_a).with_name("parallel-a.mp3.part")
        await wait_until(
            lambda: harness.manager.active_count == 0 and not part_a.exists(),
            message="discard cleanup",
        )
        self.assertFalse((self.media_root / path_a).exists())
        self.assertFalse(part_a.exists())
        self.assertEqual((self.media_root / path_b).read_bytes(), payload_b)
        self.assertFalse((self.media_root / path_b).with_name("parallel-b.mp3.part").exists())

    async def test_active_recording_limit_rejects_extra_start(self):
        harness = self.harness(max_recordings=1)
        first, second = rid(11), rid(12)
        harness.start(first, "recordings/a/first.mp3")
        harness.start(second, "recordings/b/second.mp3")
        error = await harness.wait_type("recording.error")
        self.assertEqual(error["recording_id"], second)
        self.assertEqual(error["code"], "too_many_recordings")
        payload = b"first-data"
        digest = hashlib.sha256(payload).hexdigest()
        harness.chunk(first, 0, payload)
        harness.finish(
            first, source_duration_ms=30000,
            expected_byte_size=len(payload), expected_sha256=digest,
        )
        await harness.wait_type("recording.ready")
        self.assertFalse((self.media_root / "recordings/b/second.mp3").exists())

    async def test_queue_overflow_fails_only_offending_recording(self):
        harness = self.harness(chunk_queue_size=1)
        bad, good = rid(13), rid(14)
        bad_path = "recordings/a/overflow.mp3"
        good_path = "recordings/b/good.mp3"
        harness.start(bad, bad_path)
        harness.chunk(bad, 0, b"one")
        harness.chunk(bad, 1, b"two")
        error = await harness.wait_type("recording.error")
        self.assertEqual(error["recording_id"], bad)
        self.assertEqual(error["code"], "queue_overflow")
        bad_part = (self.media_root / bad_path).with_name("overflow.mp3.part")
        await wait_until(
            lambda: harness.manager.active_count == 0 and not bad_part.exists(),
            message="queue overflow cleanup",
        )
        self.assertFalse((self.media_root / bad_path).exists())
        self.assertFalse(bad_part.exists())
        payload = b"good-data"
        digest = hashlib.sha256(payload).hexdigest()
        harness.start(good, good_path)
        harness.chunk(good, 0, payload)
        harness.finish(
            good, source_duration_ms=30000,
            expected_byte_size=len(payload), expected_sha256=digest,
        )
        await harness.wait_for(lambda sent: any(
            item.get("type") == "recording.ready" and item.get("recording_id") == good for item in sent
        ))
        harness.commit(good)
        await harness.wait_for(lambda sent: any(
            item.get("type") == "recording.committed" and item.get("recording_id") == good for item in sent
        ))
        self.assertEqual((self.media_root / good_path).read_bytes(), payload)

    async def test_size_limit_rejects_oversized_recording(self):
        harness = self.harness()
        recording_id = rid(15)
        relative = "recordings/a/too-big.mp3"
        with mock.patch.object(media, "MAX_RECORDING_BYTES", 100):
            harness.start(recording_id, relative)
            harness.chunk(recording_id, 0, b"x" * 101)
            error = await harness.wait_type("recording.error")
        self.assertEqual(error["code"], "too_large")
        await wait_until(lambda: not (self.media_root / relative).with_name("too-big.mp3.part").exists())
        self.assertFalse((self.media_root / relative).exists())


if __name__ == "__main__":
    unittest.main()
