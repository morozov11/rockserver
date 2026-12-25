# Home Assistant custom integration: account setup

This bridge runs inside the owner's Home Assistant process. It reads only explicitly selected
`sensor.*` entities and one `weather.*` entity, then opens an outbound TLS WebSocket connection to
RockServer. The home router needs no inbound port, public HA address or HA long-lived API token.
The custom integration has HA process privileges, so install it only from reviewed source.

## Connect from the RockServer account

1. Sign in to RockServer and open **Devices → Home Assistant**. In Home Assistant's
   **Developer Tools → States**, copy the `sensor.*` IDs you want to publish and one
   `weather.*` ID. Enter them in the RockServer card and select **Get key**. The browser request
   uses the current account session and CSRF proof, so no account UUID or server shell is needed.
2. Copy the newly displayed `ha1.` key. It is shown only in that browser view; RockServer stores
   its hash. Keep the tab open until the next step is complete. Reissuing the key immediately
   invalidates the previous key and clears old observations.
3. Install the `home_assistant/custom_components/rockserver_bridge` directory once under the HA
   configuration directory's `custom_components/` folder, then restart HA. In the HA browser UI,
   open **Settings → Devices & services → Add integration → RockServer Bridge**. Paste the key
   into the password field and leave the WSS address at the displayed RockServer value. The form
   also offers the dedicated media library folder (`media_root`, default `/media/rockserver`)
   where saved tracks are written and the ffmpeg executable path or command name (`ffmpeg_path`,
   default `ffmpeg`). `media_root` must be an absolute dedicated directory, never a broad shared
   root such as `/`, `/media`, `/config`, `/home`, `/root`, `/etc`, `/usr`, `/var` or `/tmp`
   (nested folders like `/media/rockserver` and test temp directories are accepted). No HA YAML
   or long-lived HA API token is needed for this UI setup.
4. Return to the RockServer card and refresh. It will show connection status, approved sensor
   readings, current weather and a short forecast. To change sensors or the weather entity, edit
   the IDs and select **Save list**. The existing key remains valid; the bridge reconnects and
   sends a fresh snapshot. Old observations are cleared during the change. **Replace key** is a
   separate action and requires pasting the new key into HA's **Configure** options.
   **Disconnect** in RockServer revokes the key and hides its observations; remove the HA
   integration as well if you no longer want the local task to retry.

RockServer cannot install a custom component into a Home Assistant instance reachable only on
the home network. That one local installation remains the owner's step; all subsequent account
authorization, selection, key replacement and revocation are in the RockServer cabinet. The HA
browser is used only to enter the key locally. No inbound port or public HA address is required.

## Operator fallback

1. Find the RockServer owner's `users.id` through the protected account administration path.
2. From a trusted operator shell with `DATABASE_URL` set, run:

   ```text
   cargo run --bin ha_bridge_admin -- provision USER_UUID weather.home sensor.room_temperature sensor.room_humidity
   ```

   Replace every entity ID with the selected actual HA IDs. The command accepts up to 128
   sensors, requires exactly one weather entity and replaces the entire approved allowlist. It
   prints a new `ha1.` credential once. Capture it privately; never put it in
   Git, a URL, or a log. Provisioning an existing owner clears its former observations and
   invalidates its old connection. On the production host, run the deployed binary with the
   protected Compose environment:

   ```text
   cd /opt/rockserver
   sudo env ROCKSERVER_IMAGE=rockserver:sha-RELEASE_SHA ROCKSERVER_CADDY_IMAGE=rockserver-caddy:sha-RELEASE_SHA docker compose --project-name rockserver --env-file release.env -f compose.yaml -f compose.production.yaml run --rm --no-deps --entrypoint /usr/local/bin/ha_bridge_admin rockserver provision USER_UUID weather.home sensor.room_temperature sensor.room_humidity
   ```

   Capture the printed credential privately; this output is sensitive.
3. To rotate the credential without changing the allowlist:

   ```text
   cargo run --bin ha_bridge_admin -- rotate USER_UUID
   ```

   Update the key through HA's integration options. The prior socket loses its epoch.
4. To revoke access:

   ```text
   cargo run --bin ha_bridge_admin -- revoke USER_UUID
   ```

   Revocation rejects new connections and writes. Owner weather reads no longer return the row.

