"""Deterministic fake HA and RockServer checks; no network or HA install required."""

import asyncio
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from support import (
    EndSession,
    FakeHA,
    FakeSocket,
    State,
    DemoServer,
    bridge,
    config_flow,
    connection,
    fixed_probe_runner,
    normalize,
)


class ConfigSchemaTests(unittest.TestCase):
    def test_visual_setup_does_not_require_yaml_configuration(self):
        self.assertIn(("optional", bridge.DOMAIN), bridge.CONFIG_SCHEMA)
        inner = bridge.CONFIG_SCHEMA[("optional", bridge.DOMAIN)]
        self.assertIn(("optional", "media_root"), inner)
        self.assertIn(("optional", "ffmpeg_path"), inner)

    def test_media_root_and_ffmpeg_validation(self):
        self.assertTrue(bridge._valid_media_root("/media/rockserver"))
        self.assertTrue(bridge._valid_media_root("/tmp/tmp123456"))
        self.assertTrue(bridge._valid_media_root("/home/alex/rockserver-media"))
        self.assertFalse(bridge._valid_media_root("relative/path"))
        self.assertFalse(bridge._valid_media_root("/media/rockserver\x00"))
        self.assertFalse(bridge._valid_media_root(""))
        for forbidden in ("/", "/media", "/media/", "/config", "/home", "/root",
                          "/etc", "/usr", "/var", "/tmp", "/media/", "/tmp/../media"):
            self.assertFalse(bridge._valid_media_root(forbidden), msg=forbidden)
        self.assertTrue(bridge._valid_ffmpeg_path("ffmpeg"))
        self.assertFalse(bridge._valid_ffmpeg_path(""))
        self.assertFalse(bridge._valid_ffmpeg_path("ffmpeg\n"))


