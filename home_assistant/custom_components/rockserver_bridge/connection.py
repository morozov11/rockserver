"""Concurrent bridge connection: handshake, sensor pacing and frame dispatch."""

import asyncio
from datetime import datetime, timezone
import inspect
import logging
import time

from . import ffmpeg, media, protocol
from .normalization import sensor_reading, weather_reading
from .recordings import RecordingManager
from .session import BridgeSession

_LOGGER = logging.getLogger(__name__)

HEARTBEAT_SECONDS = 30
FORECAST_REFRESH_SECONDS = 900
FRAME_PACING_SECONDS = 1.1


async def _probe_ffmpeg(ffmpeg_path, probe_runner):
    if probe_runner is not None:
        result = probe_runner(ffmpeg_path)
        if inspect.isawaitable(result):
            result = await result
        if isinstance(result, ffmpeg.FfmpegProbe):
            return result
        return ffmpeg.FfmpegProbe(bool(result), None, None if result else "probe_failed")
    return await ffmpeg.async_probe_ffmpeg(ffmpeg_path)


def _parse_welcome(welcome):
    """Validate the v2 welcome handshake fields required by this bridge."""
    if not isinstance(welcome, dict):
        raise RuntimeError("RockServer bridge welcome is invalid")
    if welcome.get("protocol_version") != 2:
        raise RuntimeError("RockServer bridge requires protocol version 2")
    capabilities = welcome.get("capabilities")
    if not isinstance(capabilities, list) or "recordings" not in capabilities:
        raise RuntimeError("RockServer bridge welcome lacks recordings capability")
    enabled = welcome.get("recording_enabled")
    if not isinstance(enabled, bool):
        raise RuntimeError("RockServer bridge welcome lacks recording setting")
    allowed_sensors = welcome.get("allowed_sensors")
    if not isinstance(allowed_sensors, list) or not all(isinstance(item, str) for item in allowed_sensors):
        raise RuntimeError("RockServer bridge welcome sensor list is invalid")
    weather_entity = welcome.get("weather_entity")
    if not isinstance(weather_entity, str):
        raise RuntimeError("RockServer bridge welcome weather entity is invalid")
    return allowed_sensors, weather_entity, enabled


async def _send_loop(session, hass, pending, changed, local_sensors, local_weather, selected, capabilities):
    """Send v2 hello/snapshot, then coalesced state/weather/heartbeat frames."""
    welcome = await session.exchange(
        {
            "type": "integration.hello",
            "protocol_version": 2,
            "recording_capabilities": list(capabilities),
        },
        "integration.welcome",
    )
    allowed_sensors, welcome_weather, recording_enabled = _parse_welcome(welcome)
    if session.manager is not None:
        session.manager.recording_enabled = recording_enabled
    sensors = (
        set(allowed_sensors)
        if local_sensors is None
        else local_sensors.intersection(allowed_sensors)
    )
    weather_entity = (
        welcome_weather
        if local_weather is None
        else (local_weather if welcome_weather == local_weather else None)
    )
    if selected is not None:
        selected.clear()
        selected.update(sensors)
        if weather_entity:
            selected.add(weather_entity)
    revision = 1
    pending.clear()
    changed.clear()
    await session.exchange(
        {
            "type": "integration.snapshot",
            "revision": revision,
            "sensors": [
                sensor_reading(entity_id, hass.states.get(entity_id))
                for entity_id in sorted(sensors)
            ],
        },
        "integration.ack",
        revision=revision,
    )
    last_forecast = None
    forecast = []
    forecast_observed_at = None
    last_sent = time.monotonic()
    last_heartbeat = last_sent
    while True:
        weather_changed = weather_entity in pending
        due = last_forecast is None or time.monotonic() - last_forecast >= FORECAST_REFRESH_SECONDS
        if weather_entity and (weather_changed or due):
            if due:
                try:
                    result = await hass.services.async_call(
                        "weather",
                        "get_forecasts",
                        {"type": "daily"},
                        target={"entity_id": weather_entity},
                        blocking=True,
                        return_response=True,
                    )
                    entry = result.get(weather_entity) if isinstance(result, dict) else None
                    fresh = entry.get("forecast") if isinstance(entry, dict) else None
                    if isinstance(fresh, list):
                        forecast = fresh
                        forecast_observed_at = datetime.now(timezone.utc).isoformat()
                except asyncio.CancelledError:
                    raise
                except Exception as error:
                    _LOGGER.warning(
                        "RockServer bridge forecast refresh failed (%s)", type(error).__name__
                    )
                last_forecast = time.monotonic()
            revision += 1
            await asyncio.sleep(max(0, last_sent + FRAME_PACING_SECONDS - time.monotonic()))
            await session.exchange(
                {
                    "type": "integration.weather",
                    "revision": revision,
                    "weather": weather_reading(
                        weather_entity,
                        hass.states.get(weather_entity),
                        forecast,
                        forecast_observed_at,
                    ),
                },
                "integration.ack",
                revision=revision,
            )
            last_sent = time.monotonic()
        changes = {entity: state for entity, state in pending.items() if entity in sensors}
        pending.clear()
        changed.clear()
        if changes:
            revision += 1
            await asyncio.sleep(max(0, last_sent + FRAME_PACING_SECONDS - time.monotonic()))
            await session.exchange(
                {
                    "type": "integration.state",
                    "revision": revision,
                    "sensors": [
                        sensor_reading(entity, state) for entity, state in sorted(changes.items())
                    ],
                },
                "integration.ack",
                revision=revision,
            )
            last_sent = time.monotonic()
        now = time.monotonic()
        if now - last_heartbeat >= HEARTBEAT_SECONDS:
            await session.exchange({"type": "integration.heartbeat"}, "integration.heartbeat")
            last_heartbeat = time.monotonic()
            continue
        try:
            await asyncio.wait_for(
                changed.wait(), timeout=max(0.0, last_heartbeat + HEARTBEAT_SECONDS - now)
            )
        except asyncio.TimeoutError:
            await session.exchange({"type": "integration.heartbeat"}, "integration.heartbeat")
            last_heartbeat = time.monotonic()