`ha_bridge_admin` runs in a separate process and cannot signal the server's in-process bridge
registry. Browser provision, selection updates and revocation close an active v2 bridge
immediately; CLI rotate/revoke sockets close on the next heartbeat/ingest (`stale_session`, up
to about 30 seconds). The relay tap re-checks the active epoch and current `RecordingStore`
setting before every recording start via `start_recording_verified`, so no track starts during
that detection window.

`ha_bridge_admin` is an operator command, not a public provisioning API. It runs SQL migrations
through the same migrations directory as the service. Keep a restorable PostgreSQL backup before
applying production migrations.

## Legacy YAML configuration

Existing YAML installations remain supported. In the HA config's `secrets.yaml`, add:

```yaml
rockserver_bridge_credential: "ha1.REPLACE_WITH_PROVISIONED_CREDENTIAL"
```

In `configuration.yaml`, add:

```yaml
rockserver_bridge:
  server_url: "wss://rockplatform.win/api/v1/integrations/home-assistant/connect"
  credential: !secret rockserver_bridge_credential
  sensors:
    - sensor.room_temperature
    - sensor.room_humidity
  weather_entity: weather.home
  media_root: "/media/rockserver"   # optional; default; dedicated directory only
  ffmpeg_path: "ffmpeg"             # optional; default; executable path or PATH name
```

The local list and server-approved list are intersected. The selected weather entity must match
the server setting exactly; a legacy YAML weather change therefore also needs a YAML edit and HA
restart. For the HA UI flow, the component receives the approved list
from the RockServer welcome frame. Its normal outbound HTTPS certificate validation remains
enabled. Weather forecast refresh uses
`weather.get_forecasts` with daily periods at most once every 15 minutes. Current weather is read
from the selected entity state and includes the optional validated precipitation unit. Unsupported
sensor units, unknown/unavailable states and deleted entities are sent without invented numeric
values. Percentage sensors (`unit_of_measurement: "%"`) with no `device_class` are accepted for
Glances CPU/GPU/memory/disk usage entities; other unsupported unit/device-class combinations remain
rejected as `unknown`. A connection loss causes a complete fresh snapshot after reconnect, with
bounded exponential backoff and jitter.

An authenticated first-party browser session can read
`GET /api/v1/browser/home-assistant/weather`. `status` describes current conditions and
`forecast_status` describes the forecast separately. Both can be `fresh`, `stale`, or
`unavailable`; `online` becomes false after 60 seconds without accepted traffic. Clients must
inspect these fields before displaying a value as current. The response uses a stable
integration-scoped public entity ID rather than the HA native entity ID.

An authenticated first-party browser session can also read
`GET /api/v1/browser/dashboard`, the owner-only bounded Weather/PC/Home snapshot. It reuses the
same HA/Yandex owner reads, keeps every card's `source`/`source_label`, and returns explicit
`fresh`/`stale`/`unavailable` states without native provider IDs. Home Assistant cards derive
freshness from the bridge status/observation age; Yandex Smart Home devices are fetched live by
the server on every dashboard read, so finite numeric Yandex properties are always `fresh`/`ok`
even when the provider's `updated_at` value-change timestamp is old (it is preserved only as
section `updated_at` metadata, keeping ETags stable for unchanged values). PC cards use the server-side
`ROCKSERVER_DASHBOARD_PC_SENSORS` mapping (default six Glances metrics); approving those entity
IDs in the owner's HA bridge selection is a separate live operation.

The account's **Devices → Home Assistant** card reads `GET /api/v1/browser/home-assistant`.
It shows only the server-approved sensors and weather, labels stale or unavailable values, and
offers a refresh button and account-owned key/allowlist controls. The card shows **Not connected**
until the account issues a key and the HA component starts sending observations.

