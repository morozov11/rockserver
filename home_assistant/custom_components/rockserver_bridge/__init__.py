"""Push selected local HA observations and record tracks for RockServer."""

import asyncio
import logging
import os
from pathlib import Path
import random
from urllib.parse import urlsplit

from aiohttp import WSServerHandshakeError
import voluptuous as vol
from homeassistant.core import HomeAssistant, Event, callback
from homeassistant.helpers import config_validation as cv
from homeassistant.helpers.aiohttp_client import async_get_clientsession
from homeassistant.const import EVENT_HOMEASSISTANT_STOP

from . import ffmpeg, media
from .connection import (
    FORECAST_REFRESH_SECONDS,
    FRAME_PACING_SECONDS,
    HEARTBEAT_SECONDS,
    _connected,
)
from .session import AiohttpBridgeSocket

DOMAIN = "rockserver_bridge"
_LOGGER = logging.getLogger(__name__)
DEFAULT_MEDIA_ROOT = media.DEFAULT_MEDIA_ROOT
DEFAULT_FFMPEG_PATH = ffmpeg.DEFAULT_FFMPEG_PATH
FORBIDDEN_MEDIA_ROOTS = frozenset({
    "/", "/media", "/config", "/home", "/root", "/etc", "/usr", "/var", "/tmp",
    "/mnt", "/opt", "/srv", "/run", "/boot", "/dev", "/proc", "/sys",
})
MEDIA_ROOT_ERROR_MESSAGE = (
    "RockServer bridge media root must be a dedicated absolute subfolder such as "
    "/media/rockserver, not a broad shared root"
)

CONFIG_SCHEMA = vol.Schema({
    vol.Optional(DOMAIN): vol.Schema({
        vol.Required("server_url"): cv.string,
        vol.Required("credential"): cv.string,
        vol.Required("sensors"): vol.All(cv.ensure_list, [cv.string], vol.Length(max=128)),
        vol.Required("weather_entity"): cv.string,
        vol.Optional("media_root", default=DEFAULT_MEDIA_ROOT): cv.string,
        vol.Optional("ffmpeg_path", default=DEFAULT_FFMPEG_PATH): cv.string,
    })
}, extra=vol.ALLOW_EXTRA)


def _normalize_root_path(value):
    normalized = os.path.normpath(str(value))
    if normalized.startswith("//"):
        normalized = "/" + normalized.lstrip("/")
    return normalized


def _valid_media_root(value):
    """Accept an absolute dedicated media folder, never a broad shared root."""
    if not isinstance(value, str) or not value or len(value) > 4096:
        return False
    if any(ord(char) < 32 or ord(char) == 127 for char in value):
        return False
    try:
        if not (value.startswith("/") or Path(value).is_absolute()):
            return False
        candidates = {_normalize_root_path(value)}
        candidates.add(_normalize_root_path(Path(value).resolve(strict=False)))
    except (OSError, ValueError):
        return False
    for candidate in candidates:
        if candidate in FORBIDDEN_MEDIA_ROOTS:
            return False
        parsed = Path(candidate)
        if parsed == parsed.parent:
            return False
    return True


def _valid_ffmpeg_path(value):
    return (
        isinstance(value, str)
        and 1 <= len(value) <= 4096
        and not any(ord(char) < 32 or ord(char) == 127 for char in value)
    )


async def async_setup(hass: HomeAssistant, config: dict) -> bool:
    """Start one bounded outbound bridge task after validating local configuration."""
    options = config.get(DOMAIN)
    if options is None:
        return True
    url = urlsplit(options["server_url"])
    if url.scheme != "wss" or not url.hostname or url.username or url.password or url.query or url.fragment:
        _LOGGER.error("RockServer bridge requires a plain WSS endpoint URL")
        return False
    sensors = set(options["sensors"])
    weather_entity = options["weather_entity"]
    if (len(sensors) != len(options["sensors"]) or not all(s.startswith("sensor.") for s in sensors)
            or not weather_entity.startswith("weather.")):
        _LOGGER.error("RockServer bridge entity selection is invalid")
        return False
    media_root = options.get("media_root", DEFAULT_MEDIA_ROOT)
    ffmpeg_path = options.get("ffmpeg_path", DEFAULT_FFMPEG_PATH)
    if not _valid_media_root(media_root):
        _LOGGER.error(MEDIA_ROOT_ERROR_MESSAGE)
        return False
    if not _valid_ffmpeg_path(ffmpeg_path):
        _LOGGER.error("RockServer bridge ffmpeg path is invalid")
        return False
    task = hass.async_create_background_task(
        _run(hass, options["server_url"], options["credential"], sensors, weather_entity,
             media_root, ffmpeg_path),
        "RockServer Home Assistant bridge",
    )
    hass.bus.async_listen_once(EVENT_HOMEASSISTANT_STOP, lambda _: task.cancel())
    return True