async def _connected(
    hass,
    websocket,
    pending,
    changed,
    local_sensors,
    local_weather,
    selected=None,
    *,
    media_root=media.DEFAULT_MEDIA_ROOT,
    ffmpeg_path=ffmpeg.DEFAULT_FFMPEG_PATH,
    probe_runner=None,
):
    """Run one full bridge connection with concurrent reader and sender tasks."""
    try:
        await asyncio.to_thread(media.cleanup_part_files, media_root)
    except Exception as error:
        _LOGGER.warning("RockServer bridge media cleanup failed (%s)", type(error).__name__)
    try:
        probe = await _probe_ffmpeg(ffmpeg_path, probe_runner)
    except Exception as error:
        _LOGGER.warning("RockServer bridge ffmpeg probe failed (%s)", type(error).__name__)
        probe = ffmpeg.FfmpegProbe(False, None, "probe_error")
    if probe.available:
        _LOGGER.info("RockServer bridge ffmpeg transcoding available")
    else:
        reason = protocol.bound_code(probe.reason or "unavailable", "unavailable")
        _LOGGER.warning("RockServer bridge ffmpeg transcoding unavailable (%s)", reason)
    session = BridgeSession(websocket)
    manager = RecordingManager(
        media_root=media_root,
        ffmpeg_path=ffmpeg_path,
        transcode_available=probe.available,
        send=session.send_json,
    )
    session.attach_manager(manager)
    capabilities = probe.recording_capabilities()
    reader = asyncio.create_task(session.read_loop())
    sender = asyncio.create_task(
        _send_loop(
            session,
            hass,
            pending,
            changed,
            local_sensors,
            local_weather,
            selected,
            capabilities,
        )
    )
    error = None
    try:
        done, _remaining = await asyncio.wait(
            {reader, sender}, return_when=asyncio.FIRST_COMPLETED
        )
        for task in done:
            if task.cancelled():
                continue
            failure = task.exception()
            if failure is not None and error is None:
                error = failure
        if error is None:
            error = ConnectionError("RockServer bridge connection closed")
    finally:
        for task in (reader, sender):
            if not task.done():
                task.cancel()
        await asyncio.gather(reader, sender, return_exceptions=True)
        try:
            await manager.close()
        except Exception as cleanup_error:
            _LOGGER.warning(
                "RockServer bridge recording cleanup failed (%s)", type(cleanup_error).__name__
            )
        try:
            await asyncio.to_thread(media.cleanup_part_files, media_root)
        except Exception as cleanup_error:
            _LOGGER.warning(
                "RockServer bridge media cleanup failed (%s)", type(cleanup_error).__name__
            )
    if error is not None:
        raise error