The same signed-in browser owner can read finalized recording metadata with
`GET /api/v1/browser/recordings` (strict `limit`/`offset` and optional `station_id` pagination
with strict percent-decoding and UTF-8 validation, nullable current catalog station names,
`Cache-Control: no-store`, `X-Request-Id`) and toggle the opt-in with
`PUT /api/v1/browser/home-assistant/recording` (`{"enabled":bool}`, trusted origin and proxy plus
browser cookie and CSRF). The HA overview response includes a `recording` block (`enabled`,
`bridge_online`, `capabilities`, `ready`, `reason`), computed from one post-read registry snapshot
so online/capabilities/ready/reason stay consistent even when the bridge changes during the
bounded settings read; missing or failing recording storage reports `enabled=false` and
`reason=store_unavailable` without failing the overview. `PUT` accepts only media type
`application/json` (parameters such as `; charset=utf-8` allowed; missing or other media types
answer `400 malformed_request`), strictly validates exactly `{"enabled":bool}` with duplicate and
unknown fields rejected (`400 malformed_request`; body over 16 KiB answers `413 request_too_large`),
then persists the owner setting and pushes `recording.settings` to the owner's online v2 bridge;
without an online bridge the stored value is returned by the next v2 welcome. A missing
integration, revoked credential or inactive account answers `404 integration_not_found` without
changing the setting. Missing/malformed CSRF header answers `403 csrf_failed`; a mismatched value
keeps the existing combined session/CSRF lookup `401 authentication_required`.

The web cabinet shows this status and the «Сохранять треки» switch in the Home Assistant card
(enabled/disabled, saving/error states, online/capability hints and the honest scope note that
files are saved to the HA media folder and played in HA Media Browser). A sixth cabinet tab
«Записи» lists the owner's finalized recordings from `GET /api/v1/browser/recordings` with paging,
loading/empty/error/retry states, `Artist — Title` fallbacks, station name, date, duration, size
and `MP3`/`AAC`/transcode badges. Playback and file management remain in Home Assistant; there is
no preview, download, or station-filter control in the MVP cabinet. The server-first rollout and
rollback commands are in the
[track-recording roadmap rollout checklist](roadmap/ha-track-recording.md#чек-лист-выката-и-отката).

## Bridge protocol v2: track-recording transport

The server accepts legacy `protocol_version: 1` connections unchanged: v1 hello/welcome,
sensor snapshot/state, weather and heartbeat frames work as before, no recording capability or
`recording_enabled` field is sent, and v1 sockets are not registered in the recording bridge
registry. New bridge builds use `protocol_version: 2`. Rollout order is server first, then the
HA component: an old server with a new v2 bridge is incompatible (the new bridge requires a v2
welcome), while an old v1 component keeps working with the new server.

### Handshake, heartbeat and settings

- `integration.hello` v2 must include `recording_capabilities`: a JSON array (never `null` or
  absent) of at most two unique known tokens (`"passthrough"`, `"ogg_transcode"`; an empty array
  is valid). Duplicates, unknown tokens, overlong values, `null`, a missing list, extra fields,
  v1 carrying `recording_capabilities` (including `null` or `[]`), or unsupported versions are
  rejected. Parsing is presence-aware: JSON shape/unknown-field errors close 1007
  `invalid_message`; version/capability semantic errors close 1008 `invalid_sequence_or_payload`.
- `integration.welcome` v2 keeps every v1 field and adds `"capabilities": ["recordings"]` and
  `"recording_enabled": bool`. The flag is read from the owner's `RecordingStore` with a bounded
  timeout (default 2 seconds); a missing, failing, timed-out or unconfigured store yields
  `false` while sensor/weather traffic continues to work.
- The v2 heartbeat remains `{"type":"integration.heartbeat","revision":N}` in replies and may
  optionally include `recording_capabilities` (same strict array rules as hello). Omitting the
  field keeps the connection's current capabilities; supplying it updates the live registry so
  later `recording.start` checks use the new values. Explicit `null`, duplicate/unknown/overlong
  entries close 1008 `invalid_sequence_or_payload`. V1 heartbeat has no such field: any presence
  (`null`, `[]`, or an array) closes 1008 `invalid_sequence_or_payload`; unknown extra fields
  close 1007 `invalid_message`.
- `recording.settings` (`{"type":"recording.settings","enabled":bool}`) is available through
  the server-side `RecordingBridgeHub::push_settings(user_id, enabled)` API, which queues the
  frame to the owner's active v2 bridge (returning `false` without an active bridge or a full
  queue). `PUT /api/v1/browser/home-assistant/recording` persists the owner's setting through
  `RecordingStore::set_record_tracks_enabled` and then calls `push_settings`; a `false` result is
  not an error, and the stored value is returned by the next v2 welcome. Without an online bridge
  the saved setting applies on the next connection. During a v2 `integration.welcome`, the
  server registers the connection after sending the welcome and then re-reads the setting under
  the same bounded timeout; if a concurrent `PUT` changed it after the first read, a successful
  differing second read pushes `recording.settings` only for that exact connection identity, so
  the bridge converges without reconnecting. A missing/failing/timed-out second read keeps the
  welcome value and pushes nothing (never coerces unknown storage to `false`); a connection
  replaced in the meantime never writes into the newer bridge. The settings frame is guaranteed
  for the still-active identity (unless its bounded outbound queue is full), but its delivery
  order relative to concurrent `recording.start`/binary/discard frames queued by the relay tap
  is not strictly fixed.
