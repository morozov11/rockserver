# DASH-01/02/08 + dashboard capability release checklist

> 2026-12-19 note: this checklist originally covered the `52fc516` rollout. A later server release, commit `53e533b74228544c0c1f42f296919405a86afba0` (Yandex live-freshness fix), was then committed on top of that tree and deployed through the same OPS-001-D flow (`status=succeeded`, `readiness=passed`, image `sha256:6333e66183b7ed34f88074bc69fbb2688d60a41988897c02b2ef8ec4412a7fb2`); production now runs `53e533b`. That release required no migrations, HA, allowlist or credential changes. Post-deploy live result (2026-12-19 13:13-13:16 UTC): `GET /api/v1/browser/dashboard` home `status=fresh` with all eight Yandex cards `fresh`/`ok` including a `2022-12-20` provider `updated_at`; weather fresh; PC fresh/`partial_data` (GPU load/Disk stale, four fresh cards); device endpoint ETag/revision stable with `If-None-Match` -> 304; ESP32 COM6 `e489ac8` Home live screenshot `rock-esp32/docs/dash09-postdeploy-home-fresh.png` shows `Актуально` and all eight `Яндекс Дом` cards, Weather/PC/Radio/player intact, one WSS connection, resync snapshots and heartbeat ACKs, volume 0 %. Details in `docs/status.md` and `docs/tasks.md`.

**Execution result (2026-12-19, `52fc516`):** completed against production commit
`52fc5160e9f94cf4b5f5fee893b43ce3c45be9cc` (`status=succeeded`,
`readiness=passed`, image `sha256:40061ef4...`, catalog `2026.08.2-mobile.1`
16,825). HA `normalization.py` synced and verified
(`7ba385a4...`), owner allowlist updated without key rotation via the
owner selection endpoint (weather + six Glances PC sensors), HA/bridge live
fresh, and ESP32 COM6 live Weather/PC/Home verified with 0 closes/reconnects/
protocol errors on a clean-boot 3.4-minute capture (volume 0 %). Details and
residual items are recorded in `docs/status.md` and `rock-esp32/docs/`
(`dash09-postdeploy-*.png` screenshots). The original planning text below is
kept as the executed runbook.

Prepared 2026-12-19 for the uncommitted follow-up on `feature/esp32-dashboards`
(`rockserver` HEAD `b7a4cd6`, `rock-esp32` changes on the same branch). This is
an operator checklist only: nothing here has been committed, pushed, deployed,
or applied to production Home Assistant / allowlist. Never print credentials,
tokens, device secrets, stream URIs, or protected environment values in logs or
release notes.

## What ships

- Server commits on top of `origin/master` (`e8ef8a8`): `dc5ce77` (DASH-00A HA
  bridge heartbeat/control-frame fix), `b2442f0` (DASH-01 shared dashboard read
  model + `%` Glances normalization), `7ccc20b` (module split),
  `a104f1a` (DASH-02 device-scoped snapshot + WS `dashboard.subscribe`),
  `b7a4cd6` (DASH-08 sensor-grid -> Home and `protocol.welcome`
  `capabilities: ["dashboard"]`). The historical DASH-09 docs/screenshots and
  this follow-up are documentation-only changes on top of `b7a4cd6`.
- **No new migrations** in `6d6cd06..HEAD` or in the DASH commits; production
  already has the same migration sequence. Rollback to the previous image needs
  no schema revert.
- **No new containers/services and no new required environment variables or
  secrets.** `deploy/compose.yaml` and `deploy/ops-001-d.*` are unchanged.
  `ROCKSERVER_DASHBOARD_PC_SENSORS` is an optional override documented in
  `.env.example`; OPS-001-D compose does not forward it, so the deploy uses the
  built-in six-card Glances default. Custom PC card selection would require a
  separate compose/ops change (not a blocker for this release).
- Firmware order: deploy **server first**, then HA normalization/selection, then
  verify the already-flashed ESP32 firmware or flash the new build. The new
  firmware gates `dashboard.subscribe` on the advertised capability and stays
  connected to the old server (`unavailable_server`); old firmware ignores the
  additive welcome field and continues to work with the new server. The firmware
  station-name fix (`station.play_stream.station.name`) is independent: the
  server has shipped `StationPresentation` since RS-9, and the fix is purely in
  `rock-esp32`.

## Local preflight (no production changes)

1. From `C:\repos\rockserver`, commit the working tree on an approved commit
   (including `docs/status.md`, `docs/tasks.md`, this checklist, and any other
   tracked/untracked files). OPS-001-D resolves full `HEAD` and refuses a dirty
   worktree or untracked files in normal deploy mode; it does **not** require
   the branch to be `master`, a remote push, or GHCR. Pushing/merging to `master`
   for CI/release-record policy remains a separate owner decision.
2. Verify the clean state and commit:
   ```powershell
   git status --porcelain --untracked-files=all   # must print nothing
   git rev-parse HEAD                            # full 40-hex commit
   ```