async def async_setup_entry(hass, entry) -> bool:
    """Start an outbound bridge configured entirely through the HA integration UI."""
    options = {**entry.data, **entry.options}
    media_root = options.get("media_root") or DEFAULT_MEDIA_ROOT
    ffmpeg_path = options.get("ffmpeg_path") or DEFAULT_FFMPEG_PATH
    if not _valid_media_root(media_root):
        _LOGGER.error(MEDIA_ROOT_ERROR_MESSAGE)
        return False
    if not _valid_ffmpeg_path(ffmpeg_path):
        _LOGGER.error("RockServer bridge ffmpeg path is invalid")
        return False
    task = hass.async_create_background_task(
        _run(hass, options["server_url"], options["credential"], None, None,
             media_root, ffmpeg_path),
        "RockServer Home Assistant bridge",
    )
    hass.data.setdefault(DOMAIN, {})[entry.entry_id] = task
    entry.async_on_unload(entry.add_update_listener(_reload_entry))
    return True


async def _reload_entry(hass, entry):
    """Apply a visually entered replacement key without restarting HA."""
    await hass.config_entries.async_reload(entry.entry_id)


async def async_unload_entry(hass, entry) -> bool:
    """Stop this entry's outbound connection and its event subscription."""
    task = hass.data.get(DOMAIN, {}).pop(entry.entry_id, None)
    if task is not None:
        task.cancel()
    return True


async def _run(
    hass,
    server_url,
    credential,
    local_sensors,
    local_weather,
    media_root=DEFAULT_MEDIA_ROOT,
    ffmpeg_path=DEFAULT_FFMPEG_PATH,
    probe_runner=None,
):
    """Reconnect with bounded jitter and resync from HA state on every connection."""
    pending = {}
    changed = asyncio.Event()
    selected = set()

    @callback
    def state_changed(event: Event):
        entity_id = event.data.get("entity_id")
        if isinstance(entity_id, str) and entity_id in selected:
            pending[entity_id] = event.data.get("new_state")
            changed.set()

    unsubscribe = hass.bus.async_listen("state_changed", state_changed)
    session = async_get_clientsession(hass)
    delay = 1.0
    try:
        try:
            await asyncio.to_thread(media.cleanup_part_files, media_root)
        except Exception as error:
            _LOGGER.warning("RockServer bridge media cleanup failed (%s)", type(error).__name__)
        while True:
            try:
                # Application heartbeat frames keep the session alive; protocol PING frames are avoided.
                async with session.ws_connect(server_url, headers={"Authorization": f"Bearer {credential}"},
                                              max_msg_size=65536, timeout=15) as ws:
                    await _connected(
                        hass,
                        AiohttpBridgeSocket(ws),
                        pending,
                        changed,
                        local_sensors,
                        local_weather,
                        selected,
                        media_root=media_root,
                        ffmpeg_path=ffmpeg_path,
                        probe_runner=probe_runner,
                    )
                delay = 1.0
            except asyncio.CancelledError:
                raise
            except WSServerHandshakeError as error:
                _LOGGER.warning("RockServer bridge connection refused (HTTP %s)", error.status)
                delay = 300.0 if error.status == 401 else min(delay * 2, 60.0)
            except Exception as error:
                _LOGGER.warning("RockServer bridge disconnected; retrying (%s)", type(error).__name__)
                delay = min(delay * 2, 60.0)
            await asyncio.sleep(delay + random.uniform(0, min(delay / 4, 5)))
    finally:
        unsubscribe()
