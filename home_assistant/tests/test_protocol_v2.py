"""Protocol v2 handshake, welcome validation, reconnect/backoff and settings."""

import asyncio
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
from support import (
    EndSession,
    FakeHA,
    FakeSocket,
    DemoServer,
    bridge,
    connection,
    fixed_probe_runner,
    make_handshake_error,
    make_probe,
    make_welcome,
    recordings,
    session,
)
from recording_support import wait_until


class StopLoop(Exception):
    pass


class FakeBus:
    def __init__(self):
        self.listener = None
        self.unsubscribed = False

    def async_listen(self, event, callback):
        self.listener = callback

        def unsubscribe():
            self.unsubscribed = True

        return unsubscribe

    def async_listen_once(self, event, callback):
        return lambda: None


class RunHA:
    def __init__(self):
        self.bus = FakeBus()


class FailingContext:
    def __init__(self, error):
        self.error = error

    async def __aenter__(self):
        raise self.error

    async def __aexit__(self, exc_type, exc, tb):
        return False


class FailingSession:
    def __init__(self, error):
        self.error = error
        self.connects = 0

    def ws_connect(self, *args, **kwargs):
        self.connects += 1
        return FailingContext(self.error)


class ProtocolV2Tests(unittest.IsolatedAsyncioTestCase):
    async def test_hello_advertises_v2_and_probe_capabilities(self):
        ha = FakeHA()
        for available, expected in (
            (True, ["passthrough", "ogg_transcode"]),
            (False, ["passthrough"]),
        ):
            with tempfile.TemporaryDirectory() as media_root:
                socket = FakeSocket()
                server = DemoServer(
                    on_payload=lambda sock, payload: sock.push_error(EndSession())
                    if payload.get("type") == "integration.weather" else None
                )
                server.attach(socket)
                with self.assertRaises(EndSession):
                    await asyncio.wait_for(
                        bridge._connected(
                            ha, socket, {}, asyncio.Event(), None, None,
                            media_root=media_root,
                            probe_runner=fixed_probe_runner(
                                make_probe(available=available, reason="not_found")
                            ),
                        ),
                        5,
                    )
                hello = socket.sent[0]
                self.assertEqual(hello, {
                    "type": "integration.hello",
                    "protocol_version": 2,
                    "recording_capabilities": expected,
                })

    async def test_welcome_requires_v2_recordings_capability_and_setting(self):
        ha = FakeHA()
        valid = make_welcome()
        invalid_welcomes = [
            {**valid, "protocol_version": 1},
            {**valid, "capabilities": []},
            {k: v for k, v in valid.items() if k != "recording_enabled"},
            {**valid, "recording_enabled": "yes"},
            {**valid, "allowed_sensors": "sensor.room_temperature"},
            {**valid, "weather_entity": None},
            {"type": "integration.welcome"},
        ]
        for welcome in invalid_welcomes:
            with tempfile.TemporaryDirectory() as media_root:
                socket = FakeSocket()
                server = DemoServer(welcome=welcome)
                server.attach(socket)
                with self.assertRaises(RuntimeError, msg=f"welcome={welcome!r}"):
                    await asyncio.wait_for(
                        bridge._connected(
                            ha, socket, {}, asyncio.Event(), None, None,
                            media_root=media_root, probe_runner=fixed_probe_runner(),
                        ),
                        5,
                    )
                self.assertEqual([item["type"] for item in socket.sent], ["integration.hello"])

    async def test_ack_revision_mismatch_fails_connection(self):
        ha = FakeHA()

        def handler(socket, payload):
            if payload["type"] == "integration.hello":
                socket.push_json(make_welcome())
            elif payload["type"] == "integration.snapshot":
                socket.push_json({"type": "integration.ack", "revision": 99})

        with tempfile.TemporaryDirectory() as media_root:
            socket = FakeSocket(handler)
            with self.assertRaises(RuntimeError):
                await asyncio.wait_for(
                    bridge._connected(
                        ha, socket, {}, asyncio.Event(), None, None,
                        media_root=media_root, probe_runner=fixed_probe_runner(),
                    ),
                    5,
                )
            self.assertEqual(
                [item["type"] for item in socket.sent],
                ["integration.hello", "integration.snapshot"],
            )

    async def test_run_backoff_401_and_startup_part_cleanup(self):
        for error, low, high in (
            (RuntimeError("boom"), 2.0, 2.5),
            (make_handshake_error(401), 300.0, 305.0),
            (make_handshake_error(502), 2.0, 2.5),
        ):
            hass = RunHA()
            session = FailingSession(error)
            delays = []

            async def fake_sleep(delay, *args, **kwargs):
                delays.append(delay)
                raise StopLoop()

            with tempfile.TemporaryDirectory() as media_root:
                root = Path(media_root)
                nested = root / "station"
                nested.mkdir()
                (nested / "old.part").write_bytes(b"partial")
                (root / "keep.mp3").write_bytes(b"complete")
                with mock.patch.object(bridge, "async_get_clientsession", lambda _hass: session), \
                        mock.patch.object(asyncio, "sleep", fake_sleep):
                    with self.assertRaises(StopLoop):
                        await bridge._run(
                            hass, "wss://example.invalid/api/v1/integrations/home-assistant/connect",
                            "ha1." + "a" * 64, None, None, media_root=media_root,
                            probe_runner=fixed_probe_runner(),
                        )
                self.assertEqual(session.connects, 1)
                self.assertEqual(len(delays), 1)
                self.assertGreaterEqual(delays[0], low)
                self.assertLessEqual(delays[0], high)
                self.assertFalse((nested / "old.part").exists())
                self.assertEqual((root / "keep.mp3").read_bytes(), b"complete")
                self.assertTrue(hass.bus.unsubscribed)

    async def test_forecast_refresh_keeps_working_with_concurrent_reader(self):
        ha = FakeHA()
        original_forecast = connection.FORECAST_REFRESH_SECONDS
        original_pacing = connection.FRAME_PACING_SECONDS
        original_heartbeat = connection.HEARTBEAT_SECONDS
        connection.FORECAST_REFRESH_SECONDS = 0.01
        connection.FRAME_PACING_SECONDS = 0.0
        connection.HEARTBEAT_SECONDS = 0.02
        try:
            with tempfile.TemporaryDirectory() as media_root:
                socket = FakeSocket()

                def on_payload(sock, payload):
                    if payload.get("type") == "integration.weather":
                        count = sum(1 for item in sock.sent if item.get("type") == "integration.weather")
                        if count >= 2:
                            sock.push_error(EndSession())

                server = DemoServer(on_payload=on_payload)
                server.attach(socket)
                with self.assertRaises(EndSession):
                    await asyncio.wait_for(
                        bridge._connected(
                            ha, socket, {}, asyncio.Event(), None, None,
                            media_root=media_root, probe_runner=fixed_probe_runner(),
                        ),
                        3,
                    )
                weather_frames = [item for item in socket.sent if item.get("type") == "integration.weather"]
                self.assertGreaterEqual(len(weather_frames), 2)
                self.assertGreaterEqual(ha.services.calls, 2)
                self.assertEqual(weather_frames[0]["weather"]["forecast"][0]["temperature"], 9)
        finally:
            connection.FORECAST_REFRESH_SECONDS = original_forecast
            connection.FRAME_PACING_SECONDS = original_pacing
            connection.HEARTBEAT_SECONDS = original_heartbeat

    async def test_welcome_enabled_and_settings_reach_recording_manager(self):
        with tempfile.TemporaryDirectory() as media_root:
            socket = FakeSocket()
            server = DemoServer(welcome=make_welcome(recording_enabled=True))
            server.attach(socket)
            bridge_session = session.BridgeSession(socket)
            manager = recordings.RecordingManager(
                media_root=media_root,
                ffmpeg_path="ffmpeg",
                transcode_available=False,
                send=bridge_session.send_json,
            )
            bridge_session.attach_manager(manager)
            reader = asyncio.create_task(bridge_session.read_loop())
            sender = asyncio.create_task(connection._send_loop(
                bridge_session, FakeHA(), {}, asyncio.Event(), None, None, None,
                ["passthrough"],
            ))
            try:
                await socket.wait_for_type("integration.weather")
                self.assertTrue(manager.recording_enabled)
                socket.push_json({"type": "recording.settings", "enabled": False})
                await wait_until(lambda: not manager.recording_enabled, message="settings disabled")
                socket.push_json({"type": "recording.settings", "enabled": True})
                await wait_until(lambda: manager.recording_enabled, message="settings enabled")
            finally:
                sender.cancel()
                reader.cancel()
                await asyncio.gather(reader, sender, return_exceptions=True)
                await manager.close()

    async def test_recording_settings_handler_is_stored_and_bounded(self):
        async def noop(_payload):
            return None

        with tempfile.TemporaryDirectory() as media_root:
            manager = recordings.RecordingManager(
                media_root=media_root,
                ffmpeg_path="ffmpeg",
                transcode_available=False,
                send=noop,
            )
            self.assertFalse(manager.recording_enabled)
            manager.handle_settings({"type": "recording.settings", "enabled": True})
            self.assertTrue(manager.recording_enabled)
            manager.handle_settings({"type": "recording.settings", "enabled": False})
            self.assertFalse(manager.recording_enabled)
            manager.handle_settings({"type": "recording.settings", "enabled": "yes"})
            self.assertFalse(manager.recording_enabled)
            manager.handle_settings("not a dict")
            self.assertFalse(manager.recording_enabled)
            await manager.close()


if __name__ == "__main__":
    unittest.main()
