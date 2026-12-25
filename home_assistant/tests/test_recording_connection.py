"""End-to-end recording flows over the concurrent fake WebSocket session."""

import asyncio
import hashlib
import os
import sys
import threading
import unittest
import uuid
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
from support import (
    DemoServer,
    EndSession,
    FakeHA,
    FakeSocket,
    State,
    binary_chunk,
    bridge,
    connection,
    finish_recording_frame,
    fixed_probe_runner,
    make_probe,
    media,
    start_recording_frame,
)
from recording_support import RecordingTestCase, wait_until
from fake_ffmpeg import FAKE_MP3_FRAME, expected_duration_ms, read_pid, write_fake_ffmpeg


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


DEFAULT_PROBE = object()


class ConnectionRecordingTests(RecordingTestCase):
    def connect(self, socket, server, ha=None, *, probe_runner=DEFAULT_PROBE,
                ffmpeg_path="ffmpeg", pending=None, changed=None):
        if ha is None:
            ha = FakeHA()
        if pending is None:
            pending = {}
        if changed is None:
            changed = asyncio.Event()
        if probe_runner is DEFAULT_PROBE:
            probe_runner = fixed_probe_runner()
        task = asyncio.create_task(bridge._connected(
            ha, socket, pending, changed, None, None, media_root=self.media_root,
            ffmpeg_path=ffmpeg_path, probe_runner=probe_runner,
        ))
        return task, ha, pending, changed

    async def test_passthrough_ready_commit_and_sensor_heartbeat_flow_concurrently(self):
        recording_id = rid(300)
        relative = "recordings/live/track.mp3"
        final_path = self.media_root / relative
        part_path = final_path.with_name(final_path.name + ".part")
        payload = b"live-audio-payload"
        digest = hashlib.sha256(payload).hexdigest()
        server_ready = []
        server_committed = []

        def on_payload(socket, payload_frame):
            kind = payload_frame.get("type")
            if kind == "recording.ready":
                server_ready.append(payload_frame)
                socket.push_json({"type": "recording.commit", "recording_id": recording_id})
            elif kind == "recording.committed":
                server_committed.append(payload_frame)
                socket.push_error(EndSession())

        server = DemoServer(recording_enabled=True, on_payload=on_payload)
        socket = FakeSocket()
        server.attach(socket)

        async def scenario():
            task, ha, pending, changed = self.connect(
                socket, server,
                probe_runner=fixed_probe_runner(make_probe(available=True)),
            )
            await socket.wait_for_type("integration.weather")
            self.assertEqual(socket.sent[0]["recording_capabilities"],
                             ["passthrough", "ogg_transcode"])
            socket.push_json({"type": "recording.settings", "enabled": True})
            socket.push_json(start_recording_frame(recording_id, relative))
            socket.push_binary(binary_chunk(recording_id, 0, payload[:4]))
            socket.push_binary(binary_chunk(recording_id, 1, payload[4:]))
            await wait_until(part_path.exists, message="live part file")
            pending["sensor.room_temperature"] = State(
                "70", {"device_class": "temperature", "unit_of_measurement": "°F"}
            )
            changed.set()
            state_frame = await socket.wait_for_type("integration.state")
            self.assertAlmostEqual(state_frame["sensors"][0]["value"], 21.111111, places=3)
            await socket.wait_for_type("integration.heartbeat")
            socket.push_json(finish_recording_frame(
                recording_id, source_duration_ms=30000,
                expected_byte_size=len(payload), expected_sha256=digest,
            ))
            with self.assertRaises(EndSession):
                await asyncio.wait_for(task, 5)

        with mock.patch.object(connection, "HEARTBEAT_SECONDS", 0.05), \
                mock.patch.object(connection, "FRAME_PACING_SECONDS", 0.0):
            await scenario()
        self.assertEqual(server_ready, [{
            "type": "recording.ready",
            "recording_id": recording_id,
            "byte_size": len(payload),
            "sha256": digest,
            "duration_ms": 30000,
        }])
        self.assertEqual(server_committed[0]["recording_id"], recording_id)
        self.assertTrue(final_path.exists())
        self.assertFalse(part_path.exists())
        self.assertEqual(final_path.read_bytes(), payload)
        types = [item["type"] for item in socket.sent]
        for expected in ("integration.hello", "integration.snapshot", "integration.weather",
                         "integration.state", "integration.heartbeat",
                         "recording.ready", "recording.committed"):
            self.assertIn(expected, types)

    async def test_ogg_transcode_connection_uses_real_probe_on_fake_ffmpeg(self):
        bin_dir = self.media_root / "fake-bin-ogg"
        bin_dir.mkdir()
        script = write_fake_ffmpeg(bin_dir, mode="ok", frames=4)
        recording_id = rid(310)
        relative = "recordings/ogg/live-opus.mp3"
        final_path = self.media_root / relative
        part_path = final_path.with_name(final_path.name + ".part")
        ogg_payload = b"OggS-live-ogg-payload"
        server_ready = []

        def on_payload(socket, payload_frame):
            kind = payload_frame.get("type")
            if kind == "recording.ready":
                server_ready.append(payload_frame)
                socket.push_json({"type": "recording.commit", "recording_id": recording_id})
            elif kind == "recording.committed":
                socket.push_error(EndSession())

        server = DemoServer(recording_enabled=True, on_payload=on_payload)
        socket = FakeSocket()
        server.attach(socket)
        task, _, _, _ = self.connect(socket, server, probe_runner=None, ffmpeg_path=str(script))
        await socket.wait_for_type("integration.weather")
        self.assertEqual(socket.sent[0]["recording_capabilities"],
                         ["passthrough", "ogg_transcode"])
        socket.push_json(start_recording_frame(
            recording_id, relative, storage_mode="ogg_transcode", source_codec="opus",
            output_format="mp3", bitrate_bps=192000, mime="audio/mpeg",
        ))
        socket.push_binary(binary_chunk(recording_id, 0, ogg_payload[:10]))
        socket.push_binary(binary_chunk(recording_id, 1, ogg_payload[10:]))
        socket.push_json(finish_recording_frame(recording_id, source_duration_ms=25000))
        with self.assertRaises(EndSession):
            await asyncio.wait_for(task, 8)
        expected_output = FAKE_MP3_FRAME * 4
        self.assertEqual(server_ready[0]["byte_size"], len(expected_output))
        self.assertEqual(server_ready[0]["sha256"], hashlib.sha256(expected_output).hexdigest())
        self.assertEqual(server_ready[0]["duration_ms"], expected_duration_ms(4))
        self.assertEqual(final_path.read_bytes(), expected_output)
        self.assertFalse(part_path.exists())
        self.assertEqual((bin_dir / "last_input.bin").read_bytes(), ogg_payload)
        pid = read_pid(bin_dir)
        await wait_until(lambda: process_gone(pid), message="ffmpeg reaped")

    async def test_close_mid_passthrough_cleans_part_and_stale_parts_on_connect(self):
        root_nested = self.media_root / "old-station"
        root_nested.mkdir()
        (root_nested / "stale.part").write_bytes(b"stale")
        (self.media_root / "keep.mp3").write_bytes(b"keep")
        server = DemoServer(recording_enabled=True)
        socket = FakeSocket()
        server.attach(socket)
        task, _, _, _ = self.connect(socket, server)
        await socket.wait_for_type("integration.weather")
        self.assertFalse((root_nested / "stale.part").exists())
        self.assertEqual((self.media_root / "keep.mp3").read_bytes(), b"keep")
        recording_id = rid(320)
        relative = "recordings/close/track.mp3"
        final_path = self.media_root / relative
        part_path = final_path.with_name(final_path.name + ".part")
        socket.push_json(start_recording_frame(recording_id, relative))
        socket.push_binary(binary_chunk(recording_id, 0, b"streaming"))
        await wait_until(part_path.exists, message="streaming part")
        socket.push_close()
        with self.assertRaises(ConnectionError):
            await asyncio.wait_for(task, 5)
        self.assertFalse(part_path.exists())
        self.assertFalse(final_path.exists())
        self.assertTrue((self.media_root / "keep.mp3").exists())

    async def test_close_mid_transcode_kills_ffmpeg_and_deletes_part(self):
        bin_dir = self.media_root / "fake-bin-close"
        bin_dir.mkdir()
        script = write_fake_ffmpeg(bin_dir, mode="ok", frames=4)
        server = DemoServer(recording_enabled=True)
        socket = FakeSocket()
        server.attach(socket)
        task, _, _, _ = self.connect(socket, server, probe_runner=None, ffmpeg_path=str(script))
        await socket.wait_for_type("integration.weather")
        recording_id = rid(330)
        relative = "recordings/close-ogg/track.mp3"
        final_path = self.media_root / relative
        part_path = final_path.with_name(final_path.name + ".part")
        socket.push_json(start_recording_frame(
            recording_id, relative, storage_mode="ogg_transcode", source_codec="vorbis",
            output_format="mp3", bitrate_bps=192000, mime="audio/mpeg",
        ))
        socket.push_binary(binary_chunk(recording_id, 0, b"OggS-partial"))
        await wait_until(lambda: part_path.exists() and read_pid(bin_dir) is not None,
                         message="transcode process and part")
        pid = read_pid(bin_dir)
        socket.push_close()
        with self.assertRaises(ConnectionError):
            await asyncio.wait_for(task, 5)
        self.assertFalse(part_path.exists())
        self.assertFalse(final_path.exists())
        await wait_until(lambda: process_gone(pid), message="killed ffmpeg reaped")

    async def test_probe_failure_disables_ogg_while_passthrough_and_discard_work(self):
        bin_dir = self.media_root / "fake-bin-probe"
        bin_dir.mkdir()
        script = write_fake_ffmpeg(bin_dir, mode="probe_no_encoder")
        server = DemoServer(recording_enabled=True)
        socket = FakeSocket()
        server.attach(socket)
        with self.assertLogs("custom_components.rockserver_bridge", level="WARNING") as captured:
            task, _, _, _ = self.connect(
                socket, server, probe_runner=None, ffmpeg_path=str(script)
            )
            await socket.wait_for_type("integration.weather")
            self.assertEqual(socket.sent[0]["recording_capabilities"], ["passthrough"])
            ogg_id = rid(340)
            socket.push_json(start_recording_frame(
                ogg_id, "recordings/no-ffmpeg/track.mp3", storage_mode="ogg_transcode",
                source_codec="opus", output_format="mp3", bitrate_bps=192000, mime="audio/mpeg",
            ))
            error = await socket.wait_for_sent(lambda sent: next(
                (item for item in sent if item.get("type") == "recording.error"), None
            ))
            self.assertEqual(error["code"], "transcoder_unavailable")
            self.assertFalse((self.media_root / "recordings/no-ffmpeg/track.mp3").exists())
            passthrough_id = rid(341)
            relative = "recordings/no-ffmpeg/pass.mp3"
            part_path = (self.media_root / relative).with_name("pass.mp3.part")
            socket.push_json(start_recording_frame(passthrough_id, relative))
            socket.push_binary(binary_chunk(passthrough_id, 0, b"live"))
            await wait_until(part_path.exists, message="passthrough part")
            socket.push_json({"type": "recording.discard", "recording_id": passthrough_id,
                              "reason": "interrupted"})
            await wait_until(lambda: not part_path.exists(), message="discard cleanup")
            socket.push_close()
            with self.assertRaises(ConnectionError):
                await asyncio.wait_for(task, 5)
        text = "\n".join(captured.output)
        self.assertIn("encoder_missing", text)
        for forbidden in (str(script), str(self.media_root), "ffmpeg version"):
            self.assertNotIn(forbidden, text)

    async def test_cancelled_connection_cleans_active_recording(self):
        server = DemoServer(recording_enabled=True)
        socket = FakeSocket()
        server.attach(socket)
        task, _, _, _ = self.connect(socket, server)
        await socket.wait_for_type("integration.weather")
        recording_id = rid(350)
        relative = "recordings/cancel/track.mp3"
        final_path = self.media_root / relative
        part_path = final_path.with_name(final_path.name + ".part")
        socket.push_json(start_recording_frame(recording_id, relative))
        socket.push_binary(binary_chunk(recording_id, 0, b"before-cancel"))
        await wait_until(part_path.exists, message="part before cancel")
        task.cancel()
        with self.assertRaises(asyncio.CancelledError):
            await task
        self.assertFalse(part_path.exists())
        self.assertFalse(final_path.exists())

    async def test_close_during_commit_removes_published_final(self):
        real_commit = media.atomic_commit
        entered = threading.Event()
        release = threading.Event()

        def delayed_commit(part_path, final_path):
            entered.set()
            if not release.wait(3.0):
                raise OSError("test delay timeout")
            return real_commit(part_path, final_path)

        recording_id = rid(360)
        relative = "recordings/commit-close/track.mp3"
        final_path = self.media_root / relative
        part_path = final_path.with_name("track.mp3.part")
        payload = b"close-during-commit"
        digest = hashlib.sha256(payload).hexdigest()

        def on_payload(socket, payload_frame):
            if payload_frame.get("type") == "recording.ready":
                socket.push_json({"type": "recording.commit", "recording_id": recording_id})

        server = DemoServer(recording_enabled=True, on_payload=on_payload)
        socket = FakeSocket()
        server.attach(socket)
        task, _, _, _ = self.connect(socket, server)
        try:
            with mock.patch.object(media, "atomic_commit", delayed_commit):
                await socket.wait_for_type("integration.weather")
                socket.push_json(start_recording_frame(recording_id, relative))
                socket.push_binary(binary_chunk(recording_id, 0, payload))
                socket.push_json(finish_recording_frame(
                    recording_id, source_duration_ms=30000,
                    expected_byte_size=len(payload), expected_sha256=digest,
                ))
                await wait_until(entered.is_set, message="commit entered delay")
                socket.push_close()
                release.set()
                with self.assertRaises(ConnectionError):
                    await asyncio.wait_for(task, 5)
        finally:
            release.set()
            if not task.done():
                task.cancel()
                await asyncio.gather(task, return_exceptions=True)
        self.assertFalse(final_path.exists())
        self.assertFalse(part_path.exists())
        self.assertNotIn("recording.committed", [item["type"] for item in socket.sent])

    async def test_malformed_and_unknown_server_frames_are_ignored(self):
        server = DemoServer(recording_enabled=True)
        socket = FakeSocket()
        server.attach(socket)
        pending = {}
        changed = asyncio.Event()
        task, ha, pending, changed = self.connect(
            socket, server, pending=pending, changed=changed
        )
        await socket.wait_for_type("integration.weather")
        socket.push_text("not valid json")
        socket.push_text('{"type": "unknown.frame", "x": 1}')
        socket.push_text("[]")
        socket.push_binary(b"short")
        socket.push_binary(binary_chunk(rid(990), 0, b"unknown-id"))
        pending["sensor.room_temperature"] = State(
            "68", {"device_class": "temperature", "unit_of_measurement": "°F"}
        )
        changed.set()
        state_frame = await socket.wait_for_type("integration.state")
        self.assertAlmostEqual(state_frame["sensors"][0]["value"], 20.0)
        socket.push_close()
        with self.assertRaises(ConnectionError):
            await asyncio.wait_for(task, 5)


if __name__ == "__main__":
    unittest.main()
