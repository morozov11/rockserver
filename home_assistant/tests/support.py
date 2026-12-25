"""Offline HA/aiohttp stubs and deterministic bridge test doubles."""

import asyncio
from datetime import datetime, timezone
import importlib
import json
from pathlib import Path
import sys
import types

ROOT = Path(__file__).resolve().parents[1]
for entry in (str(ROOT), str(Path(__file__).resolve().parent)):
    if entry not in sys.path:
        sys.path.insert(0, entry)

try:
    import aiohttp
except ModuleNotFoundError:
    aiohttp = types.ModuleType("aiohttp")

    class WSServerHandshakeError(Exception):
        def __init__(self, *args, status=None, **kwargs):
            super().__init__(*args)
            self.status = status

    class WSMsgType:
        TEXT = 1
        BINARY = 2
        PING = 3
        PONG = 4
        CLOSE = 5
        CLOSED = 6
        CLOSING = 7
        ERROR = 8

    aiohttp.WSServerHandshakeError = WSServerHandshakeError
    aiohttp.WSMsgType = WSMsgType
    sys.modules["aiohttp"] = aiohttp


if "homeassistant" not in sys.modules:
    vol = types.ModuleType("voluptuous")
    vol.ALLOW_EXTRA = object()
    vol.Schema = lambda value, **_: value
    vol.Required = lambda value, **_: value
    vol.Optional = lambda value, **_: ("optional", value)
    vol.All = lambda *values: values
    vol.Length = lambda **values: values
    sys.modules["voluptuous"] = vol

    ha = types.ModuleType("homeassistant")
    ha_core = types.ModuleType("homeassistant.core")
    ha_core.HomeAssistant = object
    ha_core.Event = object
    ha_core.callback = lambda func: func
    ha_helpers = types.ModuleType("homeassistant.helpers")
    ha_cv = types.ModuleType("homeassistant.helpers.config_validation")
    ha_cv.string = str
    ha_cv.ensure_list = list
    ha_aio = types.ModuleType("homeassistant.helpers.aiohttp_client")
    ha_aio.async_get_clientsession = lambda _: None
    ha_const = types.ModuleType("homeassistant.const")
    ha_const.EVENT_HOMEASSISTANT_STOP = "stop"

    class FakeConfigFlow:
        config_entry = None

        def __init_subclass__(cls, **kwargs):
            pass

        async def async_set_unique_id(self, value):
            self.unique_id = value

        def _abort_if_unique_id_configured(self):
            pass

        def async_create_entry(self, **kwargs):
            return {"type": "create_entry", **kwargs}

        def async_show_form(self, **kwargs):
            return {"type": "form", **kwargs}

        def async_on_unload(self, func):
            self._on_unload = func

        def add_update_listener(self, listener):
            return listener

    ha_entries = types.ModuleType("homeassistant.config_entries")
    ha_entries.ConfigFlow = FakeConfigFlow
    ha_entries.OptionsFlow = FakeConfigFlow
    ha_selector = types.ModuleType("homeassistant.helpers.selector")
    ha_selector.TextSelector = lambda config: config
    ha_selector.TextSelectorConfig = lambda **kwargs: kwargs
    ha_selector.TextSelectorType = types.SimpleNamespace(PASSWORD="password")
    sys.modules.update({
        "homeassistant": ha,
        "homeassistant.core": ha_core,
        "homeassistant.helpers": ha_helpers,
        "homeassistant.helpers.config_validation": ha_cv,
        "homeassistant.helpers.aiohttp_client": ha_aio,
        "homeassistant.const": ha_const,
        "homeassistant.config_entries": ha_entries,
        "homeassistant.helpers.selector": ha_selector,
    })