- The registry keeps one active v2 bridge per owner. A newer v2 connection replaces the previous
  one, closes it with 1008 `stale_session`, and fails its pending recordings with `disconnected`.
  Browser `provision`, `update_selection` and `revoke` close the active bridge immediately.
  The out-of-process `ha_bridge_admin rotate/revoke` CLI cannot signal the server hub, so an
  active socket closes on its next heartbeat/ingest (`stale_session`, up to about the 30-second
  heartbeat interval) or when a stale epoch is observed. The Step 5 relay tap calls
  `RecordingBridgeHub::start_recording_verified` before every recording start: it re-checks the
  exact active epoch
  through `BridgeStore::heartbeat` and `RecordingStore::record_tracks_enabled` under a bounded
  timeout. A confirmed stale epoch (`Ok(false)`) removes only that stale generation and returns
  `bridge_offline`; a transient timeout or store error returns `bridge_offline` fail-closed
  without removing the live registration or failing pending recordings; a disabled setting
  returns `recording_disabled` (without disconnecting). The pending slot/`recording.start` are
  queued only when the exact validated generation is still active under the same registry lock,
  so a replacement connection cannot receive it. This prevents a track from starting during
  the CLI detection window or after the setting was disabled. Close/replacement signals are
  prioritized over queued outbound frames, so buffered recording frames are not sent after a
  revoke, replacement or removal.

### Server to bridge frames

- Text `recording.start`: `recording_id` (UUID), `relative_path` (validated safe relative path
  ending in `.mp3`/`.aac`), `storage_mode` (`passthrough`|`ogg_transcode`), `source_codec`
  (`mp3`|`aac`|`vorbis`|`opus`), `output_format` (`mp3`|`aac`), `mime`
  (`audio/mpeg`|`audio/aac`), `bitrate_bps` (positive source bitrate for passthrough, exactly
  `192000` for `ogg_transcode`), and `started_at` (RFC 3339). Passthrough requires MP3→MP3 or
  AAC→AAC; `ogg_transcode` requires Vorbis/Opus→MP3. The raw ICY title is never sent.
- Binary chunks: `[version u8 = 1][recording_id 16 bytes][seq u32 big-endian][payload]`, where
  `payload` is non-empty and at most 16 KiB. `seq` starts at 0 for each recording and increments
  for every accepted chunk. Chunks are only sent before `recording.finish`; server outbound
  frames are not charged against the incoming text-frame rate limit, but share the bounded
  connection queue.
- Text `recording.finish`: `recording_id`, `source_duration_ms` (20 seconds through 24 hours),
  `expected_byte_size` (number or null), and `expected_sha256` (64-hex string or null).
  Passthrough requires a positive bounded `expected_byte_size` (1 byte through 1 GiB) and a
  valid `expected_sha256`; `ogg_transcode` requires both fields to be null.
- Text `recording.commit`: `recording_id`.
- Text `recording.discard`: `recording_id` and `reason` matching `[a-z0-9_-]{1,64}`. Discard is
  sent only for a recording that already had `recording.start`; never-started or zero-frame
  skips do not produce a discard frame. Remote `recording.error` failures do not emit a discard
  (the bridge already owns cleanup), while timeout/bad_ready/protocol errors do.

### Bridge to server frames

