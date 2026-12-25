"""Ogg/Opus transcode path with a fake executable ffmpeg script."""

import asyncio
import hashlib
import os
import sys
import unittest
import uuid
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
from support import ffmpeg
from recording_support import RecordingTestCase, wait_until
from fake_ffmpeg import (
    FAKE_MP3_FRAME,
    expected_duration_ms,
    read_pid,
    write_fake_ffmpeg,
)


def rid(index):
    return str(uuid.UUID(int=index))


def process_gone(pid):
    if pid is None:
        return False
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return True
    except OSError:
        return False
    return False


class TranscodeRecordingTests(RecordingTestCase):
    def fake(self, mode, name="fake", frames=4):
        directory = self.media_root / f"fake-{name}"
        directory.mkdir(parents=True, exist_ok=True)
        return write_fake_ffmpeg(directory, mode=mode, frames=frames, name="ffmpeg"), directory

    async def test_ogg_transcode_happy_path_ready_and_commit(self):
        script, directory = self.fake("ok", name="ok")
        harness = self.harness(transcode_available=True, ffmpeg_path=str(script))
        recording_id = rid(20)
        relative = "recordings/ogg/opus-track.mp3"
        final_path = self.media_root / relative
        part_path = final_path.with_name(final_path.name + ".part")
        ogg_payload = b"OggS" + b"opus-bytes" * 20
        expected_output = FAKE_MP3_FRAME * 4
        expected_sha = hashlib.sha256(expected_output).hexdigest()
        harness.start(
            recording_id, relative, storage_mode="ogg_transcode",
            source_codec="opus", output_format="mp3", bitrate_bps=192000,
            mime="audio/mpeg",
        )
        harness.chunk(recording_id, 0, ogg_payload[:30])
        harness.chunk(recording_id, 1, ogg_payload[30:])
        harness.finish(recording_id, source_duration_ms=30000)
        ready = await harness.wait_type("recording.ready")
        self.assertEqual(ready, {
            "type": "recording.ready",
            "recording_id": recording_id,
            "byte_size": len(expected_output),
            "sha256": expected_sha,
            "duration_ms": expected_duration_ms(4),
        })
        self.assertTrue(part_path.exists())
        self.assertFalse(final_path.exists())
        self.assertEqual(part_path.read_bytes(), expected_output)
        self.assertEqual((directory / "last_input.bin").read_bytes(), ogg_payload)
        pid = read_pid(directory)
        self.assertIsNotNone(pid)
        await wait_until(lambda: process_gone(pid), message="ffmpeg process reaped")
        harness.commit(recording_id)
        committed = await harness.wait_type("recording.committed")
        self.assertEqual(committed["recording_id"], recording_id)
        self.assertEqual(final_path.read_bytes(), expected_output)
        self.assertFalse(part_path.exists())
        self.assertEqual(harness.manager.active_count, 0)

    async def test_transcode_failure_modes_report_bounded_errors_and_clean(self):
        cases = [
            ("transcode_fail", "transcode_failed"),
            ("transcode_garbage", "invalid_output"),
            ("transcode_no_output", "invalid_output"),
        ]
        for index, (mode, code) in enumerate(cases):
            script, directory = self.fake(mode, name=f"case-{index}")
            harness = self.harness(transcode_available=True, ffmpeg_path=str(script))
            recording_id = rid(30 + index)
            relative = f"recordings/ogg/fail-{index}.mp3"
            final_path = self.media_root / relative
            part_path = final_path.with_name(final_path.name + ".part")
            harness.start(
                recording_id, relative, storage_mode="ogg_transcode",
                source_codec="vorbis", output_format="mp3", bitrate_bps=192000,
                mime="audio/mpeg",
            )
            harness.chunk(recording_id, 0, b"OggS-data")
            harness.finish(recording_id, source_duration_ms=25000)
            error = await harness.wait_type("recording.error")
            self.assertEqual(error, {
                "type": "recording.error",
                "recording_id": recording_id,
                "code": code,
            })
            await wait_until(lambda: not part_path.exists() and harness.manager.active_count == 0)
            self.assertFalse(final_path.exists())
            pid = read_pid(directory)
            if pid is not None:
                await wait_until(lambda: process_gone(pid), message="ffmpeg process reaped")

    async def test_transcode_finish_timeout_kills_ffmpeg_and_reaps_process(self):
        script, directory = self.fake("transcode_hang", name="hang")
        harness = self.harness(transcode_available=True, ffmpeg_path=str(script))
        recording_id = rid(40)
        relative = "recordings/ogg/hang.mp3"
        final_path = self.media_root / relative
        part_path = final_path.with_name(final_path.name + ".part")
        with mock.patch.object(ffmpeg, "FFMPEG_FINISH_TIMEOUT_SECONDS", 0.2):
            harness.start(
                recording_id, relative, storage_mode="ogg_transcode",
                source_codec="vorbis", output_format="mp3", bitrate_bps=192000,
                mime="audio/mpeg",
            )
            harness.chunk(recording_id, 0, b"OggS")
            harness.finish(recording_id, source_duration_ms=25000)
            error = await harness.wait_type("recording.error", timeout=4.0)
        self.assertEqual(error["code"], "transcode_timeout")
        await wait_until(lambda: not part_path.exists() and harness.manager.active_count == 0)
        self.assertFalse(final_path.exists())
        pid = read_pid(directory)
        self.assertIsNotNone(pid)
        await wait_until(lambda: process_gone(pid), message="killed ffmpeg reaped")

    async def test_discard_kills_live_ffmpeg_and_removes_part(self):
        script, directory = self.fake("ok", name="discard")
        harness = self.harness(transcode_available=True, ffmpeg_path=str(script))
        recording_id = rid(41)
        relative = "recordings/ogg/discard.mp3"
        final_path = self.media_root / relative
        part_path = final_path.with_name(final_path.name + ".part")
        harness.start(
            recording_id, relative, storage_mode="ogg_transcode",
            source_codec="opus", output_format="mp3", bitrate_bps=192000,
            mime="audio/mpeg",
        )
        harness.chunk(recording_id, 0, b"OggS")
        await wait_until(lambda: part_path.exists() and read_pid(directory) is not None,
                         message="ffmpeg started")
        pid = read_pid(directory)
        harness.discard(recording_id, "session_ended")
        await wait_until(lambda: not part_path.exists() and harness.manager.active_count == 0)
        self.assertFalse(final_path.exists())
        await wait_until(lambda: process_gone(pid), message="discarded ffmpeg reaped")
        self.assertNotIn("recording.error", harness.sent_types())

    async def test_transcode_capability_absent_and_concurrency_limit(self):
        script, directory = self.fake("ok", name="caps")
        unavailable = self.harness(transcode_available=False, ffmpeg_path=str(script))
        first_id = rid(50)
        unavailable.start(
            first_id, "recordings/ogg/no-cap.mp3", storage_mode="ogg_transcode",
            source_codec="opus", output_format="mp3", bitrate_bps=192000, mime="audio/mpeg",
        )
        error = await unavailable.wait_type("recording.error")
        self.assertEqual(error["code"], "transcoder_unavailable")
        self.assertIsNone(read_pid(directory))
        self.assertFalse((self.media_root / "recordings/ogg/no-cap.mp3").exists())
        limited = self.harness(
            transcode_available=True, ffmpeg_path=str(script), max_transcodes=1,
        )
        active_id, extra_id = rid(51), rid(52)
        limited.start(
            active_id, "recordings/ogg/active.mp3", storage_mode="ogg_transcode",
            source_codec="opus", output_format="mp3", bitrate_bps=192000, mime="audio/mpeg",
        )
        limited.start(
            extra_id, "recordings/ogg/extra.mp3", storage_mode="ogg_transcode",
            source_codec="opus", output_format="mp3", bitrate_bps=192000, mime="audio/mpeg",
        )
        error = await limited.wait_type("recording.error")
        self.assertEqual(error["recording_id"], extra_id)
        self.assertEqual(error["code"], "too_many_transcodes")
        self.assertFalse((self.media_root / "recordings/ogg/extra.mp3").exists())
        limited.discard(active_id)
        await wait_until(lambda: limited.manager.active_count == 0)

    async def test_stdin_early_exit_and_write_timeout_fail_bounded(self):
        script, directory = self.fake("transcode_exit_early", name="early")
        harness = self.harness(transcode_available=True, ffmpeg_path=str(script))
        recording_id = rid(45)
        relative = "recordings/ogg/early-exit.mp3"
        final_path = self.media_root / relative
        part_path = final_path.with_name("early-exit.mp3.part")
        harness.start(
            recording_id, relative, storage_mode="ogg_transcode",
            source_codec="opus", output_format="mp3", bitrate_bps=192000,
            mime="audio/mpeg",
        )
        await wait_until(lambda: part_path.exists(), message="part before early exit")
        harness.chunk(recording_id, 0, b"OggS")
        harness.finish(recording_id, source_duration_ms=25000)
        error = await harness.wait_type("recording.error", timeout=4.0)
        self.assertEqual(error["code"], "transcode_failed")
        await wait_until(lambda: not part_path.exists() and harness.manager.active_count == 0)
        self.assertFalse(final_path.exists())
        pid = read_pid(directory)
        if pid is not None:
            await wait_until(lambda: process_gone(pid), message="early-exit reaped")

        script, directory = self.fake("transcode_no_read", name="no-read")
        harness = self.harness(
            transcode_available=True, ffmpeg_path=str(script), chunk_queue_size=160,
        )
        recording_id = rid(46)
        relative = "recordings/ogg/no-read.mp3"
        final_path = self.media_root / relative
        part_path = final_path.with_name("no-read.mp3.part")
        with mock.patch.object(ffmpeg, "FFMPEG_STREAM_WRITE_TIMEOUT_SECONDS", 0.2):
            harness.start(
                recording_id, relative, storage_mode="ogg_transcode",
                source_codec="opus", output_format="mp3", bitrate_bps=192000,
                mime="audio/mpeg",
            )
            await wait_until(
                lambda: part_path.exists() and read_pid(directory) is not None,
                message="no-read ffmpeg started",
            )
            for seq in range(120):
                harness.chunk(recording_id, seq, b"x" * (16 * 1024))
                await asyncio.sleep(0.0005)
            error = await harness.wait_type("recording.error", timeout=4.0)
        self.assertEqual(error["code"], "transcode_timeout")
        await wait_until(lambda: not part_path.exists() and harness.manager.active_count == 0)
        self.assertFalse(final_path.exists())
        pid = read_pid(directory)
        self.assertIsNotNone(pid)
        await wait_until(lambda: process_gone(pid), message="no-read ffmpeg reaped")

    async def test_parallel_transcode_recordings_complete_independently(self):
        script, directory = self.fake("ok", name="parallel")
        harness = self.harness(transcode_available=True, ffmpeg_path=str(script))
        id_a, id_b = rid(60), rid(61)
        path_a, path_b = "recordings/ogg/a.mp3", "recordings/ogg/b.mp3"
        for recording_id, path in ((id_a, path_a), (id_b, path_b)):
            harness.start(
                recording_id, path, storage_mode="ogg_transcode",
                source_codec="vorbis", output_format="mp3", bitrate_bps=192000,
                mime="audio/mpeg",
            )
        harness.chunk(id_a, 0, b"OggS-a0")
        harness.chunk(id_b, 0, b"OggS-b0")
        harness.chunk(id_a, 1, b"a1")
        harness.chunk(id_b, 1, b"b1")
        harness.finish(id_a, source_duration_ms=25000)
        harness.finish(id_b, source_duration_ms=40000)
        await wait_until(lambda: sum(
            1 for item in harness.sent if item.get("type") == "recording.ready"
        ) == 2)
        ready_ids = {
            item["recording_id"] for item in harness.sent if item.get("type") == "recording.ready"
        }
        self.assertEqual(ready_ids, {id_a, id_b})
        for item in harness.sent:
            if item.get("type") == "recording.ready":
                self.assertEqual(item["duration_ms"], expected_duration_ms(4))
                self.assertEqual(item["byte_size"], len(FAKE_MP3_FRAME) * 4)
        harness.commit(id_a)
        harness.commit(id_b)
        await wait_until(lambda: sum(
            1 for item in harness.sent if item.get("type") == "recording.committed"
        ) == 2)
        expected = FAKE_MP3_FRAME * 4
        self.assertEqual((self.media_root / path_a).read_bytes(), expected)
        self.assertEqual((self.media_root / path_b).read_bytes(), expected)
        self.assertFalse((self.media_root / path_a).with_name("a.mp3.part").exists())
        self.assertFalse((self.media_root / path_b).with_name("b.mp3.part").exists())


if __name__ == "__main__":
    unittest.main()