bridge = importlib.import_module("custom_components.rockserver_bridge")
normalize = importlib.import_module("custom_components.rockserver_bridge.normalization")
config_flow = importlib.import_module("custom_components.rockserver_bridge.config_flow")
connection = importlib.import_module("custom_components.rockserver_bridge.connection")
ffmpeg = importlib.import_module("custom_components.rockserver_bridge.ffmpeg")
media = importlib.import_module("custom_components.rockserver_bridge.media")
protocol = importlib.import_module("custom_components.rockserver_bridge.protocol")
recordings = importlib.import_module("custom_components.rockserver_bridge.recordings")
session = importlib.import_module("custom_components.rockserver_bridge.session")
passthrough = importlib.import_module("custom_components.rockserver_bridge.passthrough")
transcode = importlib.import_module("custom_components.rockserver_bridge.transcode")
recording_base = importlib.import_module("custom_components.rockserver_bridge.recording_base")


class EndSession(Exception):
    """Test-controlled end of a fake server connection."""


class State:
    def __init__(self, state, attributes=None):
        self.state = state
        self.attributes = attributes or {}
        self.last_updated = datetime.now(timezone.utc)


class FakeStates:
    def __init__(self):
        self.values = {
            "sensor.room_temperature": State("68", {"device_class": "temperature", "unit_of_measurement": "°F"}),
            "weather.home": State("cloudy", {"temperature": 8, "temperature_unit": "°C"}),
        }

    def get(self, entity):
        return self.values.get(entity)


class FakeServices:
    def __init__(self):
        self.calls = 0

    async def async_call(self, domain, action, data, **kwargs):
        assert (domain, action, data) == ("weather", "get_forecasts", {"type": "daily"})
        assert kwargs["return_response"]
        self.calls += 1
        return {"weather.home": {"forecast": [{"datetime": "2026-11-13T00:00:00Z", "temperature": 9}]}}


class FakeHA:
    def __init__(self):
        self.states = FakeStates()
        self.services = FakeServices()


class _CloseSentinel:
    pass


CLOSE = _CloseSentinel()


class FakeSocket:
    """Async inbox/outbox WebSocket double used by ``_connected`` tests."""

    def __init__(self, handler=None):
        self.sent = []
        self.inbox = asyncio.Queue()
        self.handler = handler
        self.closed = False
        self._changed = asyncio.Event()

    async def send_json(self, payload):
        if self.closed:
            raise ConnectionError("socket closed")
        self.sent.append(json.loads(json.dumps(payload)))
        self._changed.set()
        if self.handler is not None:
            self.handler(self, payload)

    def push_json(self, payload):
        self.inbox.put_nowait(json.dumps(payload))

    def push_text(self, text):
        self.inbox.put_nowait(text)

    def push_binary(self, data):
        self.inbox.put_nowait(bytes(data))

    def push_error(self, error):
        self.inbox.put_nowait(error)

    def push_close(self):
        self.closed = True
        self.inbox.put_nowait(CLOSE)

    async def receive(self):
        if self.closed and self.inbox.empty():
            return None
        item = await self.inbox.get()
        if isinstance(item, BaseException):
            raise item
        if item is CLOSE:
            return None
        return item

    async def close(self):
        if not self.closed:
            self.closed = True
            self.inbox.put_nowait(CLOSE)

    async def wait_for_sent(self, predicate, timeout=3.0):
        loop = asyncio.get_running_loop()
        deadline = loop.time() + timeout
        while True:
            value = predicate(self.sent)
            if value:
                return value
            remaining = deadline - loop.time()
            if remaining <= 0:
                raise AssertionError(f"expected frame not sent; sent={self.sent!r}")
            self._changed.clear()
            value = predicate(self.sent)
            if value:
                return value
            try:
                await asyncio.wait_for(self._changed.wait(), remaining)
            except asyncio.TimeoutError:
                pass

    async def wait_for_type(self, kind, timeout=3.0, start=0):
        return await self.wait_for_sent(
            lambda sent: next(
                (item for item in sent[start:] if item.get("type") == kind), None
            ),
            timeout=timeout,
        )