- Text `recording.ready`: `recording_id`, `byte_size` (1 byte through 1 GiB), `sha256` (64 hex
  characters), and `duration_ms` (1 ms through 24 hours). For passthrough the server requires
  exact equality with the expected byte size, SHA-256 and source duration from
  `recording.finish`. For `ogg_transcode` the reported final duration must be at least 20
  seconds. A mismatch aborts only that recording with `recording.discard` reason `bad_ready`
  and returns `bad_ready` to the server transport. Replying with `recording.ready` before the
  server sent `recording.finish` is a protocol error: the slot fails with `protocol_error`, one
  discard with reason `protocol_error` is sent, and dropping the failed handle sends no second
  discard.
- Text `recording.committed`: `recording_id`, expected only after `recording.commit`; it frees
  the slot and resolves the commit.
- Text `recording.error`: `recording_id` and a bounded `code` matching `[a-z0-9_-]{1,64}`. It
  fails only the matching pending recording and stores the code on the slot, so the current or
  any later sync operation (`send_chunk`, `finish`, `wait_ready`, `commit`) returns
  `remote_error` with `remote_code()` instead of `disconnected`. No commit is queued after the
  error and no discard frame is sent for a bridge-reported failure.
- `wait_ready` before `finish` returns `invalid_state` immediately without waiting for the
  timeout or discarding the still-streaming slot. Calling `wait_ready` again after a validated
  `recording.ready` returns the cached report immediately without timeout or discard.
  `commit` requires a validated ready report.
- Unknown or obsolete `recording_id` values (including late errors after commit) and duplicate
  lifecycle frames are ignored without closing the socket. Malformed JSON, unknown message
  types, unknown fields or wrong field types close 1007 `invalid_message`; semantically invalid
  capability lists/field bounds/codes or invalid sequence close 1008
  `invalid_sequence_or_payload`; binary frames from the bridge close 1003 `unsupported_data`;
  oversized text frames close 1009 `frame_too_large`; the existing 60-text-frames-per-minute
  per-integration limit closes 1008 `rate_limited` (text frames only).

### Limits, timeouts and capability behavior

- Per-connection outbound queue: 128 server frames (text and binary combined). A full queue
  aborts the affected recording and returns `queue_full` without blocking relay audio.
  Concurrent pending recordings per bridge: 8; a ninth start returns `too_many_recordings`.
- Default waits: `recording.ready` 10 seconds, `recording.committed` 10 seconds, settings read
  2 seconds, and one outbound socket write 10 seconds, configurable through
  `RecordingBridgeTimeouts` and `RecordingBridgeHub` in tests. A wait timeout sends a
  best-effort `recording.discard` (`timeout`) and fails the call with `timeout`. Disconnect,
  replacement or revocation fails all pending calls with `disconnected`.
- Bounded transport reasons: `bridge_offline`, `recording_disabled`, `capability_missing`,
  `too_many_recordings`, `duplicate_recording`, `invalid_request`, `invalid_chunk`, `queue_full`,
  `disconnected`, `timeout`, `protocol_error`, `invalid_state`, `bad_ready`, and `remote_error`.
- Capability checks happen at start: `passthrough` requires the advertised `passthrough`
  capability and `ogg_transcode` requires `ogg_transcode`. Missing capability returns
  `capability_missing` and never sends `recording.start`; skipping the audio and reporting
  `transcoder_unavailable` belongs to the higher-level relay tap/`TrackRecorder`, not this
  transport. A v1 or offline owner bridge reports `bridge_offline`.
- Server-side transport is `RecordingBridgeHub` (re-exported from `rockserver::http`):
  `start_recording(user_id, RecordingStartSpec)` returns a `BridgeRecording` handle supporting
  `send_chunk`, `finish`, `wait_ready`, `commit`, and `discard`, with multiple interleaved
  recordings per connection. `start_recording_verified` adds the live store/epoch check above.
  The hub also exposes `push_settings`, `disconnect_owner`, `is_online`, and
  `active_capabilities` for the browser API and relay tap.
- Server logs contain only bounded codes and identifiers, never raw titles, recording paths,
  audio payloads, digests, credentials or bridge error details.

### Relay tap and recording orchestration (Step 5)