3. Required local ignored inputs (verified present, contents not printed):
   `deploy/private.inventory.psd1`, `deploy/.keys/rockserver_ed25519`, `.env`,
   and the pinned full catalog
   `release/mobile-catalog/rockmobile-extended-2026.08.2-mobile.1.{manifest.json,sqlite}`
   (16,825 stations, checksum checked by the launcher). Docker Engine must be
   running locally for the image build/save; no registry push/pull is used.
4. Safe validation (already passed in this follow-up):
   ```powershell
   powershell -ExecutionPolicy Bypass -File deploy/tests/ops-001-d-tests.ps1
   powershell -ExecutionPolicy Bypass -File deploy/ops-001-d.ps1 -Action deploy -DryRun
   ```
   `-DryRun` is allowed on a dirty tree and prints only action, catalog metadata,
   commit/image placeholder, Yandex key count, and readiness=not-contacted.

## Deploy server (owner executes after approval)

1. Optional but recommended: confirm the operator-managed encrypted off-VPS
   PostgreSQL backup is recent (deploy-time `pg_dump` is intentionally disabled).
2. Run:
   ```powershell
   powershell -ExecutionPolicy Bypass -File deploy/ops-001-d.ps1 -Action deploy
   ```
   Watch `status=running` -> `status=succeeded` and `readiness=passed`; if SSH
   status is transient the launcher retries/reattaches to the detached worker.
   Record the commit, image ID, artifact SHA-256, catalog version/count, and
   readiness from the safe summary/remote release record. The launcher builds
   `rockserver:sha-<HEAD>`/`rockserver-caddy:sha-<HEAD>` locally, verifies the
   image revision label, transfers a checksummed `docker save` artifact, loads
   it on the VPS, runs the pinned catalog seed only when its marker is stale
   (expected skip: catalog unchanged), starts `postgres`, `rockserver`, `caddy`,
   and checks `https://rockplatform.win/health/ready` HTTP 200.

## Post-deploy server smoke checks

- `GET https://rockplatform.win/health/ready` -> HTTP 200 (public, no secrets).
- `GET https://rockplatform.win/api/v1/device-control/dashboard` without
  credentials -> 401 `authentication_required`; malformed query on an
  authenticated call -> 400 `malformed_request`.
- With a paired device session (do not print its bearer/token), verify
  `GET /api/v1/device-control/dashboard` -> 200 `DeviceDashboardSnapshot` with
  `ETag`, `X-Dashboard-Revision`, `Cache-Control: private, no-cache`; repeating
  with `If-None-Match` -> 304; payload uses public card IDs only (no native
  HA/Yandex IDs, tokens, URLs, or secrets).
- On the ESP32 (COM6, volume kept <= 5%, app-only flash of the new build if not
  already flashed): confirm serial shows `WSS connected`, no
  `dashboard disabled: server lacks dashboard capability`, firmware sends
  `dashboard.subscribe`, and receives `dashboard.snapshot`/`dashboard.unchanged`
  on one control connection with heartbeat ACKs and no protocol errors. The
  `protocol.welcome` capability is present in OpenAPI/canonical fixture and
  server code (`capabilities: ["dashboard"]`, commit `b7a4cd6`); live subscription
  itself is the authoritative smoke check. Weather/PC/Home tabs should show live
  data rather than `unsupported_server`; capture screenshots/serial evidence
  without credentials.
- Owner-only browser endpoint `GET /api/v1/browser/dashboard` with a real
  browser session -> 200; before the HA allowlist update PC usage cards may show
  explicit unavailable placeholders (not zeros).

## Home Assistant rollout (after the new server is live)

Ordering is mandatory: the old production server (`6d6cd06`) uses
`#[serde(deny_unknown_fields)]` on `WeatherReading` without `precipitation_unit`
and rejects `%` sensors without `device_class`. Syncing the new
`normalization.py` or a six-sensor `%` allowlist to the old server would make
weather/sensor snapshots fail. New server accepts both old and new HA payloads,
so server-first is backward compatible.

1. Verify the HA component files currently on `alex-center` match this branch
   (SHA-256 lowercase):
   - `home_assistant/custom_components/rockserver_bridge/__init__.py`:
     `8566848f7f801a01739f35dbfd6a5aa00ad6314b8f823bf1a8e17d52f80277` (already
     synced for DASH-00A per `docs/status.md`; re-check only).
   - `home_assistant/custom_components/rockserver_bridge/normalization.py`:
     `7ba385a4d2b14ad4028dbc8e66265f9ea86816f4034cf6b9a4d02add10e1e2ed`
     (changed by DASH-01: `%` with no device class + optional
     `precipitation_unit`).
2. Sync only `normalization.py` to the HA config directory
   `/var/lib/homeassistant/custom_components/rockserver_bridge/normalization.py`
   on `alex-center` using the established SSH target and an owner-entered
   interactive `sudo` install (do not put passwords in commands/logs), then
   restart the `homeassistant` container. Exact shape:
   ```powershell
   $src = "home_assistant\custom_components\rockserver_bridge\normalization.py"
   (Get-FileHash $src -Algorithm SHA256).Hash.ToLower()
   scp $src alex-center:/home/alex/normalization.py
   ssh alex-center "sha256sum /home/alex/normalization.py"
   ssh -t alex-center "sudo install -m 0644 /home/alex/normalization.py /var/lib/homeassistant/custom_components/rockserver_bridge/normalization.py && sudo docker restart homeassistant"
   ```
   Confirm the remote hash equals the local hash, the HA process restarts cleanly,
   and the RockServer bridge reconnects with no repeated `disconnected; retrying`
   or forecast/write errors in HA/RockServer logs (log only safe summaries).
