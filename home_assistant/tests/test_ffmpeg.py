"""Offline ffmpeg probe, MP3 parser and fixed-argument checks."""

import asyncio
import sys
import tempfile
import time
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from support import ffmpeg
from fake_ffmpeg import (
    EXPECTED_PROBE_ARGS,
    EXPECTED_TRANSCODE_ARGS,
    FAKE_MP3_FRAME,
    expected_duration_ms,
    write_fake_ffmpeg,
)


class Mp3ParserTests(unittest.TestCase):
    def test_valid_frames_report_size_and_duration(self):
        summary = ffmpeg.validate_mp3_bytes(FAKE_MP3_FRAME * 4)
        self.assertEqual(summary.frame_count, 4)
        self.assertEqual(summary.byte_size, 4 * len(FAKE_MP3_FRAME))
        self.assertEqual(summary.duration_ms, expected_duration_ms(4))
        self.assertEqual(summary.sample_rate, 44100)
        self.assertEqual(summary.bitrate_bps, 128000)

    def test_invalid_truncated_empty_and_changing_parameters_fail(self):
        with self.assertRaises(ffmpeg.Mp3FormatError):
            ffmpeg.validate_mp3_bytes(b"")
        with self.assertRaises(ffmpeg.Mp3FormatError):
            ffmpeg.validate_mp3_bytes(b"not mp3 data")
        with self.assertRaises(ffmpeg.Mp3FormatError):
            ffmpeg.validate_mp3_bytes(FAKE_MP3_FRAME * 2 + FAKE_MP3_FRAME[:100])
        # A valid 128kbps MPEG1 Layer III frame at 48kHz changes stream parameters.
        other_frame = b"\xff\xfb\x94\x00" + b"\x00" * (384 - 4)
        with self.assertRaises(ffmpeg.Mp3FormatError):
            ffmpeg.validate_mp3_bytes(FAKE_MP3_FRAME + other_frame)

    def test_incremental_parser_handles_arbitrary_chunk_splits(self):
        payload = FAKE_MP3_FRAME * 3
        parser = ffmpeg.Mp3FrameParser()
        for index in range(0, len(payload), 137):
            parser.feed(payload[index:index + 137])
        summary = parser.finish()
        self.assertEqual(summary.frame_count, 3)


class ProbeTests(unittest.IsolatedAsyncioTestCase):
    def test_fixed_transcode_and_probe_arguments(self):
        self.assertEqual(list(ffmpeg.FFMPEG_TRANSCODE_ARGS), EXPECTED_TRANSCODE_ARGS)
        self.assertEqual(list(ffmpeg.FFMPEG_PROBE_ARGS), EXPECTED_PROBE_ARGS)

    def test_probe_success_with_fake_executable(self):
        with tempfile.TemporaryDirectory() as directory:
            path = write_fake_ffmpeg(directory, "ok")
            result = ffmpeg.probe_ffmpeg(str(path), timeout=2.0)
            self.assertTrue(result.available)
            self.assertEqual(result.version, "8.1.2-fake")
            self.assertIsNone(result.reason)
            self.assertEqual(result.recording_capabilities(), ["passthrough", "ogg_transcode"])

    def test_probe_failures_disable_transcode_bounded(self):
        cases = [
            ("missing", None, "not_found"),
            ("ok", "probe_no_encoder", "encoder_missing"),
            ("ok", "probe_no_decoder", "decoder_missing"),
            ("ok", "probe_bad_self_test", "self_test_failed"),
            ("ok", "probe_flood", "output_too_large"),
        ]
        with tempfile.TemporaryDirectory() as directory:
            for mode_arg, mode, reason in cases:
                if mode_arg == "missing":
                    candidate = str(Path(directory) / "missing-ffmpeg")
                else:
                    candidate = str(write_fake_ffmpeg(directory, mode))
                result = ffmpeg.probe_ffmpeg(candidate, timeout=2.0)
                self.assertFalse(result.available, msg=f"mode={mode}")
                self.assertEqual(result.reason, reason, msg=f"mode={mode}")
                self.assertEqual(result.recording_capabilities(), ["passthrough"])
                if reason == "not_found":
                    self.assertIsNone(result.version)

    def test_probe_floods_stdout_are_bounded_and_killed(self):
        with tempfile.TemporaryDirectory() as directory:
            candidate = str(write_fake_ffmpeg(directory, "probe_flood"))
            started = time.monotonic()
            result = ffmpeg.probe_ffmpeg(candidate, timeout=2.0)
            elapsed = time.monotonic() - started
            self.assertFalse(result.available)
            self.assertEqual(result.reason, "output_too_large")
            self.assertLess(elapsed, 2.0)

    def test_probe_timeout_is_bounded(self):
        with tempfile.TemporaryDirectory() as directory:
            candidate = str(write_fake_ffmpeg(directory, "probe_hang"))
            started = time.monotonic()
            result = ffmpeg.probe_ffmpeg(candidate, timeout=0.2)
            elapsed = time.monotonic() - started
            self.assertFalse(result.available)
            self.assertEqual(result.reason, "timeout")
            self.assertLess(elapsed, 2.0)

    async def test_async_probe_runs_in_executor(self):
        with tempfile.TemporaryDirectory() as directory:
            candidate = str(write_fake_ffmpeg(directory, "ok"))
            result = await ffmpeg.async_probe_ffmpeg(candidate, timeout=2.0)
            self.assertTrue(result.available)


if __name__ == "__main__":
    unittest.main()