- Authenticated relay sessions create a lightweight per-connection tap only when both the
  bridge store and recording store are configured in `AppState`/`RouterBuilder`. The producer
  path is non-blocking: it atomically checks the active gate, checks activity before allocating
  an owned title, and performs `try_send` into a bounded queue (128 events) of clean
  ICY-stripped audio chunks, `StreamTitle` events, title-expiry events, and the session-end
  marker. It never awaits, parses audio, writes disk, or blocks listener forwarding. Queue
  overflow or a closed worker channel poisons the tap and aborts/discards the current recording
  for that session; listener audio and listening history keep working. A terminal `TrackRecorder`
  stop (HLS/unknown/`OggHeadersMissing`/`InvalidStream`/`TranscoderUnavailable`) deactivates the
  tap immediately (`shared.active=false`) so no more bytes are cloned/queued; it stays inactive
  for the same setting/capability until a real change rebuilds a fresh recorder.
- A per-session worker confirms `record_tracks_enabled` and `hub.is_online`/capabilities before
  creating a `TrackRecorder`. When enabled and online at session start, the tap sees the stream
  from its first byte so Ogg header caching works. A bounded poll (default 2 seconds, test
  override `with_recording_settings_poll_interval`) detects mid-session setting and capability
  changes without per-chunk reads: disabling discards active work with `interrupted` and stops
  new tracks; enabling mid-session starts only from the next complete composition (first
  observed title is baseline) and Ogg/Opus without start-of-session headers is skipped. When no
  bridge is online no store read is repeated, and disabled sessions parse no audio. Session
  close without any delivered audio clears the worker without emitting a false `interrupted`
  discard metric; active tracks still discard normally.
- `RecorderConfig` uses the active bridge's `ogg_transcode` capability. A live v2 heartbeat
  capability change is handled per stream state:
  - while an active **passthrough** MP3/AAC recording exists, the change is remembered as
    pending and does not interrupt it; the current track finishes and commits normally, and a
    known passthrough stream (including an MP3/AAC stream before its first `Start`/baseline,
    identified via `TrackRecorder::detected_format()`) adopts the new bit without a recorder
    restart or baseline reset. While format detection is still unresolved, the change is also
    deferred until the format is known; Ogg/Opus does not occur in a fixed passthrough stream,
    and subsequent sessions/new recorders use the new capability;
  - for an Ogg/Opus stream or a terminally stopped recorder, the recorder is rebuilt from a new
    baseline (active Ogg tracks discarded `interrupted`): enabling capability on a stopped Ogg
    stream skips with `ogg_headers_missing`, while disabling it mid-stream skips further Ogg
    with `transcoder_unavailable`.
- Every `Start` calls `start_recording_verified` (epoch + setting check); failures
  (`bridge_offline`, `recording_disabled`, `capability_missing`, `too_many_recordings`, etc.)
  never queue `recording.start` and mark that id rejected so later chunks/finish/discard for it
  are ignored without breaking the next composition. Pass-through MP3/AAC rows use source
  duration, expected/actual size, sha256, and average bitrate; `ogg_transcode` rows use actual
  ready size/sha256/duration and `bitrate_bps=192000`. Rows are inserted only after
  `recording.ready` validation and `recording.committed`. The insert wait is bounded by the hub
  `settings_read` timeout (default 2 s) so a hung store cannot block the worker forever; a
  timeout records metric `stage=store,reason=timeout` and does not guarantee that a real
  PostgreSQL insert is absent: the already-sent idempotent insert (unique `recording_id`) may
  still complete later, while the HA file is already committed. Other
  transport/timeout/bad-ready/remote-error/store failures discard/clean the bridge slot (except
  protocol-mandated remote errors) and do not write a new row.
- Metrics: `recording_started_total{storage_mode}`, `recording_finalized_total{storage_mode}`,
  `recording_discarded_total{reason}`, `recording_bytes_total{storage_mode}`, and
  `recording_errors_total{stage,reason,remote_code}` with bounded labels only; remote codes are
  validated protocol tokens and are also logged. No station/owner/title/path labels or logs.

### Home Assistant bridge component (Step 6 behavior)