class BridgeTests(unittest.IsolatedAsyncioTestCase):
    async def test_fake_ha_resyncs_to_fake_server_after_reconnect(self):
        ha = FakeHA()
        for local_sensors, local_weather in (({"sensor.room_temperature"}, "weather.home"), (None, None)):
            with tempfile.TemporaryDirectory() as media_root:
                socket = FakeSocket()
                server = DemoServer(
                    on_payload=lambda sock, payload: sock.push_error(EndSession())
                    if payload.get("type") == "integration.weather" else None
                )
                server.attach(socket)
                selected = set()
                with self.assertRaises(EndSession):
                    await asyncio.wait_for(
                        bridge._connected(
                            ha, socket, {}, asyncio.Event(), local_sensors, local_weather,
                            selected, media_root=media_root,
                            probe_runner=fixed_probe_runner(),
                        ),
                        5,
                    )
                self.assertEqual(
                    [message["type"] for message in socket.sent],
                    ["integration.hello", "integration.snapshot", "integration.weather"],
                )
                self.assertEqual(socket.sent[0]["protocol_version"], 2)
                self.assertEqual(socket.sent[0]["recording_capabilities"], ["passthrough"])
                self.assertAlmostEqual(socket.sent[1]["sensors"][0]["value"], 20)
                self.assertEqual(socket.sent[2]["weather"]["forecast"][0]["temperature"], 9)
                self.assertEqual(selected, {"sensor.room_temperature", "weather.home"})

    async def test_heartbeat_is_sent_despite_continuous_state_events(self):
        ha = FakeHA()
        with tempfile.TemporaryDirectory() as media_root:
            socket = FakeSocket()
            server = DemoServer(stop_after_heartbeats=2)
            server.attach(socket)
            changed = asyncio.Event()
            original_heartbeat = connection.HEARTBEAT_SECONDS
            original_pacing = connection.FRAME_PACING_SECONDS

            async def spam_events():
                while True:
                    changed.set()
                    await asyncio.sleep(0.001)

            connection.HEARTBEAT_SECONDS = 0.02
            connection.FRAME_PACING_SECONDS = 0.0
            spinner = asyncio.create_task(spam_events())
            try:
                with self.assertRaises(EndSession):
                    await asyncio.wait_for(
                        bridge._connected(
                            ha, socket, {}, changed, None, None,
                            media_root=media_root, probe_runner=fixed_probe_runner(),
                        ),
                        2,
                    )
            finally:
                spinner.cancel()
                await asyncio.gather(spinner, return_exceptions=True)
                connection.HEARTBEAT_SECONDS = original_heartbeat
                connection.FRAME_PACING_SECONDS = original_pacing
            self.assertGreaterEqual(
                sum(1 for item in socket.sent if item["type"] == "integration.heartbeat"), 2
            )

    def test_missing_unknown_and_unsupported_sensor_values(self):
        self.assertEqual(normalize.sensor_reading("sensor.missing", None)["quality"], "unavailable")
        self.assertIsNone(normalize.sensor_reading("sensor.x", State("unknown"))["value"])
        unsupported = State("12", {"device_class": "pressure", "unit_of_measurement": "psi"})
        self.assertEqual(normalize.sensor_reading("sensor.x", unsupported)["quality"], "unknown")

    def test_percentage_sensor_without_device_class_is_supported_without_inventing_values(self):
        percent = normalize.sensor_reading(
            "sensor.192_168_31_77_cpu_usage",
            State("17.4", {"unit_of_measurement": "%", "friendly_name": "CPU usage"}),
        )
        self.assertEqual(percent["quality"], "ok")
        self.assertEqual(percent["value"], 17.4)
        self.assertEqual(percent["unit"], "%")
        self.assertIsNone(percent["device_class"])
        unavailable = normalize.sensor_reading(
            "sensor.192_168_31_77_memory_usage",
            State("unavailable", {"unit_of_measurement": "%", "friendly_name": "Memory usage"}),
        )
        self.assertEqual(unavailable["quality"], "unavailable")
        self.assertIsNone(unavailable["value"])

    async def test_visual_config_flow_accepts_only_wss_and_bridge_key(self):
        flow = config_flow.RockServerConfigFlow()
        invalid = await flow.async_step_user({"server_url": "http://homeassist/api", "credential": "ha1.invalid"})
        self.assertEqual(invalid["errors"]["base"], "invalid_credentials")
        malformed = await flow.async_step_user({"server_url": "wss://[broken", "credential": "ha1." + "a" * 64})
        self.assertEqual(malformed["errors"]["base"], "invalid_credentials")
        valid = await flow.async_step_user({"server_url": config_flow.DEFAULT_URL, "credential": "ha1." + "a" * 64})
        self.assertEqual(valid["type"], "create_entry")
        self.assertEqual(valid["data"]["media_root"], config_flow.DEFAULT_MEDIA_ROOT)
        self.assertEqual(valid["data"]["ffmpeg_path"], config_flow.DEFAULT_FFMPEG_PATH)
        for bad_media_root in ("relative/media", "/", "/media", "/tmp"):
            bad_root = await flow.async_step_user({
                "server_url": config_flow.DEFAULT_URL,
                "credential": "ha1." + "a" * 64,
                "media_root": bad_media_root,
            })
            self.assertEqual(bad_root["errors"]["base"], "invalid_media_root", msg=bad_media_root)
        custom = await flow.async_step_user({
            "server_url": config_flow.DEFAULT_URL,
            "credential": "ha1." + "a" * 64,
            "media_root": "/tmp/media",
            "ffmpeg_path": "/usr/bin/ffmpeg",
        })
        self.assertEqual(custom["type"], "create_entry")
        self.assertEqual(custom["data"]["media_root"], "/tmp/media")

    async def test_options_flow_updates_media_root_and_preserves_key_validation(self):
        entry = type("Entry", (), {
            "data": {"server_url": config_flow.DEFAULT_URL, "credential": "ha1." + "a" * 64},
            "options": {},
        })()
        flow = config_flow.RockServerOptionsFlow()
        flow.config_entry = entry
        form = await flow.async_step_init()
        self.assertEqual(form["type"], "form")
        updated = await flow.async_step_init({
            "server_url": config_flow.DEFAULT_URL,
            "credential": "ha1." + "b" * 64,
            "media_root": "/media/rockserver2",
            "ffmpeg_path": "/usr/bin/ffmpeg",
        })
        self.assertEqual(updated["type"], "create_entry")
        self.assertEqual(updated["data"]["media_root"], "/media/rockserver2")
        self.assertEqual(updated["data"]["ffmpeg_path"], "/usr/bin/ffmpeg")
        bad = await flow.async_step_init({
            "server_url": config_flow.DEFAULT_URL,
            "credential": "ha1." + "b" * 64,
            "media_root": "relative",
        })
        self.assertEqual(bad["errors"]["base"], "invalid_media_root")


if __name__ == "__main__":
    unittest.main()
