"""Path safety, malformed frames, disk limits, cleanup and log privacy."""

import hashlib
import sys
import tempfile
import unittest
import uuid
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
from support import (
    binary_chunk,
    media,
    protocol,
)
from recording_support import RecordingTestCase, wait_until
from fake_ffmpeg import write_fake_ffmpeg


def rid(index):
    return str(uuid.UUID(int=index))


class PathSafetyTests(RecordingTestCase):
    def test_relative_path_validator_rejects_unsafe_shapes(self):
        self.assertEqual(media.validate_relative_path("recordings/a/t.mp3", "mp3"),
                         ("recordings", "a", "t.mp3"))
        bad_paths = [
            "", ".", "..", "../escape.mp3", "a/../b.mp3", "a/./b.mp3", "a//b.mp3",
            "/etc/passwd.mp3", "\\windows\\evil.mp3", "a\\b.mp3", "C:/evil.mp3",
            "a:b.mp3", "a/\x00b.mp3", "a/\x1fb.mp3", "a/\x7fb.mp3",
            "a/" + "x" * 600 + ".mp3", ".mp3", "folder/", "track.aac",
        ]
        for value in bad_paths:
            with self.assertRaises(media.UnsafePath, msg=repr(value)):
                media.validate_relative_path(value, "mp3")
        with self.assertRaises(media.UnsafePath):
            media.validate_relative_path("track.flac", "mp3")
        with self.assertRaises(media.UnsafePath):
            media.validate_relative_path("track.mp3", "aac")

    async def test_manager_rejects_unsafe_paths_without_writing(self):
        unsafe = [
            "../escape.mp3", "/abs/escape.mp3", "a\\b.mp3", "a:b.mp3",
            "a/./b.mp3", "a//b.mp3", "a/\x00b.mp3", "track.aac",
        ]
        harness = self.harness()
        for index, relative in enumerate(unsafe):
            recording_id = rid(100 + index)
            harness.start(recording_id, relative)
            error = await harness.wait_for(
                lambda sent, recording_id=recording_id: next(
                    (item for item in sent if item.get("recording_id") == recording_id
                     and item.get("type") == "recording.error"), None
                ),
                message=f"invalid_path for {relative!r}",
            )
            self.assertEqual(error["code"], "invalid_path")
        self.assertEqual(harness.manager.active_count, 0)
        self.assertFalse((self.media_root.parent / "escape.mp3").exists())
        self.assertFalse((self.media_root / "escape.mp3").exists())

    async def test_symlink_escape_is_rejected_and_outside_untouched(self):
        harness = self.harness()
        with tempfile.TemporaryDirectory() as outside_dir:
            outside = Path(outside_dir)
            link = self.media_root / "linked"
            try:
                link.symlink_to(outside, target_is_directory=True)
            except OSError:
                self.skipTest("symlinks unavailable")
            recording_id = rid(120)
            harness.start(recording_id, "linked/escape.mp3")
            harness.chunk(recording_id, 0, b"payload")
            error = await harness.wait_type("recording.error")
            self.assertEqual(error["code"], "invalid_path")
            await wait_until(lambda: harness.manager.active_count == 0)
            self.assertFalse((outside / "escape.mp3").exists())
            self.assertFalse((outside / "escape.mp3.part").exists())

    async def test_existing_final_file_is_never_overwritten(self):
        harness = self.harness()
        relative = "recordings/keep/existing.mp3"
        final_path = self.media_root / relative
        final_path.parent.mkdir(parents=True)
        final_path.write_bytes(b"existing-complete")
        recording_id = rid(121)
        harness.start(recording_id, relative)
        error = await harness.wait_type("recording.error")
        self.assertEqual(error["code"], "target_exists")
        await wait_until(lambda: harness.manager.active_count == 0)
        self.assertEqual(final_path.read_bytes(), b"existing-complete")
        self.assertFalse(final_path.with_name("existing.mp3.part").exists())

    def test_cleanup_removes_only_parts_inside_root_without_symlinks(self):
        nested = self.media_root / "one" / "two"
        nested.mkdir(parents=True)
        (nested / "old.part").write_bytes(b"part")
        (nested / "done.mp3").write_bytes(b"done")
        (self.media_root / "foreign.txt").write_bytes(b"foreign")
        with tempfile.TemporaryDirectory() as outside_dir:
            outside = Path(outside_dir)
            target = outside / "target.bin"
            target.write_bytes(b"outside")
            (outside / "evil.part").write_bytes(b"outside-part")
            try:
                (self.media_root / "linkdir").symlink_to(outside, target_is_directory=True)
                (self.media_root / "link.part").symlink_to(target)
            except OSError:
                self.skipTest("symlinks unavailable")
            self.assertEqual(media.cleanup_part_files(self.media_root), 2)
            self.assertFalse((nested / "old.part").exists())
            self.assertFalse((self.media_root / "link.part").is_symlink())
            self.assertEqual((nested / "done.mp3").read_bytes(), b"done")
            self.assertEqual((self.media_root / "foreign.txt").read_bytes(), b"foreign")
            self.assertEqual((outside / "evil.part").read_bytes(), b"outside-part")
            self.assertEqual(target.read_bytes(), b"outside")

    async def test_disk_full_at_start_and_mid_stream(self):
        harness = self.harness()
        relative = "recordings/disk/full.mp3"
        with mock.patch.object(media, "disk_free_bytes", return_value=0):
            recording_id = rid(122)
            harness.start(recording_id, relative)
            harness.chunk(recording_id, 0, b"data")
            error = await harness.wait_type("recording.error")
        self.assertEqual(error["code"], "disk_full")
        await wait_until(lambda: harness.manager.active_count == 0)
        self.assertFalse((self.media_root / relative).exists())
        self.assertFalse((self.media_root / relative).with_name("full.mp3.part").exists())
        harness2 = self.harness()
        relative2 = "recordings/disk/mid-full.mp3"
        with mock.patch.object(media, "disk_free_bytes", side_effect=[10**9, 0, 0]), \
                mock.patch.object(media, "DISK_CHECK_INTERVAL_BYTES", 1):
            recording_id = rid(123)
            harness2.start(recording_id, relative2)
            harness2.chunk(recording_id, 0, b"first-data")
            error = await harness2.wait_type("recording.error")
        self.assertEqual(error["code"], "disk_full")
        await wait_until(lambda: harness2.manager.active_count == 0)
        self.assertFalse((self.media_root / relative2).with_name("mid-full.mp3.part").exists())