The repository `rockserver_bridge` component sends `integration.hello` with
`protocol_version: 2`, `recording_capabilities: ["passthrough"]` and, only after a successful
ffmpeg probe, `"ogg_transcode"` as well. It requires a v2 welcome (`protocol_version: 2`,
`capabilities` containing `"recordings"`, boolean `recording_enabled`, sensor/weather fields) and
stores the welcome setting plus `recording.settings` as informational state in its recording
manager (the server remains authoritative and new starts are not gated on that flag); the server
still initiates all new recordings. A concurrent WebSocket reader dispatches server text/binary frames
while the sender keeps the existing paced snapshot/state/weather (900 s forecast refresh)/
heartbeat loop and reconnect/backoff/401 behavior; JSON writes are serialized and bounded by a
10 s timeout. Incoming recording handlers do not block the event loop: per-track chunk queues
are bounded (32 × 16 KiB), while path resolution, `.part` open/close, disk writes, SHA-256,
fsync, hard-link commit, cleanup and the ffmpeg probe run in executor threads; ffmpeg itself is
an async subprocess with fixed arguments and no shell.

- **ffmpeg capability probe:** on each connection, before hello, a bounded probe (6 s total
  deadline) checks that the configured executable (default `ffmpeg` on PATH) runs `-version`,
  reports `libmp3lame` in `-encoders` and `vorbis` + `opus` in `-decoders`, and passes a self-test
  that feeds 0.25 s of 44.1 kHz stereo `s16le` PCM silence through fixed arguments to stdout and
  validates the non-empty MP3 output by frame parsing. Each command captures at most 128 KiB of
  stdout; exceeding it kills the process and reports `output_too_large`, and timeouts kill/reap
  the process too. The discovered version is internal only (not sent in hello/heartbeat). Any
  failure removes `ogg_transcode` and logs only the bounded reason (no path, version contents or
  stderr). The result is cached for that connection and refreshed on reconnect; heartbeat frames
  keep the hello capabilities by omitting `recording_capabilities`.
