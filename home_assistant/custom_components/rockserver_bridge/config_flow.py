"""Visual setup for the outbound RockServer Home Assistant bridge."""

from urllib.parse import urlsplit

import voluptuous as vol
from homeassistant.config_entries import ConfigFlow, OptionsFlow
from homeassistant.helpers.selector import TextSelector, TextSelectorConfig, TextSelectorType

from . import (
    DEFAULT_FFMPEG_PATH,
    DEFAULT_MEDIA_ROOT,
    DOMAIN,
    _valid_ffmpeg_path,
    _valid_media_root,
)

DEFAULT_URL = "wss://rockplatform.win/api/v1/integrations/home-assistant/connect"


def _valid(data):
    """Accept only a TLS bridge URL and a correctly shaped bearer."""
    try:
        url = urlsplit(data["server_url"])
        hostname = url.hostname
    except ValueError:
        return False
    credential = data["credential"]
    return (url.scheme == "wss" and bool(hostname) and not (url.username or url.password or url.query or url.fragment)
            and url.path == "/api/v1/integrations/home-assistant/connect"
            and credential.startswith("ha1.") and len(credential) == 68
            and all(char in "0123456789abcdef" for char in credential[4:]))


def _schema(default_url=DEFAULT_URL, default_media_root=DEFAULT_MEDIA_ROOT,
            default_ffmpeg_path=DEFAULT_FFMPEG_PATH):
    return vol.Schema({
        vol.Required("server_url", default=default_url): str,
        vol.Required("credential"): TextSelector(TextSelectorConfig(type=TextSelectorType.PASSWORD)),
        vol.Optional("media_root", default=default_media_root): str,
        vol.Optional("ffmpeg_path", default=default_ffmpeg_path): str,
    })


def _options_valid(user_input, media_root, ffmpeg_path):
    """Validate optional media root and ffmpeg path values from the form."""
    if not _valid_media_root(user_input.get("media_root", media_root)):
        return "invalid_media_root"
    if not _valid_ffmpeg_path(user_input.get("ffmpeg_path", ffmpeg_path)):
        return "invalid_ffmpeg_path"
    return None


class RockServerConfigFlow(ConfigFlow, domain=DOMAIN):
    """Create one account-owned bridge connection from a pasted cabinet key."""

    VERSION = 1

    async def async_step_user(self, user_input=None):
        """Show the visual form and accept a newly issued RockServer key."""
        errors = {}
        if user_input is not None:
            option_error = _options_valid(user_input, DEFAULT_MEDIA_ROOT, DEFAULT_FFMPEG_PATH)
            if not _valid(user_input):
                errors["base"] = "invalid_credentials"
            elif option_error is not None:
                errors["base"] = option_error
            else:
                await self.async_set_unique_id("rockserver_bridge")
                self._abort_if_unique_id_configured()
                data = {
                    "server_url": user_input["server_url"],
                    "credential": user_input["credential"],
                    "media_root": user_input.get("media_root", DEFAULT_MEDIA_ROOT),
                    "ffmpeg_path": user_input.get("ffmpeg_path", DEFAULT_FFMPEG_PATH),
                }
                return self.async_create_entry(title="RockServer", data=data)
        return self.async_show_form(step_id="user", data_schema=_schema(), errors=errors)

    @staticmethod
    def async_get_options_flow(config_entry):
        """Allow the HA owner to paste a rotated key in the HA UI."""
        return RockServerOptionsFlow()


class RockServerOptionsFlow(OptionsFlow):
    """Update the stored credential, media root and reload the outbound bridge."""

    async def async_step_init(self, user_input=None):
        """Show the replacement-key form without redisplaying the saved secret."""
        errors = {}
        media_root = self.config_entry.options.get(
            "media_root", self.config_entry.data.get("media_root", DEFAULT_MEDIA_ROOT)
        )
        ffmpeg_path = self.config_entry.options.get(
            "ffmpeg_path", self.config_entry.data.get("ffmpeg_path", DEFAULT_FFMPEG_PATH)
        )
        if user_input is not None:
            option_error = _options_valid(user_input, media_root, ffmpeg_path)
            if not _valid(user_input):
                errors["base"] = "invalid_credentials"
            elif option_error is not None:
                errors["base"] = option_error
            else:
                data = {
                    "server_url": user_input["server_url"],
                    "credential": user_input["credential"],
                    "media_root": user_input.get("media_root", media_root),
                    "ffmpeg_path": user_input.get("ffmpeg_path", ffmpeg_path),
                }
                return self.async_create_entry(title="", data=data)
        url = self.config_entry.options.get("server_url", self.config_entry.data["server_url"])
        return self.async_show_form(
            step_id="init",
            data_schema=_schema(url, media_root, ffmpeg_path),
            errors=errors,
        )