def make_welcome(
    allowed_sensors=("sensor.room_temperature",),
    weather_entity="weather.home",
    recording_enabled=False,
    capabilities=("recordings",),
    protocol_version=2,
):
    return {
        "type": "integration.welcome",
        "protocol_version": protocol_version,
        "integration_id": "00000000-0000-4000-8000-000000000001",
        "epoch": "00000000-0000-4000-8000-000000000002",
        "allowed_sensors": list(allowed_sensors),
        "weather_entity": weather_entity,
        "max_frame_bytes": 65536,
        "heartbeat_seconds": 30,
        "capabilities": list(capabilities),
        "recording_enabled": recording_enabled,
    }


_DEFAULT_WELCOME = object()


class DemoServer:
    """Sync fake server answering hello/snapshot/state/weather/heartbeat frames."""

    def __init__(
        self,
        *,
        welcome=_DEFAULT_WELCOME,
        recording_enabled=False,
        stop_after_heartbeats=None,
        on_payload=None,
    ):
        self.welcome = (
            make_welcome(recording_enabled=recording_enabled)
            if welcome is _DEFAULT_WELCOME else welcome
        )
        self.stop_after_heartbeats = stop_after_heartbeats
        self.on_payload = on_payload
        self.heartbeats = 0
        self.socket = None

    def attach(self, socket):
        self.socket = socket
        socket.handler = self.handle
        return socket

    def handle(self, socket, payload):
        kind = payload.get("type")
        if kind == "integration.hello":
            socket.push_json(self.welcome)
        elif kind in ("integration.snapshot", "integration.state", "integration.weather"):
            socket.push_json({"type": "integration.ack", "revision": payload["revision"]})
        elif kind == "integration.heartbeat":
            self.heartbeats += 1
            if self.stop_after_heartbeats is not None and self.heartbeats >= self.stop_after_heartbeats:
                socket.push_error(EndSession())
            else:
                socket.push_json({"type": "integration.heartbeat", "revision": 0})
        if self.on_payload is not None:
            self.on_payload(socket, payload)


def make_handshake_error(status):
    """Build an aiohttp WSServerHandshakeError with a given HTTP status."""
    try:
        return aiohttp.WSServerHandshakeError(None, (), status=status)
    except TypeError:
        return aiohttp.WSServerHandshakeError(None, (), message="", status=status)


def make_probe(available=True, version="8.1.2-fake", reason=None):
    return ffmpeg.FfmpegProbe(available=available, version=version if available else None,
                              reason=reason if not available else None)


def fixed_probe_runner(probe=None):
    result = probe if probe is not None else make_probe(available=False, reason="disabled")
    return lambda _path: result


def start_recording_frame(
    recording_id,
    relative_path,
    storage_mode="passthrough",
    source_codec="mp3",
    output_format="mp3",
    bitrate_bps=128000,
    mime=None,
    started_at="2026-11-13T00:00:00Z",
):
    if mime is None:
        mime = "audio/mpeg" if output_format == "mp3" else "audio/aac"
    return {
        "type": "recording.start",
        "recording_id": str(recording_id),
        "relative_path": relative_path,
        "storage_mode": storage_mode,
        "source_codec": source_codec,
        "output_format": output_format,
        "mime": mime,
        "bitrate_bps": bitrate_bps,
        "started_at": started_at,
    }


def finish_recording_frame(
    recording_id,
    source_duration_ms=60000,
    expected_byte_size=None,
    expected_sha256=None,
):
    return {
        "type": "recording.finish",
        "recording_id": str(recording_id),
        "source_duration_ms": source_duration_ms,
        "expected_byte_size": expected_byte_size,
        "expected_sha256": expected_sha256,
    }


def commit_recording_frame(recording_id):
    return {"type": "recording.commit", "recording_id": str(recording_id)}


def discard_recording_frame(recording_id, reason="interrupted"):
    return {"type": "recording.discard", "recording_id": str(recording_id), "reason": reason}


def binary_chunk(recording_id, seq, payload):
    import uuid

    return bytes([1]) + uuid.UUID(str(recording_id)).bytes + int(seq).to_bytes(4, "big") + payload