- **Media paths and files:** `media_root` defaults to `/media/rockserver` and must be an absolute
  dedicated directory; broad roots (`/`, `/media`, `/config`, `/home`, `/root`, `/etc`, `/usr`,
  `/var`, `/tmp` and other system roots) are rejected at setup/config-flow with a dedicated
  subfolder guidance message (e.g. `/media/rockserver`). Server-provided
  `relative_path` is validated without filesystem access (no absolute paths, `..`/`.`, empty
  segments, `\`, `:`, control characters, and extension must match `output_format`), then
  resolved under the resolved media root so symlink escapes are rejected. Each active track
  writes to `<final>.part`; `recording.commit` publishes it with an atomic no-clobber hard link
  (existing final → `target_exists`; filesystems without hard links → explicit `commit_failed`)
  and unlinks the temporary name. Released files are never overwritten; `recording.discard`,
  local failure, timeout or WebSocket close deletes only that `.part`. A final published by a
  commit is rolled back if closing/discard arrives before sending `recording.committed`, if the
  send raises/is cancelled, or if the commit task is cancelled. Cancellation during the executor
  `atomic_commit` shields that thread and waits a bounded grace period (1 s); repeated
  cancellations are absorbed during the grace wait, and if the disk thread is still stuck at the
  deadline a tracked background observer (not cancelled with the connection) finishes later and
  rolls back the created final or cleans `.part`, so `close()` stays bounded and no orphan final
  remains. Because `recording.committed` has no server acknowledgement, a failed/cancelled send
  uses best-effort rollback: the frame may already have reached the server, but removing the
  local final is preferred over leaving an orphan file. A successful return from
  `send(recording.committed)` is the point of no return: the final is kept even if
  closing/discard flags arrive during or after that send. Open-part creation is
  cancellation-safe: cleanup awaits an in-flight executor open, closes any late file handle and
  removes the path. On startup, every connection and close, leftover `*.part` entries inside the
  dedicated resolved root are removed recursively without following symlinked directories;
  completed `.mp3`/`.aac` and foreign files are untouched.
- **Limits and disk safety:** at most 8 active recordings and 4 concurrent `ogg_transcode`
  tracks per bridge; output/expected size is bounded to 1 GiB, `source_duration_ms` to 24 h, and
  free space is checked against a 50 MiB reserve at start and periodically (every 1 MiB written).
  A full queue (`queue_overflow`), size limit (`too_large`), disk reserve (`disk_full`), I/O
  failure (`io_error`), path error (`invalid_path`), unexpected mode/format (`invalid_start`,
  `invalid_finish`, `invalid_chunk`, `invalid_sequence`), missing capability
  (`transcoder_unavailable`), duplicate recording/path, too-many-recordings/transcodes, or a
  commit before ready (`not_ready`) affects only that recording and reports a bounded
  `recording.error` code `[a-z0-9_-]{1,64}` unless the server had already discarded it. Late or
  malformed binary chunks for a recording already finishing/ready/committing are ignored and
  cannot destroy a completed track; unknown/malformed frames and unknown ids are ignored safely.
- **Passthrough:** incoming compressed MP3/AAC frames are queued, written and hashed
  incrementally, flushed/fsynced/closed on `recording.finish`; the bridge verifies the server's
  expected size/SHA-256 (`size_mismatch`/`checksum_mismatch` on mismatch), sends
  `recording.ready` with `duration_ms = source_duration_ms`, and publishes on `recording.commit`.
- **OGG/Opus transcode:** fixed arguments
  `-hide_banner -loglevel error -nostdin -y -i pipe:0 -map_metadata -1 -vn -ac 2 -ar 44100
  -c:a libmp3lame -b:a 192k -write_xing 0 -id3v2_version 0 -write_id3v1 0 -f mp3 pipe:1` stream
  Ogg input through stdin; stdout is written to `.part` with incremental MP3 frame validation
  and SHA-256, stderr is drained and discarded without logging. On finish the bridge closes
  stdin, waits for exit under a 6 s timeout (plus a 2 s bound on output pumps) and reports the
  actual frame-derived MP3 duration in `recording.ready` only when `rc == 0` and the complete
  output is valid MP3; failures/timeouts/discards send a bounded error where appropriate, kill
  and reap ffmpeg, and remove `.part` without committing. Stdin write timeouts and early-exit
  broken pipes fail bounded (`transcode_timeout`/`transcode_failed`) and clean up.
- **Privacy:** component logs contain only bounded error codes, storage mode, probe reason or
  exception class names; raw titles, media paths, hashes, payloads, ffmpeg stderr and
  credentials are never logged.

The repository component was verified with offline `unittest` suites (fake HA/WebSocket and
executable fake ffmpeg scripts) and a manual temporary-directory run with the host
`/usr/bin/ffmpeg` 8.0.1 on `alex-center`; it has not been synced to or installed in the live HA
container. The server-first rollout/rollback procedure and live checks are documented in the
[track-recording rollout checklist](roadmap/ha-track-recording.md#чек-лист-выката-и-отката).

## Rollout and live verification status

The legacy v1 component has been installed on `alex-center` since the earlier Home Assistant
pilot; its sensor/weather/forecast path, allowlist update without key rotation, reconnect behavior
and freshness states were verified live on 2026-12-19 (see [status notes](status.md)). The
repository's v2 recording component (`manifest.json` version 0.2.0) has **not** been synced to,
installed in, or restarted in the live Home Assistant container. Its behavior is verified by the
offline Python `unittest` suites (fake HA/WebSocket/ffmpeg, temporary media roots — 77 tests) and a
manual temporary-directory run with the host `ffmpeg` 8.0.1; the live container's `ffmpeg` 8.1.2
was only probed read-only during the Step 1 spike, not exercised through the component.

Rollout order is mandatory: deploy the new RockServer first (migration `0033` applies at startup,
and the new server still accepts an old v1 component), then sync the complete
`custom_components/rockserver_bridge` directory to HA and restart `homeassistant`. A new v2
component must not be installed against an old server (it requires a v2 welcome). Exact
preflight, sync, cabinet verification, live checks and rollback steps are in the
[track-recording rollout checklist](roadmap/ha-track-recording.md#чек-лист-выката-и-отката).

Still unverified on live HA/production: live end-to-end recording and OGG/Opus transcoding in the
HA container, `.mp3`/`.aac` playback in HA Media Browser (raw `.aac` has not been exercised in a
browser/HA player), HE-AAC streams, Opus TOC code 2/3 handling (explicitly discarded), any
non-8.x or missing-ffmpeg HA installation, and interactive DOM/responsive layout of the six-tab
web cabinet. Recording is opt-in per owner and writes only to that owner's HA media root; no
public URLs, sharing, or server-side audio storage are provided.