3. Update the owner allowlist to the six default Glances PC sensors plus weather:
   - `weather.forecast_home_assistant`
   - `sensor.192_168_31_77_cpu_usage`
   - `sensor.192_168_31_77_tctl_temperature`
   - `sensor.192_168_31_77_amd_gpu_gpu_amd0_temperature`
   - `sensor.192_168_31_77_amd_gpu_gpu_amd0_processor_usage`
   - `sensor.192_168_31_77_memory_usage`
   - `sensor.192_168_31_77_disk_usage`

   Preferred no-rotation path: sign in to the RockServer cabinet -> Devices ->
   Home Assistant, enter the six sensor IDs and weather entity, **Save list**.
   This keeps the current bridge credential and reconnects with a fresh snapshot.
   Operator fallback (replaces the whole allowlist and rotates the bridge
   credential; on `alex-center` the owner must then paste the newly printed
   `ha1.` key into the HA integration's Configure/options and never log it):
   ```text
   cd /opt/rockserver
   sudo env ROCKSERVER_IMAGE=rockserver:sha-<RELEASE_SHA> ROCKSERVER_CADDY_IMAGE=rockserver-caddy:sha-<RELEASE_SHA> docker compose --project-name rockserver --env-file release.env -f compose.yaml -f compose.production.yaml run --rm --no-deps --entrypoint /usr/local/bin/ha_bridge_admin rockserver provision <OWNER_USER_UUID> weather.forecast_home_assistant sensor.192_168_31_77_cpu_usage sensor.192_168_31_77_tctl_temperature sensor.192_168_31_77_amd_gpu_gpu_amd0_temperature sensor.192_168_31_77_amd_gpu_gpu_amd0_processor_usage sensor.192_168_31_77_memory_usage sensor.192_168_31_77_disk_usage
   ```
   `<RELEASE_SHA>` is the full deployed commit SHA and `<OWNER_USER_UUID>` is the
   owner `users.id` from the protected account administration path. Provisioning
   clears old observations and invalidates the previous bridge connection.
4. Live acceptance: verify `GET /api/v1/browser/home-assistant` shows the six
   sensors/weather connected and fresh (or explicit unavailable for a genuinely
   unavailable Glances entity, never a fabricated zero); verify
   `GET /api/v1/browser/dashboard` and the ESP32 Weather/PC/Home tabs show fresh
   weather + forecast, six PC cards with source attribution, and Home cards from
   HA/Yandex. Test voice/`display.show_view(sensor_grid)` -> Home and physical
   panel touch manually; these remain owner-visible acceptance steps.

## Rollback plan

- **Server:** the previous verified production image
  `rockserver:sha-6d6cd0617a8e19374a9d9ac42a03c8638bda697f` (pair with its Caddy
  image) remains on the VPS. Because DASH adds no migrations/schema/env changes,
  rollback is a redeploy of that approved commit/image (OPS-001-D of the clean
  previous commit or `deploy/release.ps1 -Mode rollback -Image <approved-digest>`
  with the production env-file and `-ReadinessUrl`), followed by
  `GET /health/ready` HTTP 200. No database restore is required for these
  additive application changes.
- **HA coupling:** if reverting the server after HA rollout, also restore the
  previous `normalization.py` (pre-DASH-01, without `precipitation_unit` / `%`
  support) and the previous allowlist (weather + supported temperature sensors)
  before or together with the server rollback; otherwise the old server rejects
  the newer weather/sensor payloads. Ordering for rollback is therefore the
  reverse of deployment: restore HA normalization/allowlist to the old shape,
  then roll back server (or keep the new server, which accepts old HA payloads).
- **Firmware:** no rollback is required for server rollback because the patched
  firmware's capability gate keeps it connected to the old server; the old
  firmware also works with the new server. If a firmware image rollback is ever
  needed, use an app-only flash of the previously verified build without
  erasing NVS/OTA.

## Residual risks / follow-ups

- Owner-managed backup freshness remains an operational dependency; deploy-time
  `pg_dump` is disabled by policy.
- `ROCKSERVER_DASHBOARD_PC_SENSORS` override is not forwarded by OPS-001-D
  compose/release.env owner allowlist; default curated cards are used.
- HA live PC values depend on Glances entities being fresh; unavailable entities
  render explicit unavailable quality/freshness, not zero.
- The earlier 32-minute DASH-09 soak's audio underruns were traced to a
  `rock-esp32` PCM-tap token-bucket pacing bug fixed separately in this
  follow-up; see `rock-esp32/docs/gui-progress.md` for the fix and soak result.
  The production server release itself does not modify audio streaming/relay
  code.