class MalformedFrameAndLimitTests(RecordingTestCase):
    async def test_unknown_and_malformed_binary_frames_do_not_affect_active_recording(self):
        harness = self.harness()
        active_id = rid(200)
        relative = "recordings/frames/active.mp3"
        harness.start(active_id, relative)
        harness.chunk(active_id, 0, b"valid")
        harness.raw_chunk(b"short")
        harness.raw_chunk(bytes([1]) + b"\x00" * 15)
        harness.raw_chunk(binary_chunk(rid(999), 0, b"unknown"))
        wrong_version = bytearray(binary_chunk(rid(999), 1, b"bad"))
        wrong_version[0] = 2
        # Unknown id with wrong version is ignored; malformed frames for another id are ignored.
        harness.raw_chunk(bytes(wrong_version))
        self.assertEqual(harness.manager.active_count, 1)
        self.assertEqual(harness.sent, [])
        harness.discard(active_id)
        await wait_until(lambda: harness.manager.active_count == 0)

    async def test_invalid_chunk_bodies_fail_only_target_recording(self):
        cases = [
            lambda recording_id: bytes([2]) + binary_chunk(recording_id, 1, b"x")[1:],
            lambda recording_id: binary_chunk(recording_id, 1, b""),
            lambda recording_id: binary_chunk(recording_id, 1, b"x" * (16 * 1024 + 1)),
        ]
        for index, make_frame in enumerate(cases):
            harness = self.harness()
            bad_id, good_id = rid(210 + index * 2), rid(211 + index * 2)
            bad_path, good_path = f"recordings/bad/bad-{index}.mp3", f"recordings/good/good-{index}.mp3"
            harness.start(bad_id, bad_path)
            harness.start(good_id, good_path)
            harness.chunk(bad_id, 0, b"prefix")
            harness.raw_chunk(make_frame(bad_id))
            error = await harness.wait_type("recording.error")
            self.assertEqual(error["recording_id"], bad_id)
            self.assertEqual(error["code"], "invalid_chunk")
            await wait_until(lambda: (self.media_root / bad_path).with_name(f"bad-{index}.mp3.part").exists() is False)
            self.assertFalse((self.media_root / bad_path).exists())
            payload = b"good-data"
            digest = hashlib.sha256(payload).hexdigest()
            harness.chunk(good_id, 0, payload)
            harness.finish(
                good_id, source_duration_ms=30000,
                expected_byte_size=len(payload), expected_sha256=digest,
            )
            ready = await harness.wait_type("recording.ready")
            self.assertEqual(ready["recording_id"], good_id)
            harness.commit(good_id)
            await harness.wait_type("recording.committed")
            self.assertEqual((self.media_root / good_path).read_bytes(), payload)

    async def test_wrong_sequence_and_duplicate_start_and_path(self):
        harness = self.harness()
        recording_id = rid(230)
        relative = "recordings/seq/track.mp3"
        harness.start(recording_id, relative)
        harness.chunk(recording_id, 0, b"zero")
        harness.chunk(recording_id, 2, b"skip-one")
        error = await harness.wait_type("recording.error")
        self.assertEqual(error["code"], "invalid_sequence")
        await wait_until(lambda: harness.manager.active_count == 0)
        self.assertFalse((self.media_root / relative).with_name("track.mp3.part").exists())
        duplicate_id = rid(231)
        harness.start(duplicate_id, "recordings/seq/one.mp3")
        harness.start(duplicate_id, "recordings/seq/two.mp3")
        error = await harness.wait_for(
            lambda sent: next(
                (item for item in sent if item.get("recording_id") == duplicate_id
                 and item.get("type") == "recording.error" and item.get("code") == "duplicate_recording"), None
            )
        )
        self.assertEqual(error["code"], "duplicate_recording")
        other_id = rid(232)
        harness.start(other_id, "recordings/seq/one.mp3")
        error = await harness.wait_for(
            lambda sent: next(
                (item for item in sent if item.get("recording_id") == other_id
                 and item.get("type") == "recording.error" and item.get("code") == "duplicate_path"), None
            )
        )
        self.assertEqual(error["code"], "duplicate_path")
        harness.discard(duplicate_id)
        await wait_until(lambda: harness.manager.active_count == 0)

    async def test_invalid_start_and_finish_fields_are_bounded(self):
        harness = self.harness()
        harness.manager.handle_start({"type": "recording.start", "recording_id": "bad"})
        self.assertEqual(harness.sent, [])
        for index, frame in enumerate((
            {"recording_id": rid(240), "relative_path": "a.mp3", "storage_mode": "nope",
             "source_codec": "mp3", "output_format": "mp3", "mime": "audio/mpeg",
             "bitrate_bps": 128000, "started_at": "2026-11-13T00:00:00Z"},
            {"recording_id": rid(241), "relative_path": "a.mp3", "storage_mode": "passthrough",
             "source_codec": "aac", "output_format": "mp3", "mime": "audio/mpeg",
             "bitrate_bps": 128000, "started_at": "2026-11-13T00:00:00Z"},
            {"recording_id": rid(242), "relative_path": "a.mp3", "storage_mode": "passthrough",
             "source_codec": "mp3", "output_format": "mp3", "mime": "audio/aac",
             "bitrate_bps": 128000, "started_at": "2026-11-13T00:00:00Z"},
            {"recording_id": rid(243), "relative_path": "a.mp3", "storage_mode": "passthrough",
             "source_codec": "mp3", "output_format": "mp3", "mime": "audio/mpeg",
             "bitrate_bps": True, "started_at": "2026-11-13T00:00:00Z"},
        )):
            harness.manager.handle_start(frame)
            error = await harness.wait_for(
                lambda sent, index=index: next(
                    (item for item in sent if item.get("recording_id") == rid(240 + index)
                     and item.get("type") == "recording.error"), None
                )
            )
            self.assertEqual(error["code"], "invalid_start")
        # Malformed finish variants fail with invalid_finish and remove the part.
        for index, finish in enumerate((
            {"source_duration_ms": 0, "expected_byte_size": 1, "expected_sha256": "0" * 64},
            {"source_duration_ms": 30000, "expected_byte_size": None, "expected_sha256": None},
            {"source_duration_ms": 30000, "expected_byte_size": 1, "expected_sha256": "short"},
            {"source_duration_ms": 24 * 60 * 60 * 1000 + 1, "expected_byte_size": 1, "expected_sha256": "0" * 64},
        )):
            recording_id = rid(250 + index)
            relative = f"recordings/finish/bad-{index}.mp3"
            harness.start(recording_id, relative)
            harness.chunk(recording_id, 0, b"data")
            harness.manager.handle_finish({"type": "recording.finish", "recording_id": recording_id, **finish})
            error = await harness.wait_for(
                lambda sent, recording_id=recording_id: next(
                    (item for item in sent if item.get("recording_id") == recording_id
                     and item.get("type") == "recording.error"), None
                )
            )
            self.assertEqual(error["code"], "invalid_finish")
            await wait_until(lambda: harness.manager.active_count == 0)
            self.assertFalse((self.media_root / relative).with_name(Path(relative).name + ".part").exists())

    async def test_protocol_helpers_bound_codes_and_reject_bad_fields(self):
        self.assertEqual(protocol.bound_code("ok_code-1"), "ok_code-1")
        self.assertEqual(protocol.bound_code("BAD CODE"), "internal_error")
        self.assertEqual(protocol.bound_code("x" * 65), "internal_error")
        self.assertIsNone(protocol.parse_settings({"enabled": 1}))
        with self.assertRaises(protocol.RecordingProblem):
            protocol.validate_finish({"recording_id": rid(260), "source_duration_ms": 20000,
                                      "expected_byte_size": 1, "expected_sha256": "0" * 64},
                                     "ogg_transcode")

    async def test_failure_and_stderr_never_leak_to_logs(self):
        script_dir = self.media_root / "fake-privacy"
        script_dir.mkdir()
        script = write_fake_ffmpeg(script_dir, mode="transcode_fail")
        harness = self.harness(transcode_available=True, ffmpeg_path=str(script))
        recording_id = rid(270)
        relative = "recordings/Secret Album/track.mp3"
        marker = b"SECRET_AUDIO_MARKER"
        logging_assertion = self.assertLogs("custom_components.rockserver_bridge", level="WARNING")
        with logging_assertion as captured:
            harness.start(
                recording_id, relative, storage_mode="ogg_transcode",
                source_codec="opus", output_format="mp3", bitrate_bps=192000, mime="audio/mpeg",
            )
            harness.chunk(recording_id, 0, marker)
            harness.finish(recording_id, source_duration_ms=25000)
            error = await harness.wait_type("recording.error")
            self.assertEqual(error["code"], "transcode_failed")
        text = "\n".join(captured.output)
        self.assertIn("transcode_failed", text)
        for forbidden in ("Secret Album", "recordings/", "SECRET_AUDIO_MARKER",
                          "secret stderr content", "ha1.", hashlib.sha256(marker).hexdigest()):
            self.assertNotIn(forbidden, text)
        self.assertFalse((self.media_root / relative).exists())


if __name__ == "__main__":
    unittest.main()
