# Project status

Last updated: 2026-12-25

## Track recording to Home Assistant deploy `e55d6d2` - 2026-12-25

- **Commit/deploy:** committed all implementation/docs as `e55d6d2faee430d620cad8b8229e141dccb2102d` (`feat(recording): save owner-listened tracks to Home Assistant`), pushed to `origin/master`. OPS-001-D deploy reported `status=succeeded`, `readiness=passed`, remote image `sha256:e0df5c6d0ab08f9a19297aa96b0c81f0096b0bce375d195f652dd2fac20760e4`, image revision label `e55d6d2faee430d620cad8b8229e141dccb2102d`, artifact `sha256:8a6cb7494521067dd733f0080af005bef0fd995fd8e14870e1438c611d11ea1f`, catalog `2026.08.2-mobile.1` (16 825 stations), log `/home/rockserver/logs/deploy-e55d6d2faee430d620cad8b8229e141dccb2102d.log`. First local Docker build attempt timed out downloading crate `mime 0.3.17` from crates.io before any upload/remote change; retry built and deployed successfully. Pre-deploy production database backup created separately: `/opt/rockserver/backups/rockserver-pre-e55d6d2-20261225T172800Z.dump` (70 680 467 bytes, SHA-256 `b32019d43371c3fcc5f54635fd995cf57c92d3ed273d369d5ffc715d5611e107`, mode 0600; deploy-time `pg_dump` remains disabled in OPS-001-D). Migration `0033_add_track_recordings.sql` applied at startup (`_sqlx_migrations` max version `33`, `track_recordings` exists).
- **Production smoke:** `GET https://rockplatform.win/health/ready` HTTP 200 `{"status":"ok"}`; unauthenticated `GET /api/v1/browser/recordings` and `GET /api/v1/browser/home-assistant` HTTP 401; unauthenticated `GET` on the PUT-only `/api/v1/browser/home-assistant/recording` HTTP 405; served bundle `assets/index-AMFyJU3K.js` contains `/api/v1/browser/recordings` and «Сохранять треки». Running `rockserver` container image ID and `org.opencontainers.image.revision` label match the release above.
- **Home Assistant bridge v0.2.0:** old component 0.1.0 backed up on `alex-center` at `/home/alex/rockserver_bridge-backup-pre-e55d6d2.tar.gz` (SHA-256 `4ed9f9672c03af60e0a5d3c5c0c4b2768afd508dfda3662c052de333d0563c38`). New `rockserver_bridge` directory (manifest `0.2.0`, all modules incl. `commit_observer.py`, `connection.py`, `ffmpeg.py`, `media.py`, `passthrough.py`, `protocol.py`, `recording_base.py`, `recordings.py`, `session.py`, `transcode.py`) transferred via bundle (SHA-256 `c4b5adbcd139e5db0754b6c0a2a0822e74fc0238755d11c96396dcb28b51d1ea`) into the live `homeassistant` container `/config/custom_components/rockserver_bridge`, replacing the old directory; `homeassistant` restarted (~17:39 UTC), component loaded with no post-restart `rockserver_bridge` warnings/errors; production `home_assistant_integrations` has 1 active integration with fresh `last_ingest_at=2026-12-25 17:39:58.397364+00` (bridge traffic after restart). `/media/rockserver` does not exist yet (created on first recording); recording setting remains default disabled and no live track recording was exercised.
- **Not verified live:** real station recording in production, MP3/AAC/OGG/Opus file creation in live HA `/media/rockserver`, HA Media Browser playback of raw `.aac`, bridge ffmpeg transcode inside the live HA container (host ffmpeg 8.0.1-only verification), and browser interaction with the cabinet. No secrets were logged or committed; docs-only follow-up contains this record.

## Track recording Step 9: final docs, diagrams, rollout checklist and tree-wide verification - 2026-12-25

- **Implemented (uncommitted):** documentation-only final step of `docs/roadmap/ha-track-recording.md`; no source, test, dependency, migration, `Cargo.toml`, commit, push, deploy, live HA or production changes. The working tree now carries Steps 1–9 implemented and verified locally/on `alex-center`, uncommitted.
- **Files/sizes:** `README.md` 94 lines/9,573 B (concise Home Assistant bridge + owner-only recording mention with links); `docs/architecture.md` 279/34,234 B (new "Owner-only track recording" section covering relay tap, `TrackRecorder`/audio pipeline, O3 repack + HA ffmpeg OGG/Opus transcode, limits/discard/20 s/next-title/Ogg header cache/verified start/~2 s poll, protocol v2, registry/timeouts/close priority, persistence `0033`, browser API/CSRF/codes, six-tab cabinet/formats, metrics/privacy, Python bridge v2/media_root/no-clobber commit/limits/cancel-safe commit, and unverified limits); `src/ARCHITECTURE.md` 106/16,193 B (new `recording` module row, focused submodule maps for `recording/`, `http/recording_tap/`, `http/ha_bridge/`, browser recording/query modules, and test suites/fixtures); `docs/home-assistant-bridge.md` 482/37,004 B (cabinet/API description, rollout/live-verification status replacing stale pilot text, corrected Step 9 pointer); `docs/service-diagrams.html` 226/49,219 B (valid UTF-8/CRLF preserved; new CURRENT `#track-recording` diagram/cards, updated Home Assistant/inside/footer status, TOC link; parsed HTML balanced/no CJK leftovers); `docs/roadmap/ha-track-recording.md` 1,408/159,155 B (top status Steps 1–9 complete/uncommitted, Step 9 marked done with scope/results, new detailed «Чек-лист выката и отката» (а)–(ж)); `docs/status.md`/`docs/tasks.md` this entry. No secrets, tokens, passwords, private keys or production values added.
- **Documentation content:** only verified behavior is stated as current. Bridge doc/status notes: legacy v1 HA component sensors/weather/forecast live-verified 2026-12-19; new v2 recording component (manifest 0.2.0) implemented and offline-tested (offline unittest + host ffmpeg 8.0.1 temp-root run) but **not** synced to/restarted in live HA; live container ffmpeg 8.1.2 only read-only probed in Step 1 spike. Checklist covers preflight/database backup and startup migration `0033`, owner-approved OPS-001-D server deploy, full component sync to `/var/lib/homeassistant/custom_components/rockserver_bridge/` (including `media.py`, `protocol.py`, `ffmpeg.py`, `recording_base.py`, `passthrough.py`, `transcode.py`, `recordings.py`, `session.py`, `connection.py`, `commit_observer.py` with hash/manifest 0.2.0 check and `homeassistant` restart), cabinet options `media_root` (dedicated absolute folder, default `/media/rockserver`)/`ffmpeg_path`, «Сохранять треки» switch/capability/ready/reason checks, live MP3/AAC/OGG/Opus/stop/short/offline/cabinet checks, server→HA order with v1 compatibility (new component incompatible with old server), rollback HA first then server, data/file retention, and honest risks (hard-link commit requirement, ffmpeg availability/8.1.2 not run live, CLI revoke ≤~30 s window mitigated by verified start, Opus TOC 2/3 discard, HE-AAC/raw `.aac` playback unverified, web DOM/adaptive static-only).
- **Checks (alex-center, `/home/alex/rockserver`):** edited docs synced (SHA-256 matched local); `cargo fmt --check` clean; strict `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green (452 lib; 48 `ha_bridge_protocol_api`; 38 `relay_recording_api`; 25 `openapi_contract`; 16 `recording_api`; 5 `listening_read_api`; 1 `recording_api_logs`; 1 `logs_no_request_text_api`; existing suites; 42 gated PostgreSQL ignored by default). Disposable `pgvector/pgvector:pg17` on loopback `127.0.0.1:55432` trust-auth DB `rockserver_test` with `TEST_DATABASE_URL=postgres://postgres@127.0.0.1:55432/rockserver_test` and `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1`: `cargo test --test postgres_integration -- --ignored --test-threads=1` passed **42/42**, container removed. Web on alex-center (Node v26.15.1, pnpm 11.19.0): `pnpm install --frozen-lockfile` up to date; `pnpm typecheck` clean; `pnpm test` **67/67** passed; `pnpm build` passed (Vite 6.4.3). Python `python3 -m unittest discover -s home_assistant/tests -v` **77/77** passed offline. `git diff --check` clean on Windows and `alex-center`; no unexpected temporary artifacts/secrets in the tree.
- **Status/limitations:** all Steps 1–9 done and verified; **uncommitted**, no commit/push/deploy and live HA untouched. Unverified live: real stations/production playback, live HA container recording/transcode on ffmpeg 8.1.2, raw `.aac` playback in HA Media Browser/browser, HE-AAC streams, Opus TOC code 2/3 handling (explicit discard), interactive DOM/responsive six-tab layout. No new code/tests were changed in Step 9.

## Track recording Step 8: web cabinet recording switch and recordings tab - 2026-12-25

- **Implemented (uncommitted):** web-only Step 8 changes in `web/`; no backend, OpenAPI, Python, dependencies, commit, push, deploy or live HA changes. `web/src/api.ts` adds `RecordingCapability`, `RecordingStatus`, `RecordingItem`, `RecordingsPage`/`RecordingPage`, extends `HaOverview` with required `recording`, and adds `api.listRecordings({ stationId?, limit?, offset? })` (`GET /api/v1/browser/recordings` with `URLSearchParams` for `limit`/`offset` and optional `station_id`, same-origin credentials, no tokens/identity fields) plus `api.setHomeAssistantRecording(enabled, csrfToken)` (`PUT /api/v1/browser/home-assistant/recording`, `X-CSRF-Token`, default `Content-Type: application/json`, exact JSON body `{"enabled":bool}`), mirroring existing HA mutations and 204 handling.
- **HA card and review fixes:** `HomeAssistantCard` renders a recording panel from the overview `recording` block with an accessible `role="switch"` button (`aria-checked`, `aria-label="Сохранять треки"`, `aria-disabled` + `aria-busy` without native `disabled` so focus stays on the switch, guarded click), a `role="group"` recording panel, and global `button:focus-visible`. `initialHomeAssistantState()` starts with `loading: true` so the first render shows the loading message and blocks actions until the first overview resolves; `startHomeAssistantMutation` also rejects while `loading`. Pure card state/sequence transitions now live in `homeAssistantRecording.ts`: `HomeAssistantState` with `loadSeq`/`mounted`, `beginOverviewLoad`/`finishOverviewLoad` (latest request always clears `loading`, including silent ones; superseded/unmounted responses are no-ops), mutually exclusive `startHomeAssistantMutation`/`finishHomeAssistantMutation` for `busy` vs `recordingBusy`, `canToggleRecording` guard, and mounted-safe notice/data transitions. All HA mutations (credential, selection, revoke, recording toggle, refresh) are mutually blocked with guards and disabled/aria-disabled UI. A successful recording PUT immediately updates derived enabled/ready/reason and shows the success notice; a superseded silent refresh keeps that confirmation, a failed refresh replaces it with the retryable warning, and failed PUTs show fixed safe Russian error copy for 401/403/404/503/malformed responses without server messages/details; unmount cancels late state changes and `ifMounted` guards local credential/message updates after awaits. The panel shows enabled, HA bridge online, MP3/AAC passthrough and OGG/Opus capability/ffmpeg hints, readiness, all reason hints (`store_unavailable`, `integration_not_connected`, `disabled`, `bridge_offline`, `capability_missing`, `null/ready`), and honest scope text: recording only runs with connected HA during RockServer listening, files go to the Home Assistant media folder (default `/media/rockserver`) and play in HA Media Browser; OGG/Opus transcode is unavailable unless a working ffmpeg and supporting bridge exist. Existing sensors/weather/key/selection/revoke/refresh behavior and tests are preserved.
- **Recordings tab:** new sixth `"recordings"` tab «Записи» in `SidebarNav` (between «Песни» and «Устройства»), rendered by `AccountCentre` via `RecordingsView` while keeping `Header`, `PlayerDeck`, the single `<audio>`, existing tabs, voice/search/genre flows and the active «Песни» branch. Pure async pager logic is extracted into executable `createRecordingPagerController` in `recordingPaging.ts` (single in-flight guard, generation cancellation, id dedupe, next offset = requested offset + server `limit`, `has_more`, empty-page end, max offset stop, next-page error retains rows/exposes retry, reset key isolation); `useRecordingPages` is a thin React adapter with unmount cancellation. `recordingPaging.ts` also holds tested formatters (`Artist — Title` with `raw_title` fallback, station name/id/fallback, ru-RU date fallback, mm:ss/h:mm:ss duration fallback, Russian byte-size fallback, `MP3`/`AAC` plus `MP3 (из OGG)`/`MP3 (из Opus)` for `ogg_transcode`, no sha256/extra fields). `RecordingsView` shows loading/empty/error+retry/list, `ListFooter` with `loadingLabel="Загрузка записей…"`, refresh button, HA Media Browser hint and no playback controls.
- **Styles/layout/modularity:** new recording and HA-switch styles (including 900/760/390 recording media queries, `[aria-disabled="true"]`, wrapping/min-width guards) moved to `web/src/recordings.css`, imported at the top of `web/src/style.css`; dead `.passthrough` badge class and duplicate switch `:focus-visible` rule removed. The recordings error panel uses the compound `.deck-panel.recordings-error-panel` selector for its red background/border so it outranks the later `.deck-panel` rule after Vite inlines the import; the built `dist/assets/index-*.css` was inspected and contains the compound rule before `.deck-panel` with higher specificity. Six-tab mobile navigation uses `repeat(6, minmax(0, 1fr))` at 768/760 with 390px compaction in `style.css`. `AccountCentre` was split by extracting `DevicesView` (devices tab markup) and `AccountGate` so it is now 488 lines; `browser-harness.mjs` (638) remains a pre-existing >500-line fixture file; all new modules are <400 lines.
- **Tests/harness:** new `web/tests/recordings.mjs` root plus `tests/recordings/{helpers,api-paging,state-controller,ui-fixtures}.mjs`. Executable tests cover API query/PUT body/headers/CSRF parity/errors with mocked fetch, paging merge/reset/failure helpers, formatters, HA reason/error/status helpers, pure card state (`busy`+`recordingBusy` exclusion, silent/non-silent overlap and superseded responses, successful/superseded/failed PUT + refresh failure, unmount), pure pager controller (single in-flight, server offsets, next-page error retention/retry, reset/cancel races), and stage 11 fixture handler (CSRF/JSON/Content-Type/query/pagination/offline/store-unavailable/first-failure retry). React hook/component rendering and CSS/nav/playback-boundary checks remain static source assertions because the repo has no DOM/React test runner; `docs` states this distinction. `tests/recordings-harness.mjs` provides deterministic `--stage11`, `--stage11-empty`, `--stage11-page-fail`, `--stage11-recording-fail`, `--stage11-recording-offline`, `--stage11-store-unavailable` fixtures wired through `browser-harness.mjs`. Updated `ux-regression` and `listening` tests for six sections/tabs and extracted devices/gate modules without weakening existing assertions; `package.json` test script includes `tests/recordings.mjs`.
- **Files/sizes:** `web/src/api.ts` 128, `recordingPaging.ts` 293, `homeAssistantRecording.ts` 249, `useRecordingPages.ts` 76, `components/RecordingsView.tsx` 128, `components/HomeAssistantCard.tsx` 295, `components/DevicesView.tsx` 51, `components/AccountGate.tsx` 25, `components/AccountCentre.tsx` 488, `components/SidebarNav.tsx` 72, `style.css` 1101, `recordings.css` 136; `web/tests/recordings.mjs` 4, `tests/recordings/helpers.mjs` 22, `tests/recordings/api-paging.mjs` 337, `tests/recordings/state-controller.mjs` 292, `tests/recordings/ui-fixtures.mjs` 259, `tests/recordings-harness.mjs` 177, `tests/browser-harness.mjs` 638 (pre-existing 622 before this step), `tests/ux-regression.mjs` 373, `tests/listening.mjs` 340, `web/package.json` 24.
- **Checks (alex-center):** `pnpm install --frozen-lockfile` up to date; `pnpm typecheck` clean; `pnpm test` **67/67** passed (all existing suites plus new executable recordings/state/fixture tests, including initial loading-state and compound error-panel selector assertions); `pnpm build` (typecheck+lint+Vite, CSS import included) passed and built `dist/assets/index-*.css` was inspected for `.deck-panel.recordings-error-panel`; `cargo fmt --check` clean; strict `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green (452 lib, 48 `ha_bridge_protocol_api`, 38 `relay_recording_api`, 25 `openapi_contract`, 16 `recording_api`, 5 `listening_read_api`, 1 `recording_api_logs`, existing suites; 42 gated PostgreSQL ignored). `git diff --check` clean Windows and `alex-center`. No gated PostgreSQL needed (backend unchanged).
- **Limitations/next:** recordings UI lists all owner recordings only; station filtering exists in API/hook reset key but has no filter control in this MVP. Playback/management stays in HA Media Browser; no preview or download in cabinet. React hook/component DOM interaction and six-tab mobile visual layout are not executed by a browser test runner; pure controller/state logic is executed directly and component/CSS wiring is checked statically. `browser-harness.mjs` remains over the 500-line guideline (pre-existing); `style.css` remains a large pre-existing base stylesheet with new recording CSS extracted to `recordings.css`; new modules are <400. Step 9 final docs/diagrams/rollout checklist remains next.

## Track recording Step 7: browser recordings and recording-setting HTTP API - 2026-12-25

- **Implemented (uncommitted):** owner-scoped `GET /api/v1/browser/recordings` with the same trusted-proxy + `rockserver_browser` cookie auth as listening (`403 untrusted_request`, `401 authentication_required`, `503 auth_unavailable`), server-derived owner, strict query validation (`limit` 1..=50 default 20, `offset` 0..=10000 default 0, optional non-empty `station_id` <=256 without controls) through a shared strict parser (`src/http/browser_query.rs`, also used by the listening endpoints): invalid percent escapes or non-UTF-8 decoding (`%FF%FE`, `%ZZ`, truncated `%`) and unknown/duplicate/out-of-range values return `400 malformed_request`. Listing uses `RecordingStore::list_recordings_for_user` with `limit+1` lookahead and returns `{recordings, limit, offset, has_more}`; elements contain exactly `id`, `station_id`, nullable `station_name`/`artist`/`title`, `raw_title`, `storage_mode`, `source_codec`, `format`, `mime`, `bitrate_bps`, `recorded_at` (RFC3339 `started_at`), `duration_ms`, `byte_size`, `relative_path`, with no owner/cookie/token/stream URL/digest fields and no raw-title logging. Timestamp formatting is fallible in both browser read handlers: an unexpected unformattable store timestamp logs a bounded reason and returns `503 service_unavailable` instead of panicking. `Cache-Control: no-store` + `X-Request-Id`; missing/failing store returns `503 service_unavailable` without storage details. Extended `GET /api/v1/browser/home-assistant` with flattened `recording` block `{enabled, bridge_online, capabilities, ready, reason}`: `enabled` from `RecordingStore::record_tracks_enabled` under the bounded `settings_read` timeout (missing/failing/hanging -> false), then one atomic post-read `RecordingBridgeHub::active_capabilities` snapshot supplies `bridge_online` (`is_some`) and the actual capability subset (`passthrough`, `ogg_transcode`) so online/capabilities/ready/reason stay consistent when the bridge connects or disconnects during the slow store read; `ready` only when connected + enabled + online + passthrough, reason precedence `store_unavailable` -> `integration_not_connected` -> `disabled` -> `bridge_offline` -> `capability_missing` -> null. Missing/failing recording storage cannot fail the existing 200 overview; existing fields/codes are preserved (missing/failing HA bridge store stays `503 integration_unavailable`; revoked/absent integration stays disconnected 200 with `integration_not_connected`). Added `PUT /api/v1/browser/home-assistant/recording` using the same trusted first-party origin/proxy + browser cookie + bound CSRF boundary as HA selection/credential (`403 untrusted_request`, `401 authentication_required`, `403 csrf_failed`, `503 auth_unavailable`); Content-Type media type before `;` must be exactly `application/json` (case-insensitive, parameters like `; charset=utf-8` allowed; missing/`application/jsonx`/`application/json-patch+json` -> `400 malformed_request`); strict body is exactly `{"enabled":bool}` (16 KiB, `deny_unknown_fields`, duplicate/missing/wrong-type/unknown rejected: malformed JSON/schema -> `400 malformed_request`, oversized -> `413 request_too_large`). It persists via `RecordingStore::set_record_tracks_enabled`, pushes `recording.settings` through `RecordingBridgeHub::push_settings` (offline/full queue is not an error; next welcome reads the stored value), returns `204` with empty body plus `Cache-Control: no-store` and `X-Request-Id`; absent/revoked/deleted integration -> existing `404 integration_not_found`, missing/failing store -> `503 integration_unavailable`. To close the welcome/registration vs PUT race, v2 `integration.hello` re-reads the setting under the same bounded timeout after registering the connection: the read helper returns `Option<bool>` so missing/failing/timed-out storage is distinct from `false`; the first welcome maps `None` to `false`, while the post-registration reconciliation pushes `recording.settings` only when the second read succeeds and differs from the welcome value (error/timeout keeps the welcome value and sends no false push). That push is bound to the exact `BridgeIdentity` via `RecordingBridgeHub::push_settings_for_identity`, so a replaced connection never receives a stale settings frame from the old hello handler; delivery is guaranteed while that identity stays active (unless its bounded queue is full), while ordering relative to concurrent recording frames from the relay tap is not strictly fixed. Welcome/snapshot ordering and existing bridge tests are unchanged. `BrowserSessionResolver` gained defaulted fail-closed `resolve_browser_mutation_user` (Postgres maps to `browser_session_user_with_csrf`) wired into `browser_mutation_owner`; HA overview read auth also honors the shared resolver override. Wrong-value CSRF keeps the existing combined session/CSRF lookup `401 authentication_required`; missing/empty/overlong CSRF header returns `403 csrf_failed`.
- **Files/sizes:** new `src/http/browser_query.rs` 136, `src/http/browser_recording.rs` 167; `src/http/browser_listening.rs` 293; `src/http/ha_bridge/read.rs` 200, `manage.rs` 292, `registry.rs` 399, `handlers.rs` 367, `io.rs` 138; `src/http/ha_bridge.rs`, `src/http/endpoints.rs` 443, `src/http/endpoints/routes.rs` 266, `src/http/account/browser.rs`, `src/auth/mod.rs`, `src/persistence/account_postgres/browser.rs`; `api/openapi.yaml` 4984 (new paths/params/schemas `RecordingStatus`/`RecordingItem`/`RecordingsPage`/`RecordingSettingsRequest`, required `HaBridgeOverview.recording`, and 400/413 PUT responses with `ErrorResponse` content); fixtures `tests/fixtures/ha-bridge/v1/{overview,invalid-native-overview}.json`; docs `docs/{home-assistant-bridge,architecture,status,tasks}.md`. Tests: `tests/recording_api.rs` 25 + `tests/recording_api/{common,fake,gate,ws,list,errors,overview,overview_robustness,settings,settings_store,settings_push}.rs` (378/369/82/196/282/300/217/334/256/125/123; 16 tests), `tests/recording_api_logs.rs` 115, `tests/openapi_contract/recording.rs` 310 (+ registration/surface checks), `tests/listening_read_api/errors.rs` 269, `tests/ha_bridge_protocol_api.rs` 61 + `tests/ha_bridge_protocol_api/welcome_settings_race.rs` 189 + new `tests/ha_bridge_protocol_api/welcome_settings_reconcile.rs` 189, gated `tests/postgres_integration/recording/api.rs` 253 + `recording.rs`. Log guard and response checks include actual `HA_TOKEN_A`/`HA_TOKEN_B` values.
- **Checks (alex-center):** `cargo fmt --check` clean; strict `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green (452 lib, 48 `ha_bridge_protocol_api` including deterministic welcome/PUT race, second-read error/timeout, and replacement-identity tests, 38 `relay_recording_api`, 25 `openapi_contract`, 16 `recording_api`, 5 `listening_read_api`, 1 `recording_api_logs`, existing suites; 42 gated PostgreSQL ignored by default). Disposable `pgvector/pgvector:pg17` loopback `127.0.0.1:55432` trust-auth DB `rockserver_test` with `TEST_DATABASE_URL=postgres://postgres@127.0.0.1:55432/rockserver_test` and `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1`: `cargo test --test postgres_integration -- --ignored --test-threads=1` passed **42/42** (including the new real-Postgres recordings/PUT/overview/CSRF test), container removed. `git diff --check` clean Windows and `alex-center`. No commit/push/deploy; no web cabinet, Python, migration, Cargo dependency, production or live HA changes.
- **Limitations/next:** web cabinet tab/toggle is Step 8; final docs/diagrams/rollout checklist is Step 9. PUT codes are `400 malformed_request` (including missing/wrong Content-Type), `413 request_too_large`, `404 integration_not_found`, and the existing CSRF codes (wrong-value CSRF keeps combined lookup `401`; missing/malformed header `403`). The recordings list returns finalized rows only (no in-flight state, stream URLs, or file digests). v2 welcome performs a second bounded settings read after registration (overlapping PUT may emit an idempotent duplicate `recording.settings` frame; second-read error/timeout leaves the welcome value); settings push order relative to concurrent recording frames is not strictly fixed; read-only resolver fakes fail closed on mutations via the default method.
## Track recording Step 6: Python bridge v2 recording and ffmpeg transcode - 2026-12-25

- **Implemented (uncommitted):** `home_assistant/custom_components/rockserver_bridge` now connects with `integration.hello` v2 and mandatory `recording_capabilities` (`passthrough` always, `ogg_transcode` only after a bounded ffmpeg probe), validates v2 welcome (`protocol_version: 2`, `capabilities` containing `recordings`, boolean `recording_enabled`), stores `recording.settings`, and handles `recording.start`/`finish`/`commit`/`discard` plus binary chunks `[version=1][uuid 16][seq u32 BE]+payload 1..16 KiB`. The connection runs a concurrent reader/dispatcher and paced sensor/weather/forecast/heartbeat sender with serialized JSON writes; existing sensor, 900 s forecast, heartbeat, reconnect/backoff and 401 behavior is preserved. Recording handlers stay non-blocking; disk I/O, SHA-256, fsync, no-clobber hard-link commit, cleanup and the ffmpeg probe use executor threads; each transcode is an async subprocess with fixed arguments and no shell.
- **Architecture/files:** new `commit_observer.py` (bounded cancel grace + tracked background commit cleanup observers), `media.py` (path validation, symlink-safe resolution, dedicated-root `.part` cleanup, disk reserve, no-clobber hard-link commit), `protocol.py` (bounded v2 frames/validators/builders), `ffmpeg.py` (strict MP3 frame parser + bounded stdout probe), `recording_base.py`/`passthrough.py`/`transcode.py`/`recordings.py` (manager, bounded per-track queues, passthrough writer, ffmpeg transcode writer), `session.py` (serialized sends, reply matching, reader dispatch) and `connection.py` (probe/cleanup, handshake, paced sender, connection shutdown); updated `__init__.py`, `config_flow.py`, `manifest.json` (0.2.0), `strings.json` with `media_root` (default `/media/rockserver`, dedicated absolute directory only) and optional `ffmpeg_path` (default `ffmpeg`). All new component/test modules are <400 lines (largest component `recordings.py` 389, `ffmpeg.py` 357; `commit_observer.py` 99; test support 378, connection tests 373, commit tests 344).
- **Recording behavior:** passthrough writes `.part` from a bounded 32-chunk queue via executor, hashes/sizes incrementally, fsyncs/closes on finish, verifies expected size/SHA-256, sends ready with `duration_ms = source_duration_ms`, and publishes on commit via atomic no-clobber `os.link` + `os.unlink` (existing final → `target_exists`; no hardlink support → explicit `commit_failed`; never overwrites). `recording_enabled` from welcome/`recording.settings` is explicitly informational in `RecordingManager` (server remains authoritative; starts are not gated on it). The probe checks executable/version, `libmp3lame` encoder, `vorbis`+`opus` decoders and a 0.25 s PCM-silence self-test parsed as valid MP3 under a 6 s deadline; each probe command captures at most 128 KiB stdout and kills the process on overflow (`output_too_large`) or timeout (version is internal and not sent in hello/heartbeat). OGG/Opus transcode feeds Ogg bytes to stdin, writes stdout to `.part` with incremental MP3 frame validation/hash, discards stderr, closes stdin on finish, waits 6 s for exit (2 s pump bound), fails bounded on stdin write timeout/early broken pipe, and reports actual frame-derived MP3 duration only on `rc==0` + complete valid output. Discard/error/timeout/close cancels workers, SIGKILLs and reaps ffmpeg, and deletes only that track's `.part`; open-part creation is cancellation-safe (cleanup awaits a delayed executor open, closes the late fd and removes `.part`); late/malformed binary chunks after finish/ready are ignored and cannot destroy a completed track. Commit is cancellation-safe: `atomic_commit` runs in a shielded task; cancellation waits a bounded 1 s grace absorbing repeated cancellations, then rolls back/cleans if the thread finished within grace, or hands off to a tracked background observer that is not cancelled with connection close and rolls back/cleans once a stuck thread eventually finishes (so `close()` stays bounded and no orphan final remains). Closing/discard before send or cancellation/error during `recording.committed` send rolls back final/cleans `.part` as a documented best-effort policy (protocol has no ack for `committed`; frame may already have reached server, but avoiding an orphan file is preferred); once `send(recording.committed)` returns successfully the final is never deleted by later closing/discard flags. Cleanup at startup/connect/close removes only `*.part` inside the dedicated resolved `media_root` without following symlinked directories; config rejects broad roots (`/`, `/media`, `/config`, `/home`, `/root`, `/etc`, `/usr`, `/var`, `/tmp`, other system roots) with a dedicated subfolder guidance message. Limits: 8 active tracks, 4 concurrent transcodes, 1 GiB output/size, 1..24 h duration, 50 MiB disk reserve checked at start and every 1 MiB; path validation rejects traversal/absolute/backslash/colon/control/empty segments/extension mismatch and symlink escapes; error codes are bounded `[a-z0-9_-]{1,64}`; logs only codes/modes/types/safe probe reasons (no paths/titles/payloads/hashes/stderr/secrets).
- **Tests/checks (alex-center):** offline `python3 -m unittest discover -s home_assistant/tests -v` **77/77** passed, repeated 5× without failure (~17.9 s each; stubs HA/aiohttp/voluptuous, fake executable ffmpeg scripts); deterministic tests cover v2 hello/welcome, welcome `recording_enabled`/`recording.settings` through `BridgeSession`, probe success/failure/timeout/128 KiB stdout flood, passthrough happy/commit/discard/mismatch/limits/parallel/interleaving/no-clobber/no-hardlink, fake-ffmpeg transcode happy/commit/discard/timeout/kill/reap/failures/parallel/capability limits/stdin early-exit + write timeout, late malformed binary frames after finish/ready, cancellation/discard during delayed open and commit before/after rename, close during commit, successful/late-flag commit keeps final, send failure/cancel during send rollback, cancel during atomic commit/shield + close timeout cancel, hung commit longer than close budget with bounded close + background observer rollback, repeated cancel during commit grace rollback with no leftover tasks/observers, slow disk write/error, path traversal/symlink/existing-file/cleanup/disk-full/queue-overflow, media_root forbidden-root validation/messages, connection concurrency/cancellation/close cleanup, reconnect/backoff/401, forecast refresh, and log privacy; JSON manifest/strings validated. `cargo fmt --check` clean, strict `cargo clippy --all-targets --all-features -- -D warnings` clean, full `cargo test` green (452 lib + 45 `ha_bridge_protocol_api` + 38 `relay_recording_api` and other suites; 41 gated PostgreSQL ignored; no Rust changes); `git diff --check` clean Windows/`alex-center`. Manual `/tmp` run with real host `/usr/bin/ffmpeg` 8.0.1-3ubuntu2 on synthetic `/tmp/spike/streams`: bounded probe available; Vorbis 128k 44.1 60 s → 1,440,705 B MP3, ready `duration_ms` 60,029, 192 kbps/44.1 kHz/stereo, head `fffbb044`, ready in 0.884 s; Opus 64k 48 60 s → identical size/duration, ready in 1.048 s; `ffprobe` reported 60.029375 s and `ffmpeg -f null` decode rc=0; committed files verified and temp media roots removed (no `/media`, live HA or production touched).
- **Limitations/next:** live HA component was not synced/restarted and no commit/push/deploy was made; new component requires protocol v2 server (deploy server first, then HA; old v1 component remains compatible with the new server); probe runs per connection (bounded up to ~6 s) and refreshes only on reconnect; concurrency cap for transcode is 4 while server allows 8 pending recordings; real-ffmpeg manual check used host 8.0.1/8.x (live HA container's 8.1.2 was not re-run in this step); live end-to-end install remains for rollout. Steps 7–9 remain future.

## Track recording Step 5 final review edge fix - 2026-12-25

- **Pre-Start passthrough baseline:** added additive public getter `TrackRecorder::detected_format()` (`src/recording/recorder.rs`, no behavior/API break, Step 3 tests green). `lifecycle.rs` now treats a resolved MP3/AAC stream as known passthrough even before any `Start` (baseline title period, `last_storage_mode == None`), and defers capability changes while format detection is still unresolved instead of rebuilding. A heartbeat `ogg_transcode` flip (including multiple flips) before the first `Start` now only updates/pends the bit and preserves `current_title`/`fed_offset`; the next full composition is recorded/committed as before. Ogg/Opus and terminally stopped recorder paths keep the existing conservative rebuild/discard/skip behavior; active passthrough and known passthrough mid-stream behavior is unchanged.
- **Test:** new integration test `capabilities::capability_flips_before_first_start_preserve_mp3_baseline` keeps recording enabled on an MP3 stream with only the baseline title (no `Start`), performs two live heartbeat capability flips (`false -> true -> false`), releases the stream, and asserts the next title change produces a committed `passthrough`/MP3 row without an `interrupted` discard. Existing `capabilities.rs` active-MP3 flip tests (both directions + subsequent Ogg commit/skip) and Ogg live capability tests remain.
- **Files/sizes:** `src/recording/recorder.rs` 110; `src/http/recording_tap/lifecycle.rs` 309; `tests/relay_recording_api/capabilities.rs` 255; all other tap/test modules unchanged from the previous entry and <400 lines; `lifecycle.rs` remains <400.
- **Checks (alex-center):** `cargo fmt --check` clean; strict `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green (**452** lib unit tests, **38** `relay_recording_api` integration tests; relay suite repeated 8x 38/38); disposable `pgvector/pgvector:pg17` `127.0.0.1:55432` trust-auth `rockserver_test` with `TEST_DATABASE_URL` + `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1`: gated `postgres_integration --ignored --test-threads=1` **41/41** passed and container removed; `git diff --check` clean Windows/`alex-center`. No commit/push/deploy; no HTTP/OpenAPI/Python/migrations/dependencies; roadmap untouched.
- **Remaining limitations:** same as before: ~2 s poll latency; Ogg/stopped capability flips conservatively rebuild/discard; active passthrough defers bit until track finishes (known passthrough stream adopts without restart); unresolved format defers until detection; metadata insert timeout has unknown real-PostgreSQL outcome; overflow stops tap for session; Steps 6-9 future.

## Track recording Step 5 second review fixes - 2026-12-25 (historical)

- **StreamTitle guard:** `passthrough.rs` now uses an 11-byte `StreamTitle` window helper (self-checked against a positive marker sample) instead of the accidental 10-byte comparison that could never match.
- **Fixed sleeps:** removed the fixed sleeps from `passthrough.rs` (AAC row wait, bad-ready/remote-error cases) and `privacy.rs`/concurrent-session test; positive/timeout/error paths wait on observable bridge log frames, metrics, rows or captured logs. Remaining fixed delays are only bounded settle pauses in negative no-event assertions in `basics.rs` (plus intended hold/delay helpers in `common.rs`/`stores.rs`); docs now state this scope precisely.
- **Active passthrough capability flip:** `lifecycle.rs` keeps a pending `ogg_transcode` bit when a live heartbeat flips capability during an active MP3/AAC recording; the active track is not interrupted and commits normally. A known fixed-codec passthrough stream adopts the new bit after the active track/idle without recorder restart or baseline reset; Ogg/Opus streams and stopped recorders still rebuild from a fresh baseline (`ogg_headers_missing`/`transcoder_unavailable` skip/discard). New `capabilities.rs` tests flip capability in both directions via real v2 heartbeat while an MP3 track is active, assert the track row commits without `interrupted`, then verify a subsequent Ogg session commits `ogg_transcode` when enabled or skips `transcoder_unavailable` when disabled.
- **Insert timeout semantics:** `finalize.rs` comment, `docs/home-assistant-bridge.md` and test naming now state the timeout outcome is unknown for a real PostgreSQL store: `INSERT ... ON CONFLICT (id) DO NOTHING` may still complete after the future is dropped; the row is idempotent by `recording_id`, the HA file is already committed, and `stage=store,reason=timeout` records the timeout without claiming the row is guaranteed absent. The in-memory test asserts absence only for its fake that inserts after the delay.
- **Deterministic interrupted metrics:** session-level `Discard { recording_id: None, reason: Interrupted }` is always suppressed; each started slot is counted exactly once via its `Some(id)` discard regardless of event ordering. Unit test in `worker_tests.rs` feeds duplicate `None` plus two active slot discards in forward and reverse orders and asserts metric `interrupted == 2` and exactly two bridge discard frames.
- **Docs/comments:** corrected terminal-stop unit-test description (tap active gate/queue/failed state stops; audio and listening-history continue); marked earlier Step 5 status/task entries historical where they contain superseded numbers; current layout: `worker.rs` 214 + `lifecycle.rs` 289 + `worker_tests.rs` 348 + `tests.rs` 66, `passthrough.rs` 329 + `passthrough_errors.rs` 86, `capabilities.rs` 171 — all new/split modules <400; fixed typos and kept roadmap untouched.
- **Checks (alex-center):** `cargo fmt --check` clean; `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green (**452** lib unit tests incl. 7 recording-tap unit tests; **37** `relay_recording_api` integration tests; existing suites unchanged and green); relay recording suite repeated 8x (37/37 each); disposable `pgvector/pgvector:pg17` `127.0.0.1:55432` trust-auth `rockserver_test` with `TEST_DATABASE_URL` + `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1`: gated `postgres_integration --ignored --test-threads=1` **41/41** passed and container removed; `git diff --check` clean Windows/`alex-center`. No commit/push/deploy; no HTTP/OpenAPI/Python/migrations/dependencies.
- **Remaining limitations:** settings/capability poll latency (~2 s default); capability flip on an active Ogg stream or stopped recorder conservatively rebuilds/discards; an active passthrough stream defers the bit until the track finishes/idle and keeps its recorder (codec cannot switch to Ogg mid-session); metadata insert timeout has unknown real-PostgreSQL outcome; queue overflow stops tap for the session; Steps 6-9 remain future.

## Track recording Step 5 review fixes - 2026-12-25 (historical)

- **Bounded metadata insert:** `finalize.rs` wraps `RecordingStore::insert_recording` in the hub's `settings_read` timeout (default 2 s). Timeout produces bounded metric `recording_errors_total{stage="store",reason="timeout",remote_code="none"}` without panic or row; slow-store integration test uses a 600 ms fake insert against a 100 ms timeout and verifies no row while bridge commit completed.
- **Live capability changes:** worker stores the active `ogg_transcode` bit and compares it on each settings poll. A real heartbeat capability change rebuilds `TrackRecorder` from a new baseline (active tracks discarded `interrupted` conservatively); enabling capability on a stopped Ogg stream skips with `ogg_headers_missing`, disabling it mid-stream skips new Ogg with `transcoder_unavailable`. Integration tests use live v2 heartbeat capability updates through a fake bridge command channel for both false->true and true->false, asserting no start/row and listener audio continuity.
- **Hot-path title allocation:** `RecordingTap::on_title` now takes `Option<&str>` and checks active state before allocating `String`; `ConnectionTracker::on_title` passes the borrowed title with no clone while disabled/offline.
- **Terminal stop deactivation:** when `TrackRecorder::is_stopped()` becomes true (HLS/unknown/`OggHeadersMissing`/`InvalidStream`/`TranscoderUnavailable`), the worker sets `shared.active=false` so the producer stops cloning/queueing bytes. It stays inactive across unchanged settings/capabilities (no poll busy-loop) and reactivates only when a setting/capability change builds a fresh recorder. Unit test with capacity-1 queue proves no post-stop queueing/poisoning and that the tap active gate/queue/failed state stays stopped while listener audio and listening-history events continue normally.
- **Zero-audio metric fix:** worker tracks `received_audio`; channel close/abort before any delivered audio drops the recorder without emitting session-level `interrupted`, and session-level `interrupted` without active/started slots is suppressed. Unit tests verify zero-audio close emits no `recording_discarded_total` series while normal active channel-close and `SessionEnd{interrupted:true}` each discard the active bridge slot once with metric `interrupted`. Listening tracker tests verify `finish(ServerInterrupted)` and Drop both send `SessionEnd{interrupted:true}` to the tap.
- **Coverage/modularity:** added commit timeout (`CommitMode::NoAck`), mid-track empty title `invalid_title`, start failures `bridge_offline`/`recording_disabled`/`too_many_recordings`, poll `record_tracks_enabled` store error and hang/timeout discards, server-interrupt/channel-close cleanup, exact passthrough chunk slice equality with clean synthetic audio without ICY (frame-aligned), and deterministic event/metric waits replacing fixed sleeps on positive/error paths in `toggles.rs`/`ogg.rs`/`passthrough.rs`/`privacy.rs` (remaining bounded settle pauses only in negative no-event tests in `basics.rs`). Split `failures.rs` + `store_failures.rs` and worker lifecycle into `worker.rs` + `lifecycle.rs`; all new/modified tap and test modules are <400 lines; removed dead helpers/`allow(dead_code)` traces and used driver modes; added worker comments and fixed `recoding` typo.
- **Files/checks (alex-center):** `src/http/recording_tap/{types,service,worker,lifecycle,finalize,telemetry,tests}.rs`, `recording_tap.rs`; `src/http/relay/listening.rs` + tests; `src/http/ha_bridge.rs`/`registry.rs` test-only stub registration seam; `tests/relay_recording_api{,/common,fake,ws,driver,fixtures,stores,basics,passthrough,ogg,toggles,failures,store_failures,orchestration,poll_errors,privacy}.rs`; `docs/{home-assistant-bridge,status,tasks}.md`. `cargo fmt --check` clean; strict `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green (451 lib unit tests incl. 6 tap unit + 1 new listening tap test; 35 `relay_recording_api` integration tests, repeated 8x without failure; existing suites unchanged); disposable `pgvector/pgvector:pg17` `127.0.0.1:55432` trust-auth `rockserver_test` with `TEST_DATABASE_URL` + `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1`: `postgres_integration --ignored --test-threads=1` 41/41 passed and container removed; `git diff --check` clean Windows/`alex-center`. No commit/push/deploy; no HTTP/OpenAPI/Python/migrations/deps; roadmap untouched.
- **Remaining limitations:** settings/capability changes are observed within the bounded poll interval (default ~2 s); capability flip rebuilds the recorder and conservatively discards the active track; a terminally stopped recorder stays inactive for that setting/capability; metadata insert timeout ties to `settings_read` (2 s default); queue overflow stops tap for the rest of the session; Steps 6-9 remain future.

## Track recording Step 5: relay tap and server-side recording orchestration - 2026-12-25 (historical; superseded by review-fixes entries above)

- **Implemented (uncommitted):** `src/http/recording_tap.rs` facade plus `src/http/recording_tap/{types,service,worker,finalize,telemetry,tests}.rs`; relay tap hook in `src/http/relay.rs`/`src/http/relay/listening.rs`; wiring in `src/http/state.rs`, `src/http/endpoints.rs`, `src/http/endpoints/builder.rs` and `src/http/ha_bridge/registry.rs` (timeout accessor for the tap); five bounded recording metrics in `src/metrics/{definitions,mod}.rs`. New modules are under 400 lines (largest `worker.rs` 354; existing `builder.rs` 482 <500); no new dependencies, HTTP/OpenAPI, Python, audio-parser, migration, production or HA changes.
- **Tap:** only authenticated relay connections with verified `ListenerIdentity.user_id` get a tap when both bridge and recording stores are configured; otherwise service is a no-op and relay behavior is unchanged. Producer is lock-free/bounded: clean audio chunks and metadata events (including empty/invalid title and stale expiry/session end) go through `try_send` into a 128-event queue; no await/parse/disk on audio path. Overflow/closed channel poisons the tap, aborts the current recording as `buffer_overflow`/cleanup and never affects listener audio or listening-history events.
- **Orchestration/settings:** a per-session worker confirms `record_tracks_enabled` + online bridge before creating `TrackRecorder`; initial online enabled sessions see the stream from its first byte (Ogg header cache works including `Vorbis`/`Opus`). A bounded settings poll (default 2 s, test override `with_recording_settings_poll_interval`) handles mid-session toggles: disable aborts active tracks with `interrupted` and stops new ones; enable starts from the next full composition (first title baseline), and Ogg without start headers yields `ogg_headers_missing`/skip; no bridge online avoids store polling and disabled sessions drop raw events without parsing. Recorder capability follows `active_capabilities().ogg_transcode`; every `Start` uses `RecordingBridgeHub::start_recording_verified`; failures mark the id rejected (later chunks/finish/discard ignored) and never send `recording.start`/write rows for missing capability/disabled/offline/too-many/etc.
- **Finalization:** chunks use `BridgeRecording::send_chunk`; `Finish` sends `source_duration_ms` with passthrough expected size/sha or transcode nulls, waits `ready`+`commit` (hub timeouts), then inserts `NewTrackRecording` with actual ready values, deterministic `parse_artist_title` split, and owner/station/mode/codec/format/bitrate/time/path (`started_at` from start, `ended_at` from finish; passthrough duration source, ogg duration from ready). Any bridge/transport/timeout/bad-ready/remote-error or store failure cleans up/discards and writes no row; store failures log/metric only, no panic; remote error codes are kept in bounded metrics/logs. User/server cleanup drops active handles (Drop discards) and has no detached finalization tasks.
- **Metrics:** `recording_started_total{storage_mode}`, `recording_finalized_total{storage_mode}`, `recording_discarded_total{reason}`, `recording_bytes_total{storage_mode}`, `recording_errors_total{stage,reason,remote_code}`; all labels are bounded enums/protocol-validated codes with no station/title/owner/url/path/secret labels. Docs: `docs/home-assistant-bridge.md` updated with actual Step 5 tap behavior; roadmap untouched; `docs/status.md`/`docs/tasks.md` updated.
- **Tests (alex-center, `/home/alex/rockserver`):** new deterministic offline suite `tests/relay_recording_api` (25 integration tests across `common/fake/ws/driver/fixtures/basics/passthrough/ogg/toggles/failures/privacy.rs`): disabled/offline/no-capability/foreign owner/no-ICY/empty-title, first-title baseline/repeat/title-change passthrough MP3+AAC row/sha/duration/expected fields, short track `too_short`, stale `title_stale`, upstream EOF/lifetime/disconnect cleanup, ready timeout/slow bridge audio continuity, bridge disconnect mid-track, RemoteError/bad-ready/store insert error, OGG/Opus `ogg_transcode` ready values, missing capability `transcoder_unavailable`, mid-session enable OGG `ogg_headers_missing`, mid-session enable MP3 next-track and disable discard/stop, concurrent sessions, reconnect, log privacy + bounded metric label guard; 3 tap producer unit tests. `cargo fmt --check` clean; `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green (447 lib unit tests; 25 relay_recording_api; existing relay-listening/HA-bridge/OpenAPI/voice suites unchanged and green); disposable `pgvector/pgvector:pg17` on `127.0.0.1:55432` trust-auth DB `rockserver_test` with `TEST_DATABASE_URL` and `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1` passed gated `postgres_integration` 41/41 and container removed; `git diff --check` clean on Windows and `alex-center`.
- **Known limitations/next (historical; superseded by the review-fixes entry above):** settings changes are observed within the bounded poll interval (default ~2 s) or at verified start; the review-fixes entry adds live capability-change recorder rebuilds, bounded metadata insert timeout, terminal-stop tap deactivation, and zero-audio metric suppression. Browser recordings/settings HTTP API + OpenAPI (Step 7), HA Python `rockserver_bridge` v2/ffmpeg (Step 6), web cabinet (Step 8), docs/rollout checklist (Step 9) remain future; no commit/push/deploy.

## Track recording Step 4 second review fixes - 2026-12-25

- **Close priority over queued outbound frames:** the bridge WebSocket loop now uses `tokio::select! { biased; }` with the close/replacement signal branch first and a `closing_signal` `try_recv`/disconnect re-check immediately before every outbound write. After revoke, replacement or stale-generation removal, buffered `recording.start`/binary chunks/`finish`/`commit`/`discard` frames are no longer sent; the old client receives 1008 `stale_session` as its first/only frame. New deterministic integration test fills the queue synchronously and revokes before yielding; repeated 5x green.
- **Verified-start transient failures:** `start_recording_verified` distinguishes confirmed stale epoch `Ok(Ok(false))` (removes only that exact registry generation, returns `bridge_offline`) from heartbeat timeout/`Err`, and treats `record_tracks_enabled` timeout/`Err` the same as heartbeat unknown: returns `bridge_offline` fail-closed **without** unregistering the live bridge, closing its socket or failing pending recordings; only `Ok(Ok(false))` from `record_tracks_enabled` returns `recording_disabled`. New tests simulate heartbeat error and hang on a live bridge and verify the socket/registration survive and subsequent verified starts work.
- **TOCTOU fix:** start insertion now goes through `start_recording_for_identity(expected_identity, user_id, spec)`, which checks the expected `BridgeIdentity`, capability/limits, inserts pending state and calls `try_send(recording.start)` under one registry lock. `start_recording_verified` passes the verified generation; a replacement generation never receives a start validated for the old one. Unit test covers mismatched generation rejection with no queued frame on the replacement and a matching-generation start.
- **Docs/facts:** `docs/home-assistant-bridge.md` now states the Step 5 relay-tap epoch/store check as a requirement for the future tap (not current behavior), documents transient verified-start errors leaving the bridge live, close priority, and the TOCTOU-safe start. No new error names were added: transient verification failures use existing `bridge_offline`; `recording_disabled` remains from the previous review. Limits are unchanged (`source_duration_ms` 20 s..24 h, byte sizes 1..=1 GiB, ready duration 1 ms..24 h with transcode >=20 s, code/reason `[a-z0-9_-]{1,64}`, queue 128, pending 8, timeouts 10/10/2 s plus 10 s `outbound_send`).
- **Tests/checks (alex-center):** 444 lib unit tests; 45 `ha_bridge_protocol_api` integration tests (new `priority::revoke_closes_before_any_queued_recording_frames_are_sent` and `verified::verified_start_keeps_live_bridge_on_heartbeat_error_and_timeout`); gated PostgreSQL 41 tests rerun after final changes. `cargo fmt --check` clean; `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green; disposable `pgvector/pgvector:pg17` on `127.0.0.1:55432` trust-auth DB `rockserver_test` with `TEST_DATABASE_URL` and `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1` (`--ignored --test-threads=1`) passed 41/41 and was removed; `git diff --check` clean on Windows and `alex-center`; docs synced. Roadmap untouched; no HTTP/OpenAPI, relay, Python, audio or migration changes; no commit/push/deploy.
- **Remaining:** Step 5 relay tap/orchestration and the browser settings-push endpoint remain future steps; out-of-process CLI revoke/rotation still has the heartbeat detection window (mitigated by `start_recording_verified`); transport still does not decode audio.

## Track recording Step 4 review fixes - 2026-12-25

- **Heartbeat capability/status (v2):** `integration.heartbeat` now accepts an optional presence-aware `recording_capabilities` array for v2. Omission preserves current capabilities; a present valid array updates the exact active registry generation for future `recording.start` checks; `null`, duplicates/unknown/overlong tokens or wrong shapes are rejected (1008 `invalid_sequence_or_payload`; JSON shape/unknown fields 1007 `invalid_message`). Replies remain `{"type":"integration.heartbeat","revision":N}`. V1 heartbeat and hello are presence-aware: v1 rejects `recording_capabilities` whenever present (including `null`/`[]`), and v2 hello requires an array (not `null`/absent).
- **Sticky remote errors:** `recording.error` stores the validated bounded code in a per-recording failure cell shared with the handle; later `send_chunk`, `finish`, `wait_ready`, and `commit` return `RemoteError { code }`/`remote_code()` instead of `disconnected` (including errors during streaming, between ready and commit, and after commit was sent). The slot/channel is cleaned once, no commit is queued after a stored error, no discard is emitted for bridge-reported failures, and unknown/late errors after commit are ignored.
- **Lifecycle/wait_ready state machine:** `recording.ready` before server `finish` is a `protocol_error` (slot failed, one `recording.discard` reason `protocol_error`, no second Drop discard, later `finish`/`wait_ready` return `ProtocolError` instead of `InvalidState`). `wait_ready` before `finish` returns `InvalidState` immediately without waiting for the timeout or discarding the streaming slot; repeated `wait_ready` after a validated report returns the cached `RecordingReady` immediately without timeout/discard; `commit` requires a validated ready report.
- **CLI/browser revocation window and verified start:** browser `provision`/`update_selection`/`revoke` close the active v2 bridge immediately (gated PostgreSQL raw-WebSocket test covers all three HTTP routes and close 1008 `stale_session`). Out-of-process `ha_bridge_admin rotate/revoke` closes on the next heartbeat/ingest (documented, up to ~30 s). Added `RecordingBridgeHub::start_recording_verified(bridge_store, recording_store, user_id, spec)` which re-checks the exact active epoch via `BridgeStore::heartbeat` and `RecordingStore::record_tracks_enabled` under the bounded timeout, returns `bridge_offline` (removing only that stale generation) or new `recording_disabled` without disconnecting, and refuses to start; Step 5 tap must call it (or equivalent) before every start.
- **Bounds, observability and modularity:** documented/verified limits remain `source_duration_ms` 20 s..24 h, `byte_size`/`expected_byte_size` 1..=1 GiB, report `duration_ms` 1 ms..24 h (transcode >= 20 s, passthrough exact source), `code`/`reason` `[a-z0-9_-]{1,64}`, outbound queue 128 frames, 8 pending recordings, waits 10 s ready/10 s commit/2 s settings read, and configurable 10 s `outbound_send` in `RecordingBridgeTimeouts` (defaults unit-tested). `connection.rs` split into a loop plus `handlers.rs` with registration/epoch/replacement comments; the new/split Step 4 source and test modules are under 400 lines (largest is `tests/ha_bridge_protocol_api/handshake.rs` at 372; modified pre-existing `src/http/endpoints.rs` 437 and `src/http/endpoints/builder.rs` 453 remain above 400 but below the 500-line hard ceiling). `privacy.rs` now requires the capturing subscriber to install (`expect`) and asserts non-empty logs before checking forbidden markers.
- **Tests (alex-center):** 443 lib unit tests (new protocol boundary/code/timeout tests and finish-bounds tests) and 43 `ha_bridge_protocol_api` integration tests (new heartbeat v2/v1 cases, sticky remote error scenarios, recording state-machine tests, verified-start disabled/revoked/stale-epoch cases, boundary tests for 64/65-byte tokens and min/max sizes/durations, real-socket 128-frame queue fill and slow-client outbound-write-timeout unregister), plus 41 gated PostgreSQL tests (new `ha_bridge::browser_close::browser_ha_mutations_close_active_v2_bridge_immediately`). `cargo fmt --check` clean; `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green; disposable `pgvector/pgvector:pg17` on `127.0.0.1:55432` (`TEST_DATABASE_URL=postgres://postgres@127.0.0.1:55432/rockserver_test`, `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1`, `--ignored --test-threads=1`) passed 41/41 and was removed; `git diff --check` clean on Windows and `alex-center`. Docs updated (`docs/home-assistant-bridge.md`, `docs/status.md`, `docs/tasks.md`); roadmap left for the owner; no HTTP/OpenAPI, relay-tap, Python, audio-parser or migration changes.
- **Remaining limitations:** Step 5 relay tap/orchestration and browser endpoint wiring of `push_settings` remain future steps; CLI revoke/rotation detection still has the heartbeat window (defended by `start_recording_verified`); transport still does not parse audio bytes; heartbeat capability updates apply to the live server registry only after a valid v2 heartbeat.

## Track recording Step 4: HA bridge protocol v2, online registry and recording transport - 2026-12-25

- **Implemented (uncommitted):** split `src/http/ha_bridge.rs` into a thin facade and bounded modules `src/http/ha_bridge/{connection,io,protocol,registry,recording_transport,session,types}.rs` (all under 400 lines; existing `manage.rs`/`read.rs` kept). Server accepts v1 unchanged (same welcome, sensor/weather/snapshot/heartbeat, no recording registry) and v2 hello with strict bounded `recording_capabilities` (unique `passthrough`/`ogg_transcode`, empty allowed, duplicates/unknown/extra fields/versions rejected). v2 welcome keeps v1 fields and adds `capabilities: ["recordings"]` plus `recording_enabled` read from `RecordingStore` with a bounded timeout (missing/error/timeout -> false). `record_tracks` stays disabled by default; reconnects see the current stored value.
- **Registry/transport API:** `RecordingBridgeHub` (re-exported from `rockserver::http` with `RecordingStartSpec`, `RecordingReady`, `RecordingBridgeError`, `RecordingBridgeTimeouts`, `RecordingCapabilities`, `BridgeRecording`) is a process-local owner-keyed registry (unique integration identity + epoch + connection id) wired into `AppState.recording_bridge` and `RouterBuilder::with_recording_bridge`. It enforces a bounded 128-frame outbound queue, at most 8 pending recordings per bridge, 10 s ready/commit waits and 2 s settings read (configurable for tests), non-blocking `try_send` with abort on `queue_full`, and exposes `start_recording` -> `BridgeRecording::{send_chunk, finish, wait_ready, commit, discard}` for multiple interleaved recordings plus `push_settings`, `disconnect_owner`, `is_online`, `active_capabilities`. Replacement/revocation/rotation/selection updates close old bridges with 1008 `stale_session` and fail pending waiters with `disconnected`; disconnect/transport errors/stale epochs unregister and drop pending states. Existing `MAX_FRAMES_PER_MINUTE` text limit and strict frame parsing remain.
- **Wire frames:** server->bridge `recording.start` (validated safe path, mode/codec/format compatibility, MIME, bitrate, RFC 3339 `started_at`; paired with `RecordingStartSpec::from(&RecordingStart)` without raw titles), binary chunks `[version=1][recording_id 16 bytes][seq u32 big-endian][payload 1..=16 KiB]` with per-recording seq from 0, `recording.finish` (`source_duration_ms` 20 s..24 h; passthrough requires bounded `expected_byte_size`/64-hex `expected_sha256`, `ogg_transcode` sends both null), `recording.commit`, `recording.discard` (`recording_id`, bounded `reason [a-z0-9_-]{1,64}` only for started recordings) and `recording.settings`. Bridge->server `recording.ready` (bounded size/duration/64-hex sha; exact passthrough match vs expected size/sha/source duration; `ogg_transcode` duration >= 20 s; mismatch aborts with discard `bad_ready`), `recording.committed`, and `recording.error` (bounded code, fails only matching pending recording). Unknown/obsolete ids and duplicate lifecycle frames are ignored safely; malformed JSON/unknown type 1007, invalid values/state 1008, inbound binary 1003, oversized text 1009. No new logs with titles/paths/payloads/credentials.
- **Tests:** 3 new unit tests in `src/http/ha_bridge/tests_hub.rs` (bounded queue full on chunks/start/settings, replacement/stale dispatch isolation, ready timeout discard without a socket loop); 26 new integration tests under `tests/ha_bridge_protocol_api/` split into `common/fake/ws/handshake/ownership/recordings/recordings_errors/recordings_validation/lifecycle/malformed/privacy.rs` with a raw masked WebSocket client: v1 compatibility, v2 welcome/enabled/error/timeout/missing store, hello validation, settings push/reconnect, owner-scoped registry, passthrough MP3/AAC and ogg_transcode happy paths, parallel interleaved recordings, bridge errors/unknown/duplicate frames, bad-ready and start/finish/limit/capability validation, explicit discard/drop cleanup, replacement/revoke/epoch/disconnect/timeout cleanup, malformed frames/oversize/binary close codes, and a capturing-subscriber log privacy guard (raw title marker never sent or logged; paths/payloads/sha/token/error code absent from logs). Existing HA bridge/sensor and OpenAPI tests unchanged.
- **Checks (alex-center, `/home/alex/rockserver`):** `cargo fmt --check` clean; `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green (439 lib tests + all binary/integration suites incl. 26 `ha_bridge_protocol_api`; 40 gated PostgreSQL ignored); disposable `pgvector/pgvector:pg17` on `127.0.0.1:55432` trust-auth database `rockserver_test` with `TEST_DATABASE_URL` and `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1`: `cargo test --test postgres_integration -- --ignored --test-threads=1` passed 40/40; container removed afterwards. `git diff --check` clean on Windows and `alex-center`. No commit/push/deploy; `api/openapi.yaml`, roadmap, `Cargo.toml`, Python component and relay were not changed.
- **Known limitations/next step:** relay tap orchestration, `RecordTracks` browser HTTP API/OpenAPI, Web UI and Python bridge v2 implementation remain Steps 5–8; transport does not parse/validate audio bytes or perform Ogg repacking (handled by Step 3 recorder and bridge); heartbeat frame schema remains unchanged from v1; the hub registry is process-local and intentionally resets on process restart.

## Track recording Step 3 follow-up review fixes - 2026-12-25

- **OpusHead/OpusTags RFC 7845:** `OpusInfo::parse` now accepts mapping values `< stream_count + coupled_count` or the special `255` silence marker, enforces `stream_count + coupled_count <= 255`, requires 1–8 channels for family 1, keeps family 0 exact 19 bytes/1–2 channels, and validates exact `21 + channels` length and bounds for other nonzero families (Rustdoc documents the accepted families). `validate_opus_tags` validates only magic/UTF-8 vendor/comment structure and bounds; trailing data after the comment list (zero padding or other binary data) is permitted per RFC 7845 §5.2 and no longer rejected.
- **Header-page granules:** `build_header_pages` keeps `granule = 0` on `OpusHead`/BOS and all Vorbis header pages; when an `OpusTags` packet is split over multiple pages, non-final continuation pages have `granule = -1` (`0xFFFFFFFFFFFFFFFF`) and the page completing `OpusTags` has `granule = 0`. Tests cover a >65 KiB `OpusTags` continuation followed by valid audio pages (sequence/CRC/BOS/EOS/granule checks).
- **Detecting finish with Ogg-like buffer:** added `looks_like_ogg` (finds an `OggS` position only when `inspect_page` accepts a valid or incomplete Ogg header) and `finish()` in the Detecting phase now recognizes Ogg with leading garbage/incomplete pages; with `ogg_transcode=false` it emits `Discard(None, TranscoderUnavailable)` without `Start`/bytes, while with capability enabled malformed Ogg returns `InvalidStream` and non-Ogg garbage stays `UnsupportedFormat` (tested with `b"xxOggS\x00\x00"`, plain garbage, and non-Ogg buffers containing the `OggS` substring such as `b"not an OggS stream"` for both capability values).
- **Tests/checks (alex-center):** 68 recording-scoped tests (436 lib tests total). `cargo fmt --check` clean; `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green (436 lib + all suites; 40 gated PostgreSQL ignored); `git diff --check` clean on Windows and `alex-center`. Remaining limitations unchanged: Opus TOC code 2/3 explicit `UnsupportedOpusPacket`, HE-AAC structurally unverified, one-page EOS holdback, relay/HTTP/DB/HA integration in Steps 4–5.

## Track recording Step 3 review fixes - 2026-12-25

- **Ogg writer/parser bounds and validation:** Vorbis identification now requires exactly 30 bytes and sample rates in `1_000..=192_000` (generous broadcast range; bounds flush arithmetic and per-track memory) plus valid channels/blocksize exponents/framing. `OggTrackWriter::new` clamps `flush_ms` to `10..=1000` (default `250`), caps `flush_samples`, and rejects additions with `AudioError::BufferOverflow` before exceeding `256 KiB` buffered bytes or `512` packets across pending+held pages (checked arithmetic). `OpusTags` validates RFC 7845 vendor/comments UTF-8/lengths (min 16 bytes; trailing padding/data permitted per §5.2); `VorbisComment` validates type/UTF-8 vendor/comments/lengths/framing bit; `OpusHead` requires exact 19-byte family-0 with 1-2 channels and validates multichannel stream/coupled/mapping bounds (follow-up below refines mapping/255/family-1 rules); `build_header_pages` enforces the first `Vorbis ID`/`OpusHead` packet fits one BOS page (no continuation, 255-segment/page limits, max 64 KiB header cache), splits comment/setup/OpusTags with consecutive sequence (Vorbis header granule `0`; Opus non-final continuation `-1`, completing page `0` per follow-up), and rejects oversized/invalid headers. Zero-segment source pages are accepted; pages after source EOS are rejected as `InvalidStream`.
- **Timestamp/path safety and contract updates:** `build_recording_relative_path` is now `Result<String, RecordingError>` using `checked_to_offset(UTC)` + RFC 3339 representability check (no panic on extreme dates/offsets) and embeds the full 32-hex UUID instead of an 8-hex fragment (collision-safe for differing high bits). `TrackRecorder` validates title-event timestamps and discards with new `DiscardReason::InvalidTimestamp` (`as_str() = "invalid_timestamp"`) without panic or `Start`; invalid-timestamp events reset baseline state. `Discard.recording_id` is `Some(id)` only when `Start` was already emitted; never-started/zero-frame slots and session-level skips emit `None`. `RecordingFinish.duration_ms` remains `Some(source_duration_ms)` for passthrough and `None` for `ogg_transcode` (documented that Step 4 must not serialize it separately for transcode). ADTS `profile` Rustdoc corrected to object type (`1=Main, 2=AAC-LC, 3=SSR, 4=LTP`).
- **Stream compatibility and capability priority:** `Mp3FrameParser` enforces constant MPEG version/layer/sample rate (VBR bitrate and padding changes still allowed); `AdtsFrameParser` enforces constant profile/sample-rate index/channel configuration; any midstream change returns `InvalidStream` and discards the active track. Ogg capability is now checked before all Ogg sniff outcomes (`Detected`, `OggHeadersMissing`, Ogg `Invalid`): with `ogg_transcode=false` the recorder always emits `TranscoderUnavailable` without `Start`/chunks. Hot-path copies/drains in frame/packet assembly were intentionally left unchanged (bounded and small; no architecture rewrite).
- **Tests (alex-center):** added coverage for extreme offsets/timestamps in paths/recorder, malformed huge Vorbis rate, header/comment/Opus tags/OpusHead validation, first-packet BOS/continuation header splitting and 64 KiB cache, writer flush default/clamp and pending byte/packet overflow, MP3 layer/version and ADTS profile/channel/rate midstream changes, `ogg_transcode=false` + `OggHeadersMissing`/corrupt Ogg, source EOS midtrack/zero-segment page, and random/truncated no-panic fuzz through `OggDemuxer` and `TrackRecorder` (66 recording-scoped tests at that step, 434 lib tests total). Checks: `cargo fmt --check` clean; `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green (434 lib + all suites; 40 gated PostgreSQL ignored); `git diff --check` clean on Windows and `alex-center`. Temporary `recording_probe` (removed) re-ran synthetic `/tmp/spike/streams`: MP3/AAC/Vorbis/Opus outputs decode with `ffmpeg -v error -i ... -f null -` rc 0, `ffprobe` reports matching codecs/rates and durations, Ogg outputs transcode to MP3 192 kbps rc 0 (durations consistent within ~0.03 s LAME padding).
- **Status:** review fixes implemented/verified, uncommitted; limitations unchanged (Opus TOC code 2/3 explicit `UnsupportedOpusPacket`, HE-AAC structural-only unverified, one-page EOS holdback, relay/HTTP/DB/HA integration in Steps 4–5).

## Track recording Step 3: audio pipeline and composition lifecycle - 2026-12-25

- **Implemented (uncommitted):** `src/recording/audio.rs` facade plus bounded, panic-free, no-new-dependency modules under `src/recording/audio/`: `sniff.rs` (MP3/AAC-ADTS two-frame chains, Ogg Vorbis/Opus header pages, HLS/known-container/garbage rejection, mid-stream Ogg header-missing detection), `mp3.rs` (MPEG1/2/2.5 Layer I/II/III headers, padding, CBR/VBR, spf, streaming cutter), `adts.rs` (12-bit sync, layer=0, 7/9-byte header, frame length, sample-rate/profile, 1024*(rdb+1) samples, streaming cutter), and `ogg/` (`page.rs` CRC32 0x04c11db7 + lacing/page parser/writer, `vorbis.rs` full identification/setup parser port with checked bit reads, `opus.rs` OpusHead/OpusTags and RFC 6716 TOC code 0/1 durations, `demux.rs` serial/sequence/CRC/continuation validation with bounded header cache and packet assembly across pages, `writer.rs` standalone Ogg O3 repacketization with fresh header pages, relative granule incl. Opus pre-skip, worker continuation/lacing, bounded 250 ms flush and EOS only on normal finish). `src/recording/paths.rs` builds validated ASCII-slug relative paths (`recordings/<station>/<UTC timestamp>-<title>-<full UUID>.mp3|.aac`; see review-fix entry for current fallible API). `src/recording/recorder.rs` + `recorder/{types,session,pipeline}.rs` implement `TrackRecorder` with injected ids/times, baseline-first-title rule, repeat-no-cut, boundary routing by frame/packet start offset (crossing frame/packet closes in old track, no loss/duplication), invalid-title reset/discard, stale/finish/abort discards, 20 s default threshold, passthrough chunk/sha256/size/duration/average-bitrate, Ogg sequential event ordering, `<16 KiB` chunks, bounded sniff/header/packet/title/track buffers, and no title/path logging.
- **Public contract:** `RecorderConfig::new(station_id, ogg_transcode)` (+ deterministic id generator, Ogg flush interval 10..1000 ms default 250, min-duration override default `MIN_RECORDING_DURATION_MS`) and `TrackRecorder::{new,handle_audio,handle_title,handle_title_expired,finish,abort,stream_offset,is_stopped}`. Events `RecordingEvent::Start(RecordingStart)`, `Chunk{recording_id,bytes}`, `Finish(RecordingFinish)`, `Discard{recording_id: Option<Uuid>, reason: DiscardReason}`; `DiscardReason::{TooShort,TitleStale,SessionEnded,Interrupted,InvalidTitle,InvalidTimestamp,UnsupportedFormat,InvalidStream,TranscoderUnavailable,OggHeadersMissing,UnsupportedOpusPacket,BufferOverflow}` with bounded `as_str()`. `Start` carries id/title/mode/source_codec/output_format/bitrate/path/started_at; passthrough `Finish` carries `duration_ms`/`expected_byte_size`/`expected_sha256`/average bitrate, `ogg_transcode` sets those `None`, `source_duration_ms` and `bitrate_bps=192000`; `Discard.recording_id=Some(id)` only after `Start`; never-started/zero-frame slots and stream-level skips emit `None` (see review-fix entry). Ogg/Opus requires `ogg_transcode=true` else `TranscoderUnavailable` without start/bytes. Opus TOC code 2/3 explicitly discards `UnsupportedOpusPacket` (plan-permitted); code 0/1 implemented.
- **Tests/fixtures:** 39 new lib tests (51 recording-scoped tests total) in `src/recording/audio/{tests,ogg_tests,writer_tests}.rs`, `src/recording/{paths_tests,recorder_tests,recorder_stream_tests,ogg_recorder_tests,ogg_recorder_edge_tests}.rs`: MP3 CBR/VBR/mid-stream resync/corruption, AAC-ADTS 44.1/48, CRC/rejection, Vorbis setup/blocksizes, Opus TOC/pre-skip/unsupported code, boundaries in arbitrary bytes/mid-frame/mid-packet, two title changes before frame completion, repeats/invalid/stale/finish/abort/short/default 20 s threshold, missing headers/capability/setup errors/CRC/sequence/truncation/limits/no-EOS-on-discard, chunk bounds, sha256/size/duration/bitrate agreement, path traversal/control/Unicode/long/empty cases and random/truncated no-panic checks. Compact synthetic header fixtures `tests/fixtures/recording/{vorbis_headers.ogg,opus_headers.ogg}` (4306/136 bytes, from `/tmp/spike/streams` synthetic sine streams; provenance in `README.md`).
- **Checks (alex-center, `/home/alex/rockserver`):** `cargo fmt --check` clean; `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green (419 lib tests + all binary/integration suites; 40 gated PostgreSQL ignored; migrations/storage unchanged so gated PG not run); `git diff --check` clean on Windows and `alex-center`. Temporary uncommitted example `recording_probe` was built/run on synthetic `/tmp/spike/streams` and removed: output MP3 34.377 s/128 kbps, AAC 33.70 s/44.1 kHz, Vorbis 44.1/48 kHz 36.15/25.26 s, Opus 48 kHz 10.43/11.65 s all decoded by `ffmpeg -v error -i ... -f null -` with rc 0; `ffprobe` reported matching codecs/sample rates, and Ogg outputs transcoded by host ffmpeg to MP3 192 kbps rc=0 (durations +0.02..0.03 s LAME padding).
- **Known limitations/next step:** HE-AAC is structurally accepted as ADTS (samples counted from raw-data-block field) but no HE-AAC stream was verified; Opus code 2/3 streams are skipped with a discard reason; Ogg output holds one completed audio page to attach EOS on the final page (headers emit immediately; page interval default 250 ms); relay/HTTP/DB/HA integration is still Steps 4-5. Note for plan/contracts: `recording.finish` for passthrough can use `duration_ms = source_duration_ms`, and `DiscardReason::InvalidTitle`/`Option<Uuid>` discard ids are the concrete Step 3 contract.

## Track recording Step 2 review fixes - 2026-12-25

- **Fake account semantics:** `InMemoryRecordingStore` now models synthetic account lifecycle via `create_user`, production-like soft delete `delete_account` (status deleted, rows retained), and hard-delete cascade `delete_user`; settings reads/updates and inserts require an active account, while owner-scoped lists mirror SQL by keeping soft-deleted accounts' existing rows readable until hard deletion/purge. Provisioning requires an active account and resets the opt-in. Added unit coverage for soft-deleted and unknown accounts.
- **Title/timestamp validation:** `validate_raw_title` now rejects all control characters (including NUL/newlines), with matching migration CHECK `raw_title !~ '[[:cntrl:]]'` and unit/PostgreSQL coverage. Domain timestamp validation now requires RFC 3339-formattable `started_at`/`ended_at`, eliminating the `expect` panic from `PostgresRecordingStore::insert_recording` (`rfc3339` returns a validation error); unit/gated tests cover extreme `Date::MIN` timestamps without panic.
- **Shared provision semantics:** `src/bin/ha_bridge_admin.rs` `provision` now delegates to `PostgresHaBridgeStore::provision` instead of duplicating SQL, so both paths reset `record_tracks = false`, `last_ingest_at = NULL`, epoch/state, and clear cached HA states identically. Gated tests add null `artist`/`title` round-trip, production `PostgresAccountStore::delete_account` soft-delete behavior, and `ha_bridge_admin provision` reset/credential-replacement through the real binary. The contract index `(user_id, started_at DESC, id DESC)` remains the only added index; separate domain constants mirroring listening limits are kept to avoid cross-domain coupling until shared contracts justify consolidation.
- **Checks (alex-center, `/home/alex/rockserver`):** `cargo fmt --check` clean; `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green (380 lib unit tests + binary/integration suites; 40 gated PostgreSQL ignored by default). Disposable `pgvector/pgvector:pg17` on `127.0.0.1:55432`, DB `rockserver_test`, `TEST_DATABASE_URL=postgres://postgres@127.0.0.1:55432/rockserver_test`, `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1`: `cargo test --test postgres_integration -- --ignored --test-threads=1` passed 40/40, container removed. `git diff --check` clean on Windows and `alex-center`. Roadmap contracts updated consistently (`raw_title` control/NUL CHECK, active/revoked/soft-deleted account semantics, CLI `ha_bridge_admin provision` delegation).

## Track recording Step 2 follow-up: validation module split and docs cleanup - 2026-12-25

- **Validation split:** extracted recording limits, field validators, and RFC 3339 timestamp validation into `src/recording/validation.rs`, re-exported through `src/recording.rs` so the public API, error fields, and behavior are unchanged; `src/recording/domain.rs` now holds only models and the storage contract, and every recording source/test file is under 400 lines.
- **Docs cleanup:** removed stale roadmap-contract notes from `docs/status.md`/`docs/tasks.md`; entries now reflect that `docs/roadmap/ha-track-recording.md` already documents the raw-title control/NUL CHECK, active/revoked/soft-deleted account semantics, and CLI provision delegation, and list it among the review-fix files.
- **Checks (alex-center):** `cargo fmt --check` clean; `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green (380 lib + all suites; 40 gated PostgreSQL ignored by default); disposable `pgvector/pgvector:pg17` on `127.0.0.1:55432` with `TEST_DATABASE_URL=postgres://postgres@127.0.0.1:55432/rockserver_test` and `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1`: `cargo test --test postgres_integration -- --ignored --test-threads=1` passed 40/40, container removed; `git diff --check` clean on Windows and `alex-center`; docs synced.

## Track recording Step 2: migration, domain, settings, and recording store - 2026-12-25

- **Implemented (uncommitted):** migration `migrations/0033_add_track_recordings.sql` adds `home_assistant_integrations.record_tracks boolean NOT NULL DEFAULT false` and `track_recordings` with owner FK cascade, station/title metadata, `storage_mode`/`source_codec`/`output_format`/`bitrate_bps`, started/ended time, duration, byte size, 32-byte SHA-256, safe relative path, and CHECKs for format compatibility (passthrough MP3/AAC matching output format; `ogg_transcode` Vorbis/Opus → MP3 192000 bps), positive values, `ended_at >= started_at`, 1..512 raw title/relative path, no control characters, and output-format extension; index `track_recordings_user_started_idx (user_id, started_at DESC, id DESC)`. New facade `src/recording.rs` with `src/recording/{domain,in_memory,tests,read_tests}.rs`: enums `StorageMode`/`SourceCodec`/`OutputFormat`, `NewTrackRecording`/`TrackRecording`/`TrackRecordingListItem`, opaque `RecordingError`, `RecordingStore` (`record_tracks_enabled`, `set_record_tracks_enabled`, `insert_recording`, `list_recordings_for_user`), constants (`MIN_RECORDING_DURATION_MS = 20_000`, OGG transcode bitrate 192000, page limits 20/50/10000), strict validation of bounded metadata, enum/bitrate compatibility, 32-byte sha256, timestamps, and safe relative paths (no absolute/backslash/colon/control/`..`/`.`/empty segments, matching lowercase extension), idempotent duplicate-id insert, owner-scoped sorted/filterable/paginated reads with nullable station names, and deterministic `InMemoryRecordingStore`.
- **Persistence/wiring:** `src/persistence/recording_postgres.rs` (`PostgresRecordingStore`, runtime SQL on the shared account pool, LEFT JOIN catalog station name, active-user guarded insert, active-integration-guarded setting updates, re-exported from `src/persistence/mod.rs`). Setting read returns false and update returns false without writing when the owner has no integration, revoked integration, or inactive/deleted account; bridge `provision` (browser and `ha_bridge_admin` CLI paths) resets `record_tracks = false` on reactivation/re-provisioning while selection updates/rotation preserve the opt-in. `RouterBuilder`/`AppState` carry `Option<Arc<dyn RecordingStore>>`, production `with_postgres_account_stores` derives `PostgresRecordingStore` from the shared pool, and `with_recording_store` injects test stores; `recording` is re-exported from `src/lib.rs`. No HTTP routes, OpenAPI, relay, audio parser, or HA changes.
- **Tests:** 10 new unit tests in `src/recording/` cover all validation fields/enums/bitrate/path traversal/extensions/sha/timestamps, settings without integration/active/revoked/re-provision, opaque failing-store errors, validated idempotent inserts, account-deletion cascade/late-write blocking, owner isolation, sorting/tie-break, station filter, pagination/limits, and nullable station names. New gated PostgreSQL tests under `tests/postgres_integration/recording/` cover migration columns/index/CHECK constraints, settings/revoke/re-provision, stored enum/format round-trip, duplicate id, sorting/filter/paging/owner isolation, deleted/missing catalog station nullable names, and account cascade.
- **Checks (alex-center, `/home/alex/rockserver`):** `cargo fmt --check` clean; `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green (378 lib unit tests + binaries/integration suites incl. 5 listening_read_api, 23 openapi_contract, 12 search_api, 11 relay_listening_api, 9 personal_sync_api; 37 gated PostgreSQL tests ignored in the default run). Disposable `pgvector/pgvector:pg17` on `127.0.0.1:55432` database `rockserver_test` with `TEST_DATABASE_URL=postgres://postgres@127.0.0.1:55432/rockserver_test` and `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1`: `cargo test --test postgres_integration -- --ignored --test-threads=1` passed 37/37; container stopped and removed. `git diff --check` clean on Windows and `alex-center`. No commit/push/deploy.
- **Known limitations:** domain exposes the 20-second minimum constant, but enforcement stays in the Step 3/5 recording state machine; the database only requires `duration_ms > 0`. Track recordings are not yet exposed over HTTP/OpenAPI or written by relay/HA flows; no audio bytes, dedupe/retention, or admin views.

## Track recording: Step 1 accepted, contracts and Steps 2–9 updated - 2026-12-25

- **Decision/plan:** owner accepted hybrid scheme: D passthrough for MP3/AAC-ADTS (`.mp3`/`.aac`, source quality/bitrate, accepted start artifacts), OGG/Opus via O3 (server builds valid standalone Ogg per track, HA bridge transcodes per-track with its ffmpeg to MP3 192 kbps CBR 44.1 kHz stereo; requires probed `ogg_transcode` capability, otherwise skip/discard), HLS/m3u8/unknown/broken skipped. Updated `docs/roadmap/ha-track-recording.md`: goal, requirements, architecture, invariants, migration `0033` fields (`storage_mode`, `source_codec`, `output_format`, `bitrate_bps`, etc.), HA bridge v2 protocol, browser API/status fields, web cabinet format display, and Steps 2–9; Step 1 marked completed/accepted. Added conservative first-track rule: first observed title is a baseline, recording starts at the next StreamTitle change; Ogg headers cached from session start (mid-session enable skips OGG/Opus); Opus TOC code 2/3 must be supported or explicitly discarded.
- **Checks:** documentation-only (no code/deps/migrations/OpenAPI/HA/production changes); `git diff --check` clean; docs to be synced to `alex-center` before Step 2 checks.

## Track recording Step 1 follow-up: OGG/Opus via HA transcode - 2026-12-25

- **Owner decisions recorded:** D passthrough for MP3/AAC (`.mp3`/`.aac`); MP3 bit-reservoir (~40–65 ms) and AAC first-frame (~23 ms) artifacts accepted; OGG Vorbis/Opus supported via ffmpeg on the HA host (not RockServer); HLS/m3u8/unknown/broken streams skipped. Steps 2–9 were subsequently rewritten under the owner-approved hybrid plan (see entry above).
- **Focused spike (alex-center, synthetic only, no `/media` or container-file writes; live HA container tests via stdin/stdout):** chose **O3** — server validates Ogg pages/CRC/lacing/packets, caches Vorbis/Opus header packets, repaginates each ICY track into a standalone packet-level Ogg (Vorbis setup modes+overlap samples; Opus TOC durations, code 0/1), and the HA bridge runs per-track ffmpeg 8.1.2 to MP3 192 kbps CBR 44.1 kHz stereo. **O1** page-level (cached headers + original pages) produces up to ±0.68 s duration errors (1 s pages; naive sequence gaps invalid, renumbered valid but same error). **O2** continuous ffmpeg rejected: no reliable input-byte→MP3-frame mapping, and splitting continuous MP3 loses bit reservoir (first frame RMS 0 vs 2825, second 2244 vs 2837, ~52 ms artifact). O3 measured on ICY-interleaved Vorbis 64/128k and Opus 64k tracks: MP3 duration deviation +0.007…+0.038 s (packet ≤23 ms + LAME padding); all outputs valid 192000 bps/44100/2ch, frames {626,627} B, no ID3/Xing/Info, no StreamTitle; Ogg pages valid CRC/consecutive seq/BOS/EOS/relative granule. Live HA container: ffmpeg 8.1.2 root with libmp3lame/vorbis/opus; CPU 2.05–3.05 % of one core and RSS 40.3–40.9 MB per stream (10 streams estimate ~0.21–0.31 core/~410 MB in HA); unpaced first byte 71–74 ms; paced streaming latency 0.90–1.02 s (1 s pages), 0.44–0.48 s (500 ms), 0.34–0.38 s (200 ms), byte overhead +0.9–2.8 %; close→exit flush 208–317 ms; kill wait 7.2–7.4 ms. Error behavior: empty/garbage rc=183 (~0.07 s, no output); truncated Ogg rc=0 with partial MP3 (no stderr); CRC-flipped page rc=0 with "CRC mismatch!" and shorter MP3 — server must validate CRC/completeness and bridge must rely on finish/discard, not only ffmpeg rc. Capability probe (ffmpeg present + libmp3lame + PCM-silence self-test) passed in live HA: 1 s PCM → 25,077 B MP3 starting `fffbb064`. Server Python prototype: `ogg_repack.py` 369 lines, ~0.23 s CPU per 60 s stream (~0.4 % core, 18.4 MB RSS upper bound; Rust port not implemented/measured). Limitations: Opus TOC code 2/3 not supported in prototype (generated streams were code 0); HE-AAC not verified (native encoder rejects `-profile:a aac_he`); Ogg headers cached from session start only; `.aac` playback compatibility still unverified.
- **Checks (alex-center):** all runs in `/tmp/spike` (`ogg_repack.py`, `ogg_icy_cut.py`, `ha_measure.py`, existing scripts); live `homeassistant` container probed read-only and encoded O3 tracks via stdin/stdout; docs synced to `alex-center`; `git diff --check` clean on Windows and `alex-center`; no code/dependencies/Dockerfile/tests/commits/push/deploy/HA changes.

## Track recording Step 1: audio spike and codec/encoder decision - 2026-12-25

- **Scope:** spike only on `alex-center` (temporary synthetic streams, ffmpeg/ffprobe, Docker images, cargo prototypes in `/tmp/spike`; no code, `Cargo.toml`/`Cargo.lock`, `Dockerfile`, tests, production or HA changes). Added measured `## Решение по аудио` to `docs/roadmap/ha-track-recording.md` with matrix A/B/C/D, reproduction commands and open owner decisions.
- **Findings:** compared A (Debian ffmpeg 5.1.9 subprocess on server), B (symphonia 0.5.5 + mp3lame-encoder 0.3.0 + rubato 0.16.2, builds in `rust:1.100.0-bookworm` with gcc, runs on bookworm-slim with only libc/libm/libgcc), C (ffmpeg 8.1.2 inside HA image, root, `/media` present) and D (no transcoding; pure-Rust MP3/AAC-ADTS frame cut). All produce/retain valid outputs on 60 s synthetic streams; CBR flags `-b:a 192k -write_xing 0 -id3v2_version 0 -write_id3v1 0` give 192000 bps/44.1 kHz/2ch, frames 626/627 B, no ID3/Xing/Info. Measured one-stream CPU/RSS: A ~1.65–2.23 % core / 57–59 MB; C ~2.02–2.82 % / 40–41 MB; B ~1.23–1.97 % / 5.3–5.7 MB (48k resample prototype 3.7 % / 82 MB due buffering); D ~0.006 % / process 3.1–4.0 MB. Image growth: A +174.6 MB compressed (28.2→202.8 MB; unpacked `/usr` +451 MB), B +3.55 MB binary, C/D 0 on server. Latency: A/C unpaced 75–133 ms, paced 1.29 s default → 0.26 s with `-probesize 32 -analyzeduration 0`; D ≤ one frame (~26 ms). D ICY-interleaved stream test: clean extraction, no `StreamTitle`, MP3 CBR/VBR, AAC-ADTS 44.1/48 decode clean; MP3 bit-reservoir start artifact (128k ~2.5 frames ≈65 ms, 192k ~1.5–2 frames; per-track A/B/C fresh decode has the same input artifact plus LAME priming), AAC first frame attenuated (~23 ms), OGG/Opus requires repagination (~1 s page granularity, ffprobe duration wrong) → defer in v1. Catalog (`release/mobile-catalog/...sqlite`, 16 825 stations, declared codecs): MP3 68.9 %, AAC 12.9 %, AAC+ 15.5 %, OGG 1.1 %, unknown 1.5 %, other 0.1 %; HLS `.m3u8` URLs 4.6 %.
- **Preliminary recommendation (owner decision pending):** D for v1 (MP3 + possibly raw AAC-ADTS; OGG/Opus/HLS/unknown skipped) with documented limitations; A/B/C alternatives have GPL (A/C), LGPL/static LAME (B), image/HA-environment dependency (A/C) and same per-track start artifact unless continuous decode is added. Steps 2–9 not rewritten until owner approves codec matrix and MIME/extension/bitrate contract changes.
- **Checks (alex-center):** all runs on `/tmp/spike` (`scripts/{mp3check,mp3frames,oggpages,d_icy_cut,measure_ffmpeg,measure_latency,measure_cmd}.py`, `rustproto`, `rsdcut`, temp Docker images `spike-ffmpeg:bookworm`, `spike-ffmpeg:bookworm-py`); ffmpeg 5.1.9 (bookworm), 8.0.1 (host), 8.1.2 (HA image) encode checks; `ffprobe`/`ffmpeg` decode checks; `git diff --check` clean; docs changed only.

## Track recording to Home Assistant: work plan - 2026-12-25

- **Decision/scope:** owner opted in to recording only what the owner actively listens to through authenticated relay sessions, into the owner's own Home Assistant media library (for the owner, `alex-center`), one MP3 (192 kbps CBR) per completed composition, deleting partial/broken tracks on stop/error, no audio stored on the RockServer disk, and an MVP list of recordings in the web cabinet. Personal, opt-in, owner-private use; no sharing or public links.
- **Plan:** added `docs/roadmap/ha-track-recording.md` with architecture, invariants, schema/protocol/API/web contracts, nine implementation steps, per-step acceptance criteria and verification workflow (one prompt per step; reviewer verifies each step before the next). All builds, linters, tests, spikes and measurements run on `alex-center` over SSH; the Windows workspace is for editing only. Added project code-review subagent `.opencode/agents/code-reviewer.md` (read-only: correctness, SOLID, file-size limits, hot-path performance, privacy, tests, `AGENTS.md`); mandatory stop/escalation to the owner on questions, blockers, contract/architecture choices, required secrets or production/HA changes. No code, API, migration, production or HA changes; implementation not started.
- **Checks:** documentation-only change; `git diff --check` clean.

## Listening history deploy `2d79bec` - 2026-12-24

- **Deploy:** committed and pushed `2d79beccb786c474ac72f1851461b11162a06390` to `origin/master`; OPS-001-D deploy reported `status=succeeded`, `readiness=passed`, `image_id=sha256:3ce14b0516b40b6d4b31ba597c4ecc872c363daaa0914bea7e8fcded14439e28`, catalog `2026.08.2-mobile.1` (16 825 stations), `yandex_keys=4`. Log: `/home/rockserver/logs/deploy-2d79beccb786c474ac72f1851461b11162a06390.log`. No manual production env, HA, allowlist or credential changes were required beyond the standard OPS-001-D transfer; migration `0032_add_listening_history.sql` was applied by startup migrations.
- **Public smoke checks:** `GET https://rockplatform.win/health/ready` returned HTTP 200 `{"status":"ok"}`; unauthenticated `GET /api/v1/browser/listening/stations` and `/api/v1/browser/listening/songs` returned HTTP 401; served bundle `assets/index-Bj5iaoYR.js` contains `/api/v1/browser/listening/songs` and the «Песни» UI label. Authenticated browser history lists and live relay title recording remain to be exercised with a real signed-in browser session/stream.
- **Workspace:** no secrets were logged or committed; documentation-only follow-up contains this record.

## Listening history increment 2 review follow-up - 2026-12-24

- **Review:** checked owner-scoped read endpoints, PostgreSQL/in-memory read semantics, strict query validation, no-store/error contracts, privacy/log guards, web paging hook and UI states, tests and documentation. No backend or core paging defects were found.
- **Fixes:** corrected `docs/service-diagrams.html` (it still claimed 90-day retention and unchanged public HTTP/OpenAPI contract after retention removal and increment 2); fixed the `src/listening/mod.rs` typo in `docs/tasks.md`; guarded the «Песни» mode switch so clicking the already active mode does not drop an open station drill-down, with a regression assertion in `web/tests/listening.mjs`.
- **Checks (alex-center):** `cargo fmt --check` clean; `cargo clippy --all-targets --all-features -- -D warnings` clean; `cargo test` green (368 lib + integration suites; 34 gated PostgreSQL ignored in the default run); disposable `pgvector/pgvector:pg17` database `rockserver_test` with `TEST_DATABASE_URL` and `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1`: `cargo test --test postgres_integration -- --ignored --test-threads=1` passed 34/34, container removed. Web with local Node v26.15.1 / pnpm 11.19.0 on alex-center: `pnpm typecheck`, `pnpm test` (53/53), `pnpm build` passed. `git diff --check` clean. No commit/push/deploy; production untouched.

## Listening history: automatic retention/purge removed - 2026-12-24

- **Change (implemented, uncommitted):** removed the 90-day listening-history retention job added in increment 1. `RETENTION_DAYS`, `RETENTION_INTERVAL`, `MaintenanceReport.expired_sessions`, `ListeningStore::purge_sessions_started_before` (and both PostgreSQL/in-memory implementations plus test fakes) are gone; `maintenance.rs` now only closes stuck active sessions as `server_interrupted` at their last confirmed activity (startup + every 60 seconds). Listening sessions and track observations are no longer automatically deleted by age; they remain until account deletion cascades them or an operator removes them manually. Relay recording, schema `0032`, stuck-session sweep, read endpoints, web UI, and personal-data/log retention are unchanged.
- **Tests/docs:** removed retention assertions from `src/listening/tests.rs` and `tests/postgres_integration/listening/lifecycle.rs` (renamed to sweeper/order/title coverage); fakes updated for the reduced trait; `docs/architecture.md`, `src/ARCHITECTURE.md`, `docs/status.md`, and `docs/tasks.md` now describe the no-retention behavior.
- **Checks (alex-center):** `cargo fmt --check` clean; `cargo clippy --all-targets --all-features -- -D warnings` clean; `cargo test` green (368 lib + all integration suites; 34 gated PostgreSQL ignored in default run); disposable `pgvector/pgvector:pg17` on `127.0.0.1:55432` with `TEST_DATABASE_URL` and `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1`: `cargo test --test postgres_integration -- --ignored --test-threads=1` passed 34/34, container stopped/removed; docs synced to alex-center; `git diff --check` clean. No commit/push/deploy.

## Listening history increment 2: owner-scoped browser read endpoints and «Песни» cabinet section - 2026-12-24

- **Server endpoints (implemented, uncommitted):** added first-party browser-only `GET /api/v1/browser/listening/stations` and `GET /api/v1/browser/listening/songs` in `src/http/browser_listening.rs`, registered in `src/http/endpoints/routes.rs` without changing relay, recorder, schema `0032`, retention, now-playing/SSE, personal sync/history, search history, export, or admin pages. Both require the trusted proxy header and an active `rockserver_browser` cookie resolved server-side to the owner (403 `untrusted_request`, 401 `authentication_required`, 503 `auth_unavailable` when auth storage/resolver is absent or failing); a missing/failing listening store or database returns 503 `service_unavailable` without SQL details. Strict query validation accepts only `limit` (default 20, 1..=50) and `offset` (default 0, 0..=10000), plus `station_id` on `/songs` (optional, non-empty, max 256 chars, no control characters); unknown/duplicate/malformed/out-of-range parameters return 400 `malformed_request` in the standard `code`/`message`/`request_id`/`details` shape. Unknown `station_id` is an empty 200 page. `has_more` uses `limit + 1` lookahead; responses carry `Cache-Control: no-store` and `X-Request-Id`; no `user_id`, `device_id`, `session_id`, upstream URL, cookie, or token appears in payloads or logs, and `raw_title` is never logged.
- **Read model and persistence:** `ListeningStore` gained owner-scoped `list_stations_for_user` and `list_songs_for_user` with station summaries ordered `last_observed_at DESC, station_id ASC` and observations ordered `observed_from DESC, id DESC` (repeats across sessions remain separate intervals); stations are derived only from owners' song observations, so listening without ICY yields no station/song rows. Implemented in `InMemoryListeningStore` (optional test station-name map; null otherwise) and `PostgresListeningStore` sharing the recorder pool, with a LEFT JOIN to `stations` for nullable current `station_name` (missing/deleted station stays null). `AppState`/`RouterBuilder` retain the read store from `with_listening_store` (production `with_postgres_account_stores` wires the shared pool), so unconfigured stores return 503 instead of panicking.
- **Web cabinet:** `SidebarNav` adds a standalone `songs` tab «Песни» (♪) after «История» and before «Устройства»; `AccountCentre` renders `ListeningSongsView` for `activeTab === "songs"` while preserving Header, SidebarNav, PlayerDeck, the single `<audio>` node, voice/search/genre/tab behavior. The section has «Все мои» (global owner-scoped song pages) and «По станциям» (paged station list; selecting a station opens its song pages with «Назад к станциям»). `web/src/api.ts` adds `ListeningStationItem`, `ListeningSongItem`, `ListeningPage<T>`, `listeningStations(limit, offset)` and `listeningSongs({stationId, limit, offset})` using `URLSearchParams` without persisting tokens. `useListeningPages.ts` mirrors the catalog pager with one in-flight request, generation guard, key dedupe (`id` / `station_id`), next offset = requested offset + server `limit`, empty page ends paging, next-page failure keeps rows and exposes retry, and station-key changes drop previous rows. `listeningPaging.ts` holds tested pure merge/error/reset/formatters (`Artist — Title` only when both halves are non-empty, otherwise `raw_title`; station name fallback to id or «Станция недоступна»; ru-RU date with invalid-date fallback; open intervals labeled neutrally «интервал ещё открыт»). `ListFooter` gained an optional `loadingLabel` prop keeping the catalog default «Загрузка станций…». Styles in `style.css` cover 900/760/390 breakpoints, five-column mobile navigation, wrapping/ellipsis, no horizontal scroll, and preserve `:focus-visible`.
- **Tests:** unit `src/listening/read_tests.rs` covers owner isolation, sorting/tie-breaks, station filter, empty/tie pages, validation, and null station names; HTTP suite `tests/listening_read_api/` covers 401/403/503/400, 200 paging/has_more, owner isolation, nullable names, headers, no identity/stream/raw-title leakage and error shape; `tests/relay_listening_logs_api.rs` now also verifies the new endpoints serve titles in JSON without logging titles/cookies/tokens/upstream markers; OpenAPI contract `tests/openapi_contract/listening.rs` (plus `api/openapi.yaml` paths, parameters, schemas, no-store and error responses) validates the contract; gated PostgreSQL `tests/postgres_integration/listening/read.rs` verifies two users, sorting/filter/paging, catalog JOIN names, missing/deleted station null fallback, and isolation against real tables. Web tests extend `ux-regression.mjs` for five tabs and add `web/tests/listening.mjs` (API query encoding, paging/error/reset behavior, formatters, component/nav/responsive static checks) with `browser-harness.mjs` stage-10 paginated station/song fixtures including empty and next-page-error modes.
- **Known limitations (verified scope):** listings cover only the authenticated owner's relay observations (no direct/offline playback); ICY titles are approximate and may repeat or be inaccurate; repeated observations remain separate intervals; no-ICY streams show no songs; no automatic history retention/purge is applied (retention removed 2026-12-24; rows remain until account cascade/manual removal); consent/opt-out, export, search-history/personalization, admin views, and merging with `history_records`/`POST /api/v1/browser/sync` are intentionally absent.
- **Checks (alex-center, `/home/alex/rockserver`):** `cargo fmt --check` clean; `cargo clippy --all-targets --all-features -- -D warnings` clean; `cargo test` green (368 lib unit tests including new listening read tests; integration: 4 account_cleanup, 9 deploy_security, 12 device_catalog_api, 4 device_dashboard_api, 5 listening_read_api, 1 logs_no_request_text_api, 23 openapi_contract, 9 personal_sync_api, 11 relay_listening_api, 1 relay_listening_logs_api, 12 search_api, 8 search_eval passed/5 ignored, 6 voice_command_api, 22 voice_stream_api, 15 voice_stt_proxy_api; 34 gated PostgreSQL tests ignored in the default run). Disposable Docker `pgvector/pgvector:pg17` on `127.0.0.1:55432` with `TEST_DATABASE_URL=postgres://postgres@127.0.0.1:55432/rockserver_test` and `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1` (trust auth, no production DB/password): `cargo test --test postgres_integration -- --ignored --test-threads=1` passed 34/34; container stopped and removed afterwards. Web on alex-center with local Node v26.15.1 and pnpm 11.19.0 (`PATH="$HOME/.local/node/node-v26.15.1-linux-x64/bin:$HOME/.local/bin:$PATH"`): `pnpm install --frozen-lockfile`, `pnpm typecheck`, `pnpm test` (53/53 passed across ux-regression, paging, voice, listening), `pnpm build` succeeded (Vite 6.4.3). `git diff --check` clean. No commit/push/deploy; production untouched.

## Listening history increment 1: authenticated relay sessions and ICY observations - 2026-12-24

- **Implemented (uncommitted):** migration `migrations/0032_add_listening_history.sql` adds `relay_listening_sessions` (verified `user_id` cascade, optional native `device_id` `ON DELETE SET NULL`, opaque `station_id varchar(256)` without catalog FK, `started_at`, monotonic `last_activity_at`, nullable `ended_at`/bounded `end_reason` with consistency CHECKs) and `listening_track_observations` (session cascade, bounded non-empty `raw_title`, nullable `artist`/`title`, interval CHECK), with the required user/station/active-session/observation indexes and partial unique index allowing one open observation per session.
- **Domain and persistence:** new `src/listening/` facade with `domain.rs` (models, limits, validation, `EndReason`, `ListenerIdentity`, `ListeningEvent`, `ListeningStore` trait, deterministic `" - "`/spaced-dash split, `ListeningRecorder` constants), `recorder.rs` (bounded 1024-event queue, non-blocking `try_send`, single ordered writer, safe event-kind-only warnings), `maintenance.rs` (startup + periodic stuck-session sweep at last confirmed activity as `server_interrupted`; the hourly 90-day retention cascade from increment 1 was removed on 2026-12-24), `in_memory.rs` deterministic fake, and `tests.rs`; `src/persistence/listening_postgres.rs` implements runtime-query SQL transactions (idempotent `SessionStarted`, monotonic activity, atomic title switch, closed-session/stale-event rejection, no resurrection after account cascade) and is re-exported from `persistence`. New bounded metrics: `listening_events_total{event,result}`, `listening_events_dropped_total{event}`, `listening_record_errors_total{event}`.
- **Relay integration:** `src/http/relay.rs` separates authenticated access from identity (`StreamGrant` with `stream_url + ListenerIdentity`; native bearer via `authenticate_control_ingress()` -> `user_id + device_id`, browser cookie via existing `browser_session_user()` and trusted-proxy check -> `user_id` only) while metadata `now-playing`/`events` still authenticate without recording. Per-connection tracking lives in `src/http/relay/listening.rs`: `SessionStarted` only after the first audio chunk is sent to the client, checkpoints at most every 30 s, per-connection ICY title observations/dedupe/atomic switches, repeated identical `raw_title` refreshes the title's last-confirmed instant so one continuous interval is not split at 120 s, 120-second stale expiry only after metadata stops confirming the title (unit regression `repeated_title_confirmation_keeps_one_interval_until_metadata_stales`), title/then activity/then `SessionEnded` teardown on client disconnect (`disconnected`), upstream EOF/error (`upstream_error`), lifetime limit (`lifetime_limit`), and `Drop` cancellation (`server_interrupted`). `RouterBuilder`/`AppState` wire a no-op recorder by default, `PostgresListeningStore` from the same `PostgresAccountStore` pool plus maintenance in `with_postgres_account_stores()`, and explicit test injection methods. Existing process-local latest-title snapshot/SSE and ICY forwarding behavior are preserved; no public endpoint or `api/openapi.yaml` change.
- **Tests:** unit tests cover validation/limits, title first/repeat/change/stale/reconnect and continuous-same-title confirmation past 120 s, session end/idempotency/late events, sweeper (retention assertions removed 2026-12-24), overflow non-blocking + dropped/error metrics; `tests/relay_listening_api.rs` (11 tests) covers browser vs native identity, unauthorized/upstream failure/no pre-byte recording, no-ICY session, title change intervals and split, reconnect, disconnect/upstream/lifetime reasons, failing store and overflowing queue with audio intact, and metadata non-recording using local fake ICY upstreams + deterministic auth/store; `tests/relay_listening_logs_api.rs` verifies no title/cookie/bearer/upstream URL markers in DEBUG JSON logs; gated `tests/postgres_integration/listening.rs` (2 tests) covers migration/indexes, cascades/SET NULL, partial unique index, event order/title transaction/replay/late events, sweeper (retention assertions removed 2026-12-24), and deleted-account no-resurrection.
- **Known limitations:** history covers authenticated relay listening only (no direct/offline playback or now-playing reads); ICY title boundaries are approximate (observed at metadata block/associated audio, stale 120 s, closed at last confirmed activity/session end); separate per-listener upstreams mean the same station/title in concurrent connections is recorded once per connection (multiplicity preserved); retention was 90 days (removed 2026-12-24; no automatic history purge now); consent/opt-out, search history/personalization, and shared-upstream deduplication are not implemented. Session cookie/device identity cannot be reconstructed after hard account deletion; cascade removes history and late writes are ignored.
- **Checks:** `cargo fmt --check` clean; `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green (365 lib unit tests including new listening tests; integration: 4 account_cleanup, 9 deploy_security, 12 device_catalog_api, 4 device_dashboard_api, 1 logs_no_request_text_api, 21 openapi_contract, 9 personal_sync_api, 11 relay_listening_api, 1 relay_listening_logs_api, 12 search_api, 8 search_eval passed/5 ignored, 6 voice_command_api, 22 voice_stream_api, 15 voice_stt_proxy_api; 33 gated PostgreSQL tests compiled/ignored); `git diff --check` clean. Gated PostgreSQL tests were not executed because `TEST_DATABASE_URL` is not set in this environment (only `--no-run` compilation verified). No commit/push/deploy; production untouched.

## DASH-09 post-deploy: live Yandex freshness on production 53e533b - 2026-12-19

- **Server deploy:** OPS-001-D deployed commit `53e533b74228544c0c1f42f296919405a86afba0` (`status=succeeded`, `readiness=passed`, `image_id=sha256:6333e66183b7ed34f88074bc69fbb2688d60a41988897c02b2ef8ec4412a7fb2`). Production now runs `53e533b` (previous `52fc516`); `GET https://rockplatform.win/health/ready` returned HTTP 200 `{"status":"ok"}`. No migrations, HA, allowlist or credential changes were part of this rollout.
- **Live server check (2026-12-19 13:13-13:16 UTC, temporary owner browser/native sessions inserted directly and deleted immediately; zero rows remained, no tokens/cookies logged):** `GET /api/v1/browser/dashboard` returned HTTP 200 (`Cache-Control: no-store`; the browser endpoint has no ETag/revision headers):
  - `weather`: `status=fresh`, `forecast_status=fresh`, `updated_at=2026-12-19T13:08:52.821605+00:00`, `cloudy 1.9 °C`, humidity `96 %`, wind `15.1 km/h`, units `°C/%/km/h/mm`, 3 forecast periods (`19.12 1.9/1.8`, `20.12 1.9/-0.2`, `21.12 2.4/1.8`, precipitation `0 mm`).
  - `pc`: `status=fresh`, `reason=partial_data`, `updated_at=2026-12-19T13:14:52.867979+00:00`; six Home Assistant cards: CPU `1.7-2.4 %` fresh, CPU temp `45 °C` fresh, GPU temp `45 °C` fresh, Memory `10.9-11.0 %` fresh, GPU load `0 %` stale and Disk `20.1 %` stale (their HA observations were last updated `12:04:52Z`, older than the HA freshness threshold, while the other four were `12:54-13:14Z`); the section correctly reports `partial_data` with explicit stale cards, not fabricated zeros, and it is unrelated to the Yandex fix.
  - `home`: `status=fresh`, no `reason`, `updated_at=2026-12-19T12:40:30Z`; all eight cards are `quality=ok`, `freshness=fresh`, `source=yandex_smart_home`, `source_label=Яндекс Дом`, groups `Кухня`/`Спальня`: `Влажность 30 % Кухня`, `Заряд батареи 100 % Кухня`, `Мощность 8.7 Вт Кухня`, `Напряжение 220 В Кухня`, `Сила тока 0.07 А Кухня`, `Температура 24.7 °C Кухня`, `Уровень сигнала 91 % Кухня`, `Влажность 54 % Спальня`. Cross-check `GET /api/v1/browser/yandex-home/sensors` showed 14 live sensors across 5 devices; among the eight dashboard cards `Влажность 54 % Спальня` carried an old provider `updated_at=2022-12-20T01:14:27Z` (and provider sensors also had `2024-10-28T09:03:25Z` battery / `2022-12-20T01:14:27Z` temperature) yet was still `fresh`/`ok`; the kitchen socket power/voltage/amperage had no `updated_at` and were `fresh`/`ok` too. `home.updated_at` stayed `12:40:30Z` (latest observation metadata), not server `now`. Earlier `52fc516` returned the same home data as `stale`; the fix works live. No native IDs, tokens, URLs or secrets appeared in payloads or logs.
- **ETag/revision stability:** via a temporary native device session for the owner device (deleted immediately, zero rows remained), `GET /api/v1/device-control/dashboard` returned HTTP 200 with `Cache-Control: private, no-cache`, strong ETag `"sha256:6d567e6b32224fabc46ca8a198415618907a3e6b0eeeb29ae45130c69333d0e2"`, `X-Dashboard-Revision: 6`; the conditional request with `If-None-Match` returned HTTP 304 with empty body and the same ETag/revision 6; a second plain read 1.5 s later had a different `generated_at` but byte-identical semantic snapshot (excluding `generated_at`) and identical ETag/revision `6`. (An earlier read at 13:15:28 UTC was revision 5 / ETag `sha256:ccf75953...` because live PC CPU usage changed between reads; revision 6 then stayed stable.) Malformed `?owner=1` returned HTTP 400 `malformed_request`; unauthenticated request returned HTTP 401 `authentication_required`.
- **Live ESP32 check (COM6, firmware HEAD `e489ac8`, build `0x2d9bf0` bytes / 2,989,040 B, SHA-256 `73404D4F0A7682AFD33DE343A6C9144DCBF978516437E12E32BA70A3B57416AF`, already flashed; no re-flash):** before reboot the board still held a diagnostic `CMD:UI:DASH:*` fixture pin (`s_debug_hold`) with synthetic values (`99999.9` etc.) and stopped playback; a standard `esptool --after watchdog-reset run` reboot (no write/erase, NVS preserved) cleared the pin. Clean-boot serial capture (~5 minutes, uptime 0-302 s) showed one `WSS start`/`WSS connected` (uptime 12.9/14.9 s), Wi-Fi credentials from NVS, health 200, zero closes/reconnects/`protocol.error`, no `dashboard disabled: server lacks dashboard capability` log, initial `dashboard.snapshot` at ~21 s plus subsequent 60-second resync `dashboard.snapshot` frames, and repeated `device.heartbeat_ack` frames (6 ACKs in the final 65-second window, plus earlier polls). Header `RockServer: OK` stayed stable, RSSI -44..-46 dBm, volume stayed 0 % (never above 5 %, no `VOL+`).
- **Live UI after reboot (COM6, volume 0 %):** screenshots in `rock-esp32/docs/`: new `dash09-postdeploy-home-fresh.png` (800x480, 16:26 local; live snapshot updated 16:22 local = 13:22 UTC) shows Home badge `Актуально`, `Обновлено: 19.12 16:22 • датчиков: 8`, all eight cards `Актуально` with source `Яндекс Дом` and groups `Кухня`/`Спальня` (`Влажность 29 %`, `Заряд батареи 100 %`, `Мощность 8.7 Вт`, `Напряжение 220 В`, `Сила тока 0.07 А`, `Температура 24.6 °C`, `Уровень сигнала 91 %`, `Влажность 54 %`); an earlier live capture at 16:20 showed `30 %`/`24.7 °C`, confirming live resync updates. Weather tab was fresh (`Актуально`, `1.9 °C Облачно`, `96 %`, `15.1 km/h`, 3-day forecast `19.12-21.12`, observed/updated 16:08 local). PC tab showed `Частично • часть метрик недоступна` with six cards: CPU `2.4 %`, CPU temp `45 °C`, GPU temp `45 °C`, Memory `10.9 %` fresh; GPU load `0 %`, Disk `20.1 %` `Устарело` — matching server `partial_data`. Radio/catalog/player smoke: catalog 20 rows, row 0 `181.FM — Classic Buzz` started (`playback=2`, `Garbage - Special (Pop Mix)`, live spectrum, net/pcm counters advancing, `decode_errors=0`, `reconnects=0`, volume 0 %, one initial boot pre-roll PCM ring underrun 0->1 absorbed by hysteresis), then `CMD:UI:STOP` restored stopped state (`playback=4`, 0 %) and Radio view. `dash09-postdeploy-{weather,pc,home,radio}.png` and earlier screenshots were not overwritten.
- **Residual/limits:** PC `GPU load`/`Disk` remain stale until HA delivers updated observations for those Glances entities; the browser dashboard endpoint intentionally has no ETag (ETag/304 applies to the device endpoint, verified); physical GT911 touch, network-cut/offline, live server-restart/reconnect, live voice/remote `display.show_view` and audible >0 % volume remain unverified (volume kept 0 %); a diagnostic `CMD:UI:DASH:*` injection pins dashboard updates until the next reboot (expected fixture behavior, not a runtime bug). No commits/pushes were made; documentation changes are uncommitted; no secrets were written to logs or docs.

## Dashboard Yandex freshness: live reads stay current - 2026-12-19

- **Problem:** DASH-01 marked Yandex Smart Home cards `stale` after 45 minutes from `property.updated_at` (`observed_freshness`), even though RockServer performs a live Yandex API read on every snapshot. The browser Yandex card shows values from that live read as current; the device snapshot disagreed, so old Yandex value-change timestamps turned the whole Home section stale and hid/flagged current readings.
- **Fix (server):** `yandex_entries` now emits finite numeric Yandex properties as `fresh`/`ok` based on the successful live read, regardless of `updated_at` age. `property.updated_at` remains only observation metadata (`observed_at`, used for section `updated_at`) and is omitted when missing/invalid instead of substituting server time, so content ETags/revisions stay stable for unchanged values across resyncs and different read times. Non-numeric/empty properties are still skipped. `observed_freshness` was removed and `build_home` no longer takes an unused clock. `DashboardSensorFreshness`/`DashboardSensorSource` descriptions in `api/openapi.yaml` and `docs/home-assistant-bridge.md` document the rule.
- **Fixtures/tests:** `tests/fixtures/dashboard/v1/stale.json` now covers stale through a Home Assistant home card (the stale scenario uses stale HA sensor/section, not Yandex `updated_at`); the fresh fixture is unchanged. Added tests for very old / missing / malformed Yandex `updated_at` (still `fresh`/`ok`, non-numeric skipped, no `now` in metadata), snapshot ETag/revision stability across read times >45 minutes apart, and mixed fresh-Yandex/stale-HA `partial_data`; unavailable/partial/duplicate/mixed-source/limit/contract cases remain green.
- **Checks:** `cargo fmt --check` clean; strict `cargo clippy --offline --all-targets --all-features --target x86_64-pc-windows-msvc -- -D warnings` clean; full `cargo test --offline --target x86_64-pc-windows-msvc` green (359 lib + 4 account_cleanup + 9 deploy_security + 12 device_catalog_api + 4 device_dashboard_api + 1 logs_no_request_text_api + 21 openapi_contract + 9 personal_sync_api + 12 search_api + 8 search_eval + 6 voice_command_api + 22 voice_stream_api + 15 voice_stt_proxy_api; 31 gated PostgreSQL and 5 gated eval tests ignored); `git diff --check` clean. No secrets added.
- **Status:** at the time of this local fix production remained on `52fc516`; it was later committed as `53e533b74228544c0c1f42f296919405a86afba0` and deployed, and live-verified (see the post-deploy section above). HA/allowlist were unchanged by this fix. The paired firmware `rock-esp32` HEAD `e489ac8` (Home shows only `has_value && ok && fresh` cards) is live-verified against `53e533b`; the stale-to-current live transition is confirmed.

## DASH-01/02/08 post-deploy rollout and live acceptance - 2026-12-19

- **Server deploy:** OPS-001-D reported `status=succeeded`, `commit=52fc5160e9f94cf4b5f5fee893b43ce3c45be9cc`, `image_id=sha256:40061ef414ef51e9f52ba4f77ed6af95c5dde3adaec5dec8a01de45a68db96b4`, `catalog=2026.08.2-mobile.1 count=16825`, `readiness=passed` (release log `/home/rockserver/logs/deploy-52fc5160e9f94cf4b5f5fee893b43ce3c45be9cc.log`). `GET https://rockplatform.win/health/ready` returned HTTP 200 `{"status":"ok"}`.
- **Server smoke (no secrets logged):** unauthenticated `GET /api/v1/device-control/dashboard` returned 401 `authentication_required`. With a temporary native device session created directly for the owner device and removed immediately afterwards, the authenticated endpoint returned 200 with `Cache-Control: private, no-cache`, strong `ETag`, `X-Dashboard-Revision: 6`; repeating with `If-None-Match` returned 304 with empty body and identical ETag/revision; malformed `?owner=1` returned 400 `malformed_request`. The payload used public card IDs only (no native HA/Yandex IDs, tokens, URLs or secrets). Temporary browser/native session rows were deleted; no cookies, bearer tokens or bridge credentials were written to logs or docs. Live ESP32 `protocol.welcome` capability was confirmed indirectly by accepted `dashboard.subscribe` + pushed `dashboard.snapshot` with no `dashboard disabled: server lacks dashboard capability` log.
- **HA sync and allowlist (alex-center / production):** `rockserver_bridge/__init__.py` SHA-256 matched `8566848f7f801a01739f35dbfd6a5aa00ad6314b8f823bf1a8e17d52f80277`; `normalization.py` was copied to `alex-center`, installed into `/var/lib/homeassistant/custom_components/rockserver_bridge/normalization.py` (SHA-256 verified `7ba385a4d2b14ad4028dbc8e66265f9ea86816f4034cf6b9a4d02add10e1e2ed`; used `scp` + `docker cp` into the bind-mounted HA config because the `alex` account is in the `docker` group, so no sudo password was needed), and the `homeassistant` container was restarted cleanly (started 12:04:45 UTC). The owner allowlist was updated without credential rotation via authenticated `PUT /api/v1/browser/home-assistant/selection` (HTTP 204) to `weather.forecast_home_assistant` plus the six default Glances PC entities (`...cpu_usage`, `...tctl_temperature`, `...amd_gpu_gpu_amd0_temperature`, `...amd_gpu_gpu_amd0_processor_usage`, `...memory_usage`, `...disk_usage`) using a temporary owner browser session (removed immediately; no cookie/token/CSRF logged; existing bridge credential/credential hash retained). Changing the epoch caused the expected single bridge reconnect warning at 12:07:23 UTC (`WSMessageTypeError` on server close) and reconnect at 12:07:25 UTC; fresh snapshot revision 2 accepted 6 sensors + weather. No repeated `disconnected; retrying`, protocol write errors or forecast failures appeared in HA logs through >19 minutes including the 15-minute forecast refresh.
- **Live server/HA values (owner browser reads via temporary session, removed):** `GET /api/v1/browser/home-assistant` reported `connected=true`, `online=true`, six sensors `fresh` (CPU usage ~1.9-2.4 %, CPU/Tctl 44-45 °C, GPU temp 45 °C, GPU load 0.0 %, memory ~10.6-10.9 %, disk 20.1 %) and weather `cloudy 1.8 °C`, humidity `96 %`, wind `15.1 km/h`, `precipitation_unit=mm`, `status=fresh`, `forecast_status=fresh`, 6 daily periods. `GET /api/v1/browser/home-assistant/weather` returned 200 with the same fresh current/forecast data. `GET /api/v1/browser/dashboard` at 12:24 UTC returned `weather` `fresh` (3 forecast periods, units temperature °C / humidity % / wind km/h / precipitation mm), `pc` `fresh` with six cards (CPU 1.9 % / CPU temp 45 °C / GPU temp 45 °C / GPU load 0 % / memory 10.9 % / disk 20.1 %, `source=home_assistant`, `source_label=Home Assistant`), and `home` `stale` (`updated_at=11:34:12Z`, `reason=stale_observation`) with eight Yandex Smart Home items (`source_label=Яндекс Дом`, groups Кухня/Спальня) — consistent with the aging Yandex observation; earlier at 12:07 UTC home was `fresh` with `reason=partial_data` and mixed fresh/stale cards. No fabricated zeros or native IDs; payload marker check clean.
- **ESP32 live acceptance (COM6, HEAD 2877460, firmware build `0x2d9ab0` bytes / 2,988,720 B, SHA-256 `4DB1353175ED09686B0D7246214E73E66C8576E2B405FF83D739F99193140724`, already flashed; no re-flash needed):** after a clean esptool watchdog reset, a 3.4-minute sanitized capture (12:19:52-12:23:30 UTC) showed one `WSS start`/`WSS connected`, zero closes/reconnects, zero `protocol.error`, no `dashboard disabled` log, five sent frames at boot (hello/register/state/heartbeat/dashboard.subscribe), four `dashboard.snapshot` pushes (initial plus live content changes; no `dashboard.unchanged` because content changed at resyncs), and ten `device.heartbeat_ack` frames. Volume stayed 0 % (never raised above 5 %, no VOL+); playback remained `playback=2` across four 30-second samples and final Weather/PC/Home/Radio tab checks, with `decode_errors=0`, `reconnects=0`, `RockServer: OK` stable and station name `RadCap - Black Death Metal` correct in the player/ticker. One PCM ring underrun counter increment (0 -> 1 at ~134 s) occurred during the capture session; hysteresis refilled 262,144 bytes and playback continued without transport errors (short-session network jitter; the earlier 30-minute follow-up soak was clean). Live screenshots at 15:20 local: `rock-esp32/docs/dash09-postdeploy-weather.png`, `dash09-postdeploy-pc.png`, `dash09-postdeploy-home.png`, `dash09-postdeploy-radio.png` — Weather fresh (1.8 °C cloudy, 96 %, 15.1 km/h, 3-day forecast), PC fresh six cards, Home stale (`Устарело` / `давно не обновлялось`, matching server `stale_observation`), Radio playing the named station at 0 %.
- **Residual risks / not verified:** physical GT911 panel touch, live Wi-Fi/network-cut offline navigation, live server-restart/reconnect, live voice/remote `display.show_view(sensor_grid)` on the board, and audible playback above 0 % volume were not exercised (volume kept at 0 %); Yandex Home remains stale until its source refreshes. During one earlier pre-verification reboot a device-state full-snapshot revision collision produced `device.resync_requested` then a 1008 close with automatic reconnect (~2 s); the later clean-boot capture above had zero closes/reconnects/protocol errors, and this pre-existing device-state revision-reset corner case is noted as a non-dashboard follow-up. HA logs one reconnect warning when the selection epoch changes (expected, single occurrence). Optional `ROCKSERVER_DASHBOARD_PC_SENSORS` is still not forwarded by OPS-001-D.
- **Status:** rollout and live acceptance completed on production commit `52fc516`; documentation-only changes are uncommitted on `feature/esp32-dashboards` (no commit/push performed); `git diff --check` clean; no secrets in docs or logs.

## DASH release preparation: OPS-001-D deploy checklist, HA order, rollback - 2026-12-19

- **Checklist:** added `docs/dash-release-checklist.md` with exact OPS-001-D preflight/deploy/smoke steps, HA `normalization.py`/allowlist commands and entity list, rollback order, and risks. No production, HA, allowlist, secret, or push changes were made.
- **Branch/deploy requirements:** current branch `feature/esp32-dashboards` is at `b7a4cd6` (5 commits ahead of `origin/master` `e8ef8a8`; production runs `6d6cd06`). `deploy/ops-001-d.ps1` requires a clean worktree (`git status --porcelain --untracked-files=all` empty), resolves the full local `HEAD` SHA, builds the `rockserver:sha-<HEAD>`/`rockserver-caddy:sha-<HEAD>` images locally, verifies revision labels/checksums and transfers a `docker save` artifact over SSH; it does **not** require `master` branch, a push, or a registry. The current modified `docs/status.md`/`docs/tasks.md` plus new checklist must therefore be committed by the owner before deploy; branch push/merge/CI remains the normal owner release step. `deploy/tests/ops-001-d-tests.ps1` passed locally and `deploy/ops-001-d.ps1 -Action deploy -DryRun` passed (`catalog=2026.08.2-mobile.1 count=16825 commit=b7a4cd6... yandex_keys=4 readiness=not-contacted`), reading the existing ignored `deploy/private.inventory.psd1`, `deploy/.keys/rockserver_ed25519`, `.env` and pinned catalog without printing secrets.
- **Release content/compatibility:** `6d6cd06..HEAD` has no new migrations, no deploy script/compose changes, no new containers/services and no new required env/secrets (only `.env.example` documents optional `ROCKSERVER_DASHBOARD_PC_SENSORS`; OPS-001-D compose does not forward that optional override, so the built-in six Glances cards are used — a documented follow-up, not a blocker). Previous verified production image `rockserver:sha-6d6cd0617a8e19374a9d9ac42a03c8638bda697f` remains rollback-compatible because the schema is unchanged. Server-first order is mandatory: old server's `WeatherReading` (`deny_unknown_fields`) lacks `precipitation_unit` and its sensor validation rejects `%` without `device_class`, so syncing new HA `normalization.py` or the six `%` sensor allowlist before deploying the new server would make weather/sensor snapshots fail. New server accepts old and new HA payloads.
- **HA rollout prepared (not executed):** after server deploy, sync `home_assistant/custom_components/rockserver_bridge/normalization.py` (SHA-256 `7ba385a4d2b14ad4028dbc8e66265f9ea86816f4034cf6b9a4d02add10e1e2ed`) to `/var/lib/homeassistant/custom_components/rockserver_bridge/normalization.py` on `alex-center`, verify hash, restart `homeassistant`, then update owner allowlist to `weather.forecast_home_assistant` + `sensor.192_168_31_77_cpu_usage`, `_tctl_temperature`, `_amd_gpu_gpu_amd0_temperature`, `_amd_gpu_gpu_amd0_processor_usage`, `_memory_usage`, `_disk_usage` (prefer cabinet Save list to avoid key rotation; CLI `ha_bridge_admin provision` fallback rotates the `ha1.` credential and requires private HA re-key). `__init__.py` SHA-256 `8566848f7f801a01739f35dbfd6a5aa00ad6314b8f823bf1a8e17d52f80277` is already synced per DASH-00A and should only be re-checked. Rollback of the server after HA rollout requires restoring the old normalization/allowlist shape as well.
- **Smoke checks prepared:** `/health/ready` HTTP 200; unauthenticated `/api/v1/device-control/dashboard` 401; authenticated snapshot 200 with ETag/`X-Dashboard-Revision`/`Cache-Control: private, no-cache` and `If-None-Match` 304; ESP32 serial shows `WSS connected`, no capability-disabled log, `dashboard.subscribe` + `dashboard.snapshot` and live Weather/PC/Home; owner `/api/v1/browser/dashboard` live after HA rollout. All checks are documented in the checklist; none were run against production in this follow-up.
- **Checks (final docs tree):** `cargo fmt --check` clean; `cargo clippy --offline --all-targets --all-features --target x86_64-pc-windows-msvc -- -D warnings` clean; full `cargo test --offline --target x86_64-pc-windows-msvc` green (356 lib + 4 account_cleanup + 9 deploy_security + 12 device_catalog_api + 4 device_dashboard_api + 1 logs_no_request_text_api + 21 openapi_contract + 9 personal_sync_api + 12 search_api + 8 search_eval + 6 voice_command_api + 22 voice_stream_api + 15 voice_stt_proxy_api; 31 gated PostgreSQL and 5 gated eval ignored), Python `unittest discover -s home_assistant/tests -v` 6/6, `git diff --check` clean; `deploy/tests/ops-001-d-tests.ps1` and OPS-001-D `-DryRun` passed. No secrets/tokens/native IDs added to docs or logs.
- **Status:** preparation/docs-only and uncommitted; production remains `6d6cd06`. Deploy/HA/allowlist/credential changes await owner approval and execute steps in `docs/dash-release-checklist.md`.

## DASH-09 verification, hardware acceptance, and release readiness - 2026-12-18

- **Automated checks (final working tree):** `cargo fmt --check` clean; `cargo clippy --offline --all-targets --all-features --target x86_64-pc-windows-msvc -- -D warnings` clean; full `cargo test --offline --target x86_64-pc-windows-msvc` green (356 lib + 4 account_cleanup + 9 deploy_security + 12 device_catalog_api + 4 device_dashboard_api + 1 logs_no_request_text_api + 21 openapi_contract + 9 personal_sync_api + 12 search_api + 8 search_eval + 6 voice_command_api + 22 voice_stream_api + 15 voice_stt_proxy_api; 31 gated PostgreSQL and 5 gated eval tests ignored); Python `unittest discover -s home_assistant/tests -v` 6/6; `git diff --check` clean. No secrets/tokens/native IDs added to docs or logs.
- **Device hardware/soak evidence (COM6, ESP32-P4 800x480):** final firmware `rock_esp32.bin` `0x2d98d0` bytes (2,988,240), SHA-256 `EF487A00932E1200D2E219B4758BE6106D840D15E6938FD762857DA22951B394`, app-only flashed at `0x20000` with hash verified and NVS/OTA preserved; boot verified PSRAM/GT911/ES8311/FFT PASS, `WSS connected` and the legacy-server capability gate (`dashboard disabled: server lacks dashboard capability`). Against current production (E10 `6d6cd06`, pre-DASH-02) live playback ran across Weather/PC/Home/Radio tab switches with `playback=2`, zero decode errors/reconnects, header `RockServer: OK` stable and heartbeat ACKs; live dashboard pages showed explicit `Недоступно`/`unsupported_server`. Fresh/offline/max Weather, PC and Home screens on the final firmware were fixture-injected (`CMD:UI:DASH:*`) readability captures, not live server delivery. Soak (32 minutes, 32 samples at 60 s): live playback stayed active (`playback=2`, `ui view=NP` all samples), 0 resets/panics/watchdog, `decode_errors=0`, `reconnects=0`, tasks=26, heap 27,528,471 -> 27,525,195 B, internal free 148,615–152,219 B, PSRAM free stable ~27,376,532 B, FPS timer 21–24, spectrum CPU 1.15–1.38%, `stack_free=3132` B, single boot WSS connection with 0 starts/closes/reconnects, 124 heartbeat ACKs and 0 protocol errors; residual `underruns` 1 -> 3 at uptime 667.5 s and 1819.2 s after long ring drains on the live stream/network path (hysteresis refilled 262,144 bytes, playback continued; tab switching added none), so the strict no-new-underrun soak criterion is not met and an audio/stream-pacing follow-up is recommended. Device-without-network stale/offline UI, live reconnect/server restart, physical GT911 touch, live remote/voice `display.show_view(sensor_grid)`/`show_text`/`now_playing` and live weather/PC/Home delivery are not exercised on the board (host/contract tests and fixtures only); live connectivity was observed stable over the soak with zero closes/reconnects.
- **Production status:** unchanged and not deployed. Production still runs pre-DASH-02 E10 `6d6cd06` without `dashboard.subscribe`, `capabilities: ["dashboard"]`, DASH-01 read model or DASH-08 voice/presentation changes; all working-tree server changes remain uncommitted on `feature/esp32-dashboards`. Live end-to-end dashboard/weather/PC/Home/voice delivery on the new server therefore remains unverified and is an explicit release blocker, not a defect in the verified legacy-safe firmware path.
- **Next steps:** commit the verified working tree (user approval) and deploy via OPS-001-D; then live-verify weather/PC/Home/voice delivery, capability-gated subscription and physical touch/offline behavior on the board. Before live PC percentage cards are expected fresh, sync updated `home_assistant/custom_components/rockserver_bridge/normalization.py` to `alex-center` and configure the six default Glances PC sensors in the production owner allowlist (currently weather + three temperature sensors), keeping credentials out of logs.

## DASH-09 live compatibility: server dashboard capability and legacy firmware fix - 2026-12-18

- **Finding from the board (COM6, sanitized serial):** ESP32 DASH-03/08 firmware unconditionally sent `dashboard.subscribe` to production `rockplatform.win`, which still runs the pre-DASH-02 E10 revision `6d6cd06`. The deployed server treated the unknown message type in its `_ => protocol_close` branch as `protocol.error` `invalid_message` followed by WebSocket close 1007; the firmware reconnected every ~2.5 s (12 closes in 30 s) and the header `RockServer` indicator blinked ON/OFF. This was a client/server compatibility regression (DASH-03 firmware assuming undeployed DASH-02), not Wi-Fi, heartbeat, or indicator UI.
- **Server change:** `protocol.welcome` now advertises the optional v1 capability `capabilities: ["dashboard"]` (`src/http/control/protocol.rs` `DASHBOARD_CAPABILITY`, `src/http/control.rs` welcome payload), with OpenAPI `ProtocolWelcomePayload` documentation and the canonical `welcome-server.json` fixture/README updated. Older clients ignore the additive field, and this server continues to accept `dashboard.subscribe`. The ESP32 now subscribes only when this capability is present (and stops subscribing as a fallback on an `invalid_message`/`unsupported_message`/`unknown_message` rejection); against a legacy server it stays connected with dashboard state `unavailable_server`/`stale`.
- **Hardware check (rock-esp32 COM6, 2026-12-18):** after the capability-gated ESP32 firmware was app-flashed (NVS/OTA preserved), serial captures from uptime 3.4 s to 340.6 s (~5 min 25 s) showed one `WSS start`/`WSS connected`, zero closes/reconnects, 17 `device.heartbeat_ack` frames, no `protocol.error`, no `dashboard.subscribe` frame, and a single `dashboard disabled: server lacks dashboard capability` log; the `RockServer` header stayed stable and dashboard state stayed `unavailable_server` against current production.
- **Checks:** `cargo fmt --check` clean; `cargo clippy --all-targets --all-features --target x86_64-pc-windows-msvc -- -D warnings` clean; full `cargo test --offline --target x86_64-pc-windows-msvc` green (356 lib + 4 cleanup + 9 deploy + 12 device catalog + 4 device dashboard + 1 log guard + 21 OpenAPI + 9 personal sync + 12 search + 8 search eval + 6 voice command + 22 voice stream + 15 STT proxy; 31 gated PostgreSQL and 5 gated eval tests ignored); `git diff --check` clean.
- **Status:** implemented and uncommitted on `feature/esp32-dashboards`; not deployed. Production remains `6d6cd06` without DASH-01/02/08, so a later committed OPS-001-D deploy is required to enable dashboard delivery; the fixed ESP32 firmware is verified stable against the current production server. Pair this server release with the firmware release (new firmware requires the capability; old firmware still works with the new server).

## DASH-08: Remote presentation and voice compatibility - 2026-12-18

- Decision: `display.show_view(view="sensor_grid")` and the voice intent `show_sensors` / «покажи датчики» target the device Home dashboard tab rather than a temporary legacy overlay. The frozen v1 presentation list stays exactly `text`, `now_playing`, `sensor_grid`; no new view was added. On ESP32 DASH-08 firmware `sensor_grid` validates the bounded compatibility payload, records it for state equality/idempotency, and switches to the Home tab backed by the DASH-03/07 dashboard snapshot (legacy overlay remains ABI-only). `text` and `now_playing` are unchanged; identical presentation replays still do not redraw or advance state.
- Server intent/voice: `UserIntent::ShowSensors` still emits the bounded `display.show_view` `sensor_grid` command (up to the target's `max_items`, cards from local readable sensors when present). Dashboard-capable devices advertising `sensor_grid` without local manifest sensor entities are now valid targets and receive a schema-valid empty `items` compatibility list, which opens Home on ESP32. Structured voice vocabulary (`VoiceCommandPayload`, result and device-result schemas) and deterministic Russian/English recognition gained `show_sensors` (`покажи датчики` / `show sensors`); device voice maps it to `UserIntent::ShowSensors`, and the LLM interpreter deterministically preserves the sensor-dashboard phrase while the external LLM contract lacks the intent. Device voice resolution no longer passes the spoken `voice.main` surface as a display context, so display intents select `display.main` correctly.
- Contracts/tests/fixtures: updated OpenAPI `DisplayCapability`/`DisplayCommand`/`DisplayRuntimeState`/voice intent enums and sensor-dashboard descriptions; added canonical fixture `display-home-sensor-grid-command-server.json` (+ README/registry) for the empty-items Home compatibility command; updated/added intent resolver, deterministic/LLM fallback, voice command stream, OpenAPI contract and fixture tests. Existing `display.show_view` scenarios and display views stay backward compatible.
- Checks: `cargo fmt --check`; `cargo clippy --all-targets --all-features -- -D warnings`; full `cargo test`; `git diff --check`.
- Status: implemented and uncommitted on `feature/esp32-dashboards`; hardware/live verification remains DASH-09.

## DASH-02: Device-scoped authenticated dashboard delivery - 2026-12-18

- Added authenticated device-facing `GET /api/v1/device-control/dashboard` (`src/http/dashboard/{browser,common,device}.rs`, route/wiring in `src/http/endpoints/{routes,builder}.rs` and `src/http/state.rs`) on the existing native device-session authentication and revocation path (`authenticate_and_throttle`): owner is derived only from the active session (no owner parameter; unknown query parameters return 400 `malformed_request`), missing/expired/revoked/unknown device auth returns 401 `authentication_required`, unavailable session storage returns 503 `control_auth_unavailable` with `Retry-After`, and per-device admission is bounded to 20-request burst / 60 per minute. Response `DeviceDashboardSnapshot` wraps snapshot v1 with an owner-scoped monotonic `revision` and strong content ETag `"sha256:<hex>"` over all semantic snapshot fields excluding the volatile `generated_at` timestamp, plus `Cache-Control: private, no-cache`, `ETag`, and `X-Dashboard-Revision` headers. A matching `If-None-Match` (strong, weak, list, or `*`) returns `304` with an empty body and the same revision/ETag.
- Added push delivery on the authenticated control socket: `src/http/control/dashboard.rs` plus `protocol.rs` extensions handle `dashboard.subscribe` with an optional bounded `if_none_match` validator (invalid/unknown payload answers `protocol.error invalid_payload`; re-subscribe within 1 second answers `rate_limited` without closing the socket). The server pushes `dashboard.snapshot` only when the content ETag changes and emits a small `dashboard.unchanged` acknowledgement otherwise, resynchronizing every 60 seconds (`ControlTiming::dashboard_resync`). Snapshot assembly runs off the socket select loop with at most one in-flight task per connection and a bounded 10-second timeout (`ControlTiming::dashboard_sync_timeout`), so heartbeats and commands are never blocked. Device revocation continues to close the socket through the existing registry lifecycle.
- Delivery reuses the shared owner-scoped `DashboardService` over the existing HA/Yandex reads; new `src/dashboard/revision.rs` owns ETag calculation and bounded owner revision tracking, and `DeviceDashboardSnapshot` lives in the versioned model. Payloads retain public card IDs only and never include native HA/Yandex identifiers, tokens, internal URLs, or secrets; server logs contain only request ID, endpoint, status, and revision. The browser dashboard endpoint behavior is unchanged.
- Contract and tests: added OpenAPI path, headers, error responses, `DeviceDashboardSnapshot`/`DashboardSubscribePayload`/`DashboardUnchangedPayload` schemas, WebSocket message sets, and `dashboard_resync_seconds: 60` policy; added canonical golden fixtures `tests/fixtures/device-control/v1/dashboard-{subscribe-client,snapshot-server,unchanged-server}.json` plus README entries. New integration suite `tests/device_dashboard_api/` covers auth/revocation rejection, owner isolation, conditional `304`, monotonic revision/ETag changes, explicit unavailable snapshots, query errors, and per-device quota; control-socket unit tests cover initial snapshot, unchanged acks, changed-section push, invalid payloads, rate limiting, and ETag skip on subscribe; new revision unit tests cover ETag stability across `generated_at` changes, monotonic per-owner revisions, and identifier-free validators. OpenAPI contract tests cover schemas, headers, message linkage, and fixtures; `src/ARCHITECTURE.md` and `docs/service-diagrams.html` were updated.
- Checks: `cargo fmt --check` clean; `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green (352 lib + 4 cleanup + 9 deploy + 12 device catalog + 4 device dashboard + 1 log guard + 21 OpenAPI + 9 personal sync + 12 search + 8 search eval + 6 voice command + 21 voice stream + 15 STT proxy; 31 gated PostgreSQL and 5 gated eval tests ignored); `git diff --check` clean; no secrets added to diff or logs.
- Status: implemented and uncommitted on `feature/esp32-dashboards`; server changes are not deployed. The existing control transport has no HA/Yandex change-event feed, so subscribed sockets detect changed sections at the 60-second resync tick while HTTP conditional polling gives immediate client-driven checks; ESP32 client integration remains DASH-03. Production deployment still requires the DASH-01 allowlist/normalization rollout noted below.

## DASH-01: Shared owner-scoped dashboard read model - 2026-12-18

- Implemented the shared server-side read model in `src/dashboard/` (`model.rs` versioned DTO/limits, `config.rs` server-configurable PC cards, `builder.rs` + `builder/{cards,util}.rs` deterministic normalization, `service.rs` owner orchestration, `tests/`), exposed through owner-only `GET /api/v1/browser/dashboard` (`src/http/dashboard.rs`) with no-store responses and trusted-proxy/browser-cookie checks.
- Extracted shared owner reads: `BridgeStore::read_owner` now returns the internal `OwnerHaRead` with private native sensor IDs for server-side PC classification, while the existing browser overview/weather projections derive from it; `src/integration_reads.rs` adds the owner-scoped `YandexHomeSource`/`read_yandex_devices` shared read (preserving revocation on rejected/stored-invalid tokens). Existing browser HA and Yandex endpoints and the dashboard service all use these shared reads. No native HA/Yandex IDs, tokens, URLs or secrets are serialized.
- Snapshot contract (`DashboardSnapshot` v1): top-level `weather`/`pc`/`home`; each section has `status` (`fresh`/`stale`/`unavailable`), `updated_at`, optional `reason`; weather has current conditions, `forecast_status`, explicit nullable unit object, and at most 3 daily periods; PC/Home have at most 8 cards with stable public IDs, bounded 128-char labels, unit, `quality`, `freshness`, required `source` + `source_label`, optional `group_label`. Cross-source duplicates resolve deterministically (freshness, quality, then Home Assistant on tie) without altering winner provenance. Unavailable/unknown values stay null; no fabricated zeroes.
- PC section defaults to the six curated Glances metrics from the dashboard plan and is configurable via `ROCKSERVER_DASHBOARD_PC_SENSORS` (`alias[:sensor.entity_id]`). HA bridge normalization/validation now accepts `%` sensors with no `device_class` for Glances usage entities (Python `normalization.py` + Rust `validate_sensors`) and carries an optional validated `precipitation_unit`; unknown/unavailable/unsupported values still become valueless. OpenAPI schemas/path, canonical fixtures `tests/fixtures/dashboard/v1/{fresh,stale,unavailable,invalid-native-entity-id}.json`, and contract tests were added.
- Tests cover deterministic fresh fixture equality, stale, unavailable/storage+revoked Yandex, partial, empty, mixed-source provenance and duplicate resolution, over-limit truncation/text/unit bounds, response size independent of total HA entity count, foreign-owner isolation, and route auth boundaries. Live production allowlist still contains only three temperature sensors; percentage CPU/GPU/memory/disk PC cards will remain explicit unavailable placeholders until the operator updates the owner allowlist to the six Glances entities and syncs `normalization.py` to HA. Server changes are uncommitted and undeployed.
- Checks: `cargo fmt --check` clean; `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green (347 lib + 4 cleanup + 9 deploy + 12 device catalog + 1 log guard + 19 OpenAPI + 9 personal sync + 12 search + 8 search eval + 6 voice command + 21 voice stream + 15 STT proxy; 31 gated PostgreSQL tests ignored); Python `unittest` 6/6; `git diff --check` clean. No secrets added.
- Next: DASH-02 device-scoped authenticated snapshot delivery/revision and deployment of the allowlist/HA normalization update.

## DASH-00A: Home Assistant bridge restored and live-verified - 2026-12-18

- Root cause of the `RockServer bridge disconnected; retrying` loop: the HA bridge used `aiohttp` WebSocket protocol heartbeats (`heartbeat=30`), while `src/http/ha_bridge.rs` accepted only `Message::Text` and broke out of its receive loop on the first `Message::Ping` (no pong, no close frame). The connection died at the first ping; a direct probe reproduced it (heartbeat 5 s -> closed 1006 in 5.3 s, no heartbeat -> connection stayed open). Separately, the bridge `state_changed` handler marked `changed` for every HA `sensor.*`/`weather.*` event in UI mode, so the 30 s `changed.wait()` timeout never elapsed and application heartbeats were effectively never sent.
- Earlier `forecast refresh failed` warnings (HA log 2026-12-06) were preceded by HA `Referenced entities weather.forecast_home_assistant are missing or not currently available`; `weather.get_forecasts` itself works on the current HA 2026.9.4 instance and returns 6 daily periods.
- Fixed `home_assistant/custom_components/rockserver_bridge/__init__.py`: filter state events to the server-approved entity selection, schedule application heartbeats on a fixed 30 s wall-clock cadence even under continuous unrelated state events, avoid protocol PING frames, validate the forecast response shape, and log only exception class names. Synced the exact file to `/var/lib/homeassistant/custom_components/rockserver_bridge/__init__.py` on `alex-center` (SHA-256 verified) and restarted HA.
- Saved the owner allowlist through the documented operator path (`ha_bridge_admin provision` on production with the protected Compose environment): `weather.forecast_home_assistant` plus `sensor.192_168_31_77_tctl_temperature`, `sensor.192_168_31_77_edge_temperature`, `sensor.192_168_31_77_amd_gpu_gpu_amd0_temperature` (the fresh Glances entities supported by `normalization.py`; no ordinary HA home sensors exist, and the remaining Glances entities are unsupported units/device classes or unavailable/stale). Provisioning rotated the bridge credential and cleared old observations; the new credential was written into the HA config entry without being printed. The bridge connected at 11:58:19 UTC and remained on one epoch through the 15-minute forecast refresh at 12:13:21 UTC (received 12:13:21.497Z, 6 periods, revision 12, no disconnect warnings in HA log).
- Restarted HA at 12:14 UTC as a reconnect test: new epoch, snapshot revision 1 accepted within seconds, fresh reconstruction of all 3 sensors and weather/forecast. Live browser-API check at 12:15:36 UTC (`GET /api/v1/browser/home-assistant` and `/weather` with a temporary owner session, removed immediately afterwards): `connected=true`, `online=true`, sensors `45–46 °C` `fresh`, weather `cloudy 1.9 °C`, humidity `95 %`, wind `20.2 km/h`, `status=fresh`, `forecast_status=fresh`, 6 daily periods.
- Hardened `src/http/ha_bridge.rs` to answer WebSocket `Ping` with `Pong`, ignore `Pong`, close on `Close`, and reject `Binary` with 1003 instead of treating any non-text frame as a silent break. This server fix is uncommitted and not deployed: the standard OPS-001-D deployment requires a clean committed HEAD and the task leaves changes uncommitted; the live bridge is stable without it because it no longer sends protocol PING frames.
- Checks: Python `unittest` 5/5 passed (including new heartbeat-under-event-churn test); `cargo fmt --check`, strict `cargo clippy --all-targets --all-features -- -D warnings`, full `cargo test` passed (331 lib + 4 cleanup + 9 deploy + 12 device catalog + 1 log guard + 18 OpenAPI + 9 personal sync + 12 search + 8 search eval + 6 voice command + 21 voice stream + 15 STT proxy, 31 gated PostgreSQL tests ignored). `git diff --check` clean.
- Remaining: commit the working-tree changes and deploy the server Ping/Pong hardening in the next normal release; credential rotation/revocation and stale-after-disconnect behavior were not exercised live.

## E10 released; logs, metrics, and per-client limits live on production - 2026-12-17

- Stage E10 was committed as `6d6cd06` («Add bounded metrics, per-client admission limits, and latency stand (E10)»; 44 files) and pushed to `master`; GitHub CI run `50031955291` completed `success` (required Rust checks, commit-SHA image build, Compose readiness smoke). Deployed through OPS-001-D (`status=succeeded`, `readiness=passed`, commit `6d6cd0617a8e19374a9d9ac42a03c8638bda697f`, image `sha256:d7ceb584…`, catalog `2026.08.2-mobile.1` 16,825 stations, seed skipped because the pinned catalog was already ready). The local watcher lost its SSH status check to a transient banner timeout after submitting the detached worker; a read-only `status` check confirmed `status=succeeded`. Release log: `/home/rockserver/logs/deploy-6d6cd0617a8e19374a9d9ac42a03c8638bda697f.log`.
- No new containers, services, schema migrations, or required environment keys: the existing `rock-embedder`, `rock-llm`, and `rock-stt` containers remain healthy, and the optional client-limit overrides are present as empty strings in the container and fall back to the safe defaults.
- Verified live: `rockserver-rockserver-1`, `rockserver-caddy-1`, `rockserver-postgres-1`, `rock-stt`, `rock-llm`, and `rock-embedder` are healthy; `GET /health/ready`, `/health/live`, `/`, and `/api/v1/languages` return 200. `POST /api/v1/search` «rock» (en) returns `total=84`, top «Rock» 0.873 with `RRF 0.873: tags #1, text #1, name similarity #1, vector #64`; ru «включи радио рок» returns `total=26`, «Радио ROKS» 0.663 (`RRF 0.663: tags #8, text #10, vector #9`) and «Наше Радио Классик Рок» 0.643 — the accepted E9 order and scores hold. `GET /api/v1/admin/metrics` without an admin session returns 401 (route present), `GET /api/v1/voice/stream` without a WebSocket upgrade returns 400 per contract, startup logs contain the E10 metrics snapshot and embedding lifecycle `active=16825 covered=16825 processed=0 written=0` with no `ERROR` or panic lines.
- Rollback: the previous verified E9 image `rockserver:sha-cb2f491770f…` remains on the VPS; reverting is a single OPS-001-D deploy of that commit (no schema or env change).

## E10 logs, metrics, and per-client limits — 2026-12-16

- Roadmap stage E10 of `docs/roadmap/ai-provider-architecture.md` is implemented locally (nothing committed): audits 12 and 14 are closed.
- **Audit 14 (no request text in logs):** a full `tracing` audit of the search and voice paths confirmed that no query text, transcripts, terms, or audio reach the logs. A new integration guard (`tests/logs_no_request_text_api.rs`) drives a unique marker through text search, the transcript endpoint, and the voice WebSocket (a fake STT recognizes the marker) and asserts the marker never appears in captured DEBUG-level JSON logs.
- **Audit 12 (metrics):** new `src/metrics/` module — a bounded process-local registry (256 series per metric with overflow collapse; 10 unit tests; no new dependencies). Families: service calls/failures/latency/breaker rejections per service × operation with contract failure reasons (llm `parse_intent`/`parse_command`/`languages`, stt `recognize`/`finalize`/`languages`, embedder `info`/`embed_query`/`embed_stations`); parser fallbacks by language × reason (`error`/`empty_intent`/`missing_terms`) and embedding fallbacks; search stage histograms (parse/embed/repository) plus the total per language and vector/metadata mode; recognition sources (`stt_service` with the service-reported provider/model/fallback via the new `Source` mapping of the STT proxy, `client_claimed` for the transcript endpoint, `unreported` when the service sent no label); embedding-table coverage gauges from `EmbeddingVersionStore::coverage`; per-endpoint search-timeout counters; the voice `commit`→result histogram per session language; rate-limit rejections per endpoint × scope. Export: `GET /api/v1/admin/metrics` behind the admin Bearer session (Prometheus text 0.0.4, in `api/openapi.yaml` and the contract surface test) plus a metrics snapshot in the log every 30 minutes for scraperless operation — no new deployment service.
- **Per-client limits:** `POST /api/v1/search` and the voice API gained a per-client admission layer on top of the process-wide budgets. Anonymous routes scope by `request_rate_limit_scope` (trusted-proxy `X-Forwarded-For` only; direct peers share the fail-closed `direct-peer` bucket — the existing no-forwarded-identity rule is preserved); authenticated routes scope by principal (device id, account user id, deployment bearer). 60-second windows, `rate_limited` with `details.limit_scope=client`, `Retry-After: 60`, 10 000 tracked buckets with spoof-collapse. Env-configurable with safe defaults (search 30/min, voice stream 4/min, voice command 8/min) wired through `.env.example` and `deploy/compose.yaml`.
- **Latency measurements (E10-4) on a disposable stand** (pinned pgvector 18 + `rock-embedder:local`, the 16 825-station snapshot, mixed load of 4 voice sessions + 4 searches, 16 sessions per profile; the offline stand injects the LLM parse delay as a parameter since YandexGPT cannot run locally). «Before» on clean E9 HEAD: fallback (deterministic parse) voice p50 1428 / p95 **1673 ms**, 16/16 results; LLM 3000 ms profile voice p95 3647 ms — inside the 5000 ms voice budget (16/16 results); LLM 4500 ms profile voice p95 5021 ms — **14/16 sessions answer `search_timeout`**; text search p95 3634/6264 ms with zero non-200. «After» on the E10 working tree (2026-12-17): fallback voice p50 1279 / p95 **1483 ms** (search p95 1406 ms), 16/16 results, 0 errors, criterion 2000 ms `met=true`; LLM 3000 ms profile voice p50 3329 / p95 **3612 ms** (search p95 3603 ms), 16/16 results, 0 errors, criterion 5000 ms `met=true`; LLM 4500 ms profile voice p50 5016 / p95 **5021 ms**, results=1 errors=15 (`search_timeout`), search p95 6222 ms (`non_200=0`), verdict 5000 ms budget `met=false` — the tail profile is reported without assertion and marks the production budget boundary requiring an owner product decision. Numeric criteria asserted by the stand (`tests/search_eval/e10_latency.rs`): fallback voice p95 ≤ 2000 ms; LLM-typical voice p95 ≤ 5000 ms.
- **Production finding for the owner (architecture unchanged):** LLM parsing dominates the voice budget — SQL after E9 costs ~150–350 ms on broad queries, and when the real LLM latency reaches ~4.5 s the 5-second voice budget cannot be met without product changes (an LLM-parse cache, an async pipeline, or a larger `DEFAULT_VOICE_COMMAND_TIMEOUT`). The new `service_call_latency_ms` metrics expose the actual provider latency in production and `voice_commit_to_result_ms` shows how close sessions run to the budget; the decision belongs to the owner.
- Verification (2026-12-17, final working tree): `cargo fmt --check` and `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green (446 passed, 0 failed, 31 ignored opt-in PostgreSQL tests) including the new log-leak guard, per-client limit tests, and `openapi_contract` 18/18 with the admin metrics path; `postgres_integration -- --ignored --test-threads=1` 31/31 on the disposable database; the E10 latency stand re-run on the final tree (asserted profiles green, `llm_tail` reported `met=false` as documented) and the E0 full-catalog evaluation re-verified with the gRPC embedder. Stand containers were removed after the measurements.
- Next: owner decision on the voice-budget product options above; stage E11 (final deployment acceptance) after E8a/E8b client stages.

## E9 released; unified RRF ranking live on production — 2026-12-15

- Stage E9 was committed as `cb2f491` (CI green) and deployed through OPS-001-D (`readiness=passed`, image `sha256:ec0f8fcd…`, commit `cb2f491770f…`). No new services or environment keys were introduced: production keeps the existing `rock-embedder`, `rock-llm`, and `rock-stt` containers; only the rockserver image changed, and the release carried the same checksum-pinned catalog (16,825 stations) and database migrations unchanged.
- Verified live through Caddy: `GET /health/ready` = 200. `POST /api/v1/search` «rock» (en) returns `total=84`, all scores within `[0,1]`, reasons in the RRF form, and the vector branch participating (e.g. `RRF 0.873: tags #1, text #1, name similarity #1, vector #64`). The ru spoken command «включи радио рок» returns «Радио ROKS» first (0.663) and «Наше Радио Классик Рок» second (0.643) — exactly the order and scores of the accepted baseline measurements; the negative «как испечь хлеб» answers `total=0`, and the typo «Радио Шансн» resolves through the fuzzy branch (top: Radio Shanson, 0.657).
- Production now serves the accepted E9 quality (owner decision 2026-12-11): unified RRF (k=60) with the 0.35 relevance threshold, scores bounded to `(0,1]`, `total`/`has_more` pagination semantics unchanged from the client's point of view. The pre-E9 0.70/0.30 hybrid and its unbounded metadata scores are gone; the E0 baselines now guard the accepted numbers (`tests/search_eval/e0_semantic.rs`).
- Rollback: the previous verified image `sha256:eda8e3ee…` (commit `89730a0`, E7) remains on the VPS; reverting is a single OPS-001-D deploy of that commit (no schema or env change is needed — migrations are unchanged).


## E9 accepted — unified RRF ranking is the reference — 2026-12-15

- Roadmap stage E9 is complete and accepted (owner decision 2026-12-11): one reciprocal-rank fusion (RRF, k = 60) shared by both repositories. The PostgreSQL statement ranks four candidate branches (tags, full text, name similarity, versioned vectors) and fuses in SQL; Rust recomputes the published score from the same ranks through the shared function, so scores are bit-identical across stores and live in `(0, 1]` on every path. OpenAPI bounds `score` with `maximum: 1` and documents `total`/`has_more`; the contract test asserts the unit interval.
- M counts the branches the query executes (a tags-only device genre request normalizes by its single branch); a word and its transliterations count as one text match (`term_groups`); the relevance threshold (`0.35`, kept as-is by the acceptance decision — see `MIN_RELEVANCE_SCORE`) applies in SQL before LIMIT/OFFSET; equal tag counts order by the station's text-branch strength before station ID (lever L1).
- Identity audits hold: SQL and Rust fusions are bit-identical over four executed-branch sets × 5,000 random rank rows, and both repositories rank one fixture catalog to identical ids, scores, reasons, and totals (`tests/postgres_integration/search_fusion.rs`).
- The E0 regression criterion could not be met by any threshold or tried weighting; the owner accepted the measured quality as the new reference. Baselines re-measured on the accepted build (2026-12-15) and now guarded by the evaluator: metadata — en 0.255/0.362/0.383 (top1/3/5), recall@5 0.358, recall@10 0.417, mrr 0.317, 0 empty, 19/20 non-empty negatives; ru 0.128/0.179/0.282, recall@5 0.269, recall@10 0.436, mrr 0.191, 0 empty, 9/15 negatives. Semantic — en 0.234/0.383/0.426, recall@5 0.401, recall@10 0.438, mrr 0.318, 18/20 negatives; ru 0.256/0.385/0.436, recall@5 0.393, recall@10 0.483, mrr 0.320, 7/15 negatives. Empty answers dropped from 10 to 0 in metadata mode; ru improved across the board; the known costs are metadata-en top-1 (one case) and the semantic-ru mandatory `rank.rs` case «включи радио рокс» (position 11 vs pre-E9 5). The pre-E9 numbers remain recorded in the roadmap's E9 result section.
- Latency, accepted by the owner: the fused statement is ~1.5–2× slower than the pre-E9 one on broad queries on this box (EXPLAIN: en spoken 163→347 ms, ru spoken 140→322 ms, ru exact 74→163 ms; semantic ru spoken 220→397 ms; ~76–90 ms of the broad ones is JIT compilation). The ANN branch plans as a sequential scan over `station_embeddings_v1` (~3 ms at 16,825 stations); no index forcing.
- A candidate with only a vector vote (1/M) stays behind the threshold, as pure semantic hits did before E9.
- Rollback: revert of the working tree (nothing was committed).

## E7 released; STT service live on production — 2026-11-30

- Stage E7 was committed as `89730a0` (CI green) and deployed through OPS-001-D (`readiness=passed`, image `sha256:eda8e3ee…`). The `rock-stt` service (image `rock-stt:sha-9fab628`, 256 MiB, 0.5 CPU) runs on the VPS attached to the internal `rockserver_database` network (alias `stt`) plus the egress-enabled `rockmodules-egress` network for SpeechKit; its container-only env file `/opt/rockserver/stt.env` (root 0600) carries `ROCK_MODULES_TOKEN` and `YANDEX_SPEECHKIT_API_KEY`/`YANDEX_SPEECHKIT_FOLDER_ID` with the shared folder key values; `release.env` (backed up before the change) gained `ROCKSERVER_STT_ADDR=stt:8083` and the shared service token.
- Verified live: a real ru voice session through the public WebSocket — `ready` → final transcript «Включи спокойный джаз» → ranked stations (top: Радио Джаз 89,1 FM); an en session recognized "Play some rock music" and completed with ranked stations. Text search, the transcript endpoint, and `/api/v1/languages` (en+ru with the STT `Languages` contribution) all answer through Caddy; rockserver logs contain zero transcript texts; the service breaker never opened; memory headroom ~1.0 GiB.
- Known production characteristic (pre-existing, outside E7 scope): the voice-command search boundary is five seconds while a full LLM-parse + search pass on the single-core VPS takes ~4–6 s under load, so voice sessions and the transcript endpoint intermittently answer `search_timeout` — the same behavior existed in E6; the E9/E10 latency work owns it.
- Rollback: `ROCKSERVER_STT_ADDR` is one key in `release.env` — emptying it (or stopping `rock-stt`) returns voice to `speech_provider_unavailable` with text paths unaffected; the previous verified image `0aabf43` remains on the host.

## E7 STT service client and voice proxy — 2026-11-30

- Stage E7 of the AI provider roadmap, implemented as described below; audits and negative scenarios are covered by the new `voice_stt_proxy_api` suite. The public voice WebSocket now proxies every session to the neural STT service (`stt.v1`, proto vendored from `rockmodules` `9fab628`); rockserver calls no speech recognizer itself and carries no SpeechKit credentials. Public voice limits stay in rockserver and are enforced before the service; service failures map onto the existing public voice error codes (no new codes); the breaker follows the LLM rule (transport failures and deadlines only).
- `recognizer_mode` is deprecated and ignored: the service selects the recognition mode per communication language. Behavior change for `streaming_v3` clients: no interim transcripts for ru/en (buffered provider) — only the final after commit. Interim transcripts are forwarded when the service's provider streams them.
- Three input forms are in place: audio (proxy), ready text (`POST /api/v1/voice/command`, logged as `client_claimed`), ready command (only `voice.command` on the authenticated device-control channel, validated as untrusted data, logged as `client_claimed`, max 4 in flight per connection). The public voice WebSocket still rejects structured commands.
- Language intersection now includes the real STT `Languages` poll (`SttLanguageSource`).
- Known limitations: with the STT status `Unknown`, only `en` is published, so voice sessions without an account language setting resolve to English until the next successful poll; source labels are log fields only (metrics by source are E10); the 2 MiB byte limit is unreachable at 16 kHz mono (the 60 s limit fires first, unchanged).
- Verification (2026-11-30, local): `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test` clean — 295 lib unit tests, `voice_stream_api` 21, `voice_stt_proxy_api` 15, `voice_command_api` 6, `openapi_contract` 18, other suites green; async voice suites repeated five times without flakiness; `deploy/tests/ops-001-d-tests.ps1` and `deploy/verify-compose.ps1` pass. PostgreSQL integration tests ignored (no test database; no SQL changed).

## E6 released; LLM service live on production — 2026-11-16

- Stage E6 was committed as `0aabf43` (CI green) and deployed through OPS-001-D (`readiness=passed`, image `sha256:44b2d423…`). The `rock-llm` service (image `rock-llm:sha-6758e18`, 256 MiB) runs on the VPS attached to the internal `rockserver_database` network (alias `llm`) plus a separate egress-enabled network for the Yandex API — the first bring-up had it on the internal network only, which blocked provider calls (`providers_unavailable` in 12 ms); `release.env` carries `ROCKSERVER_LLM_ADDR=llm:8082` and the shared service token. A leftover runtime check in the service ("model must be pinned and cannot be 'latest'") contradicted the owner decision and crashed the first container; it was removed in rockmodules `6758e18` with two regression tests that build routes from the real provider files.
- Verified live: search now runs through the gRPC LLM path end-to-end — «рок на немецком» returns Deutsch-Rock stations with hybrid scores (explicit de filter from the service parse), en hard-rock and ru voice-style queries answer; the fallback contract fired correctly during the egress incident (deterministic degradation, no breaker opening); `/api/v1/languages` publishes en+ru with the LLM `Languages` contribution; service logs contain zero request texts; memory headroom ~694 MiB. Superseded images removed (kept `0aabf43` current and `d281ed5` rollback pairs, LLM `6758e18`, embedder). Embedded YandexGPT is fully gone from rockserver.

## E6 LLM gRPC client, fallbacks, and embedded YandexGPT removal — 2026-11-15

- Stage E6 of the AI provider roadmap is implemented locally (nothing committed). Audits #9 and #10 are closed.
- Key deliverables:
  - **Vendored Schema & Code Generation:**
    - `proto/llm/v1/llm.proto` vendored from `rock-llm-service` commit `dfb9a76` (SHA-256 recorded in `proto/README.md`).
    - `build.rs` compiles `llm/v1/llm.proto` alongside `embed/v1` and ErrorInfo.
    - `src/grpc.rs` exposes generated Rust module `grpc::llm::v1`.
  - **gRPC LLM Provider (`src/providers/llm/`):**
    - Configured via `ROCKSERVER_LLM_ADDR`, `ROCKSERVER_LLM_TOKEN`, and optional timeout overrides (`ROCKSERVER_LLM_INTENT_TIMEOUT_MS`, `ROCKSERVER_LLM_COMMAND_TIMEOUT_MS`, `ROCKSERVER_LLM_INFO_TIMEOUT_MS`).
    - Absence of address defaults cleanly to deterministic parsing without startup errors; address without token fails fast at startup.
    - Modular design (< 400 lines per file): `config.rs`, `error.rs`, `traits.rs`, `mapping.rs`, `client.rs`, `provider.rs`, `language_source.rs`, `mod.rs`, `tests.rs`.
    - Circuit breaker (`CircuitBreakerPolicy` 5 failures / 30s) strictly enforces contract rules: service transport/deadline failures trip the breaker, while provider-side degradation (`providers_unavailable`, `model_not_loaded`) and validation errors (`invalid_model_output`) do NOT trip the breaker.
    - Taxonomy retry: on `unknown_taxonomy_version`, client retries exactly once with `taxonomy = prompt_tags()` if remaining deadline >= 500 ms. On `taxonomy_version_conflict`, fails immediately without retry.
    - Language and country hint mapping: strictly enforces client rules (explicit language markers, quotes in query, preposition required for countries, negation rejection, multiple country/language veto, adjective veto).
  - **Search & Voice Fallbacks:**
    - `LlmQueryParser` delegates to `LlmService::parse_intent` and falls back cleanly to `DeterministicQueryParser` on failure or when unconfigured.
    - Filter loss fix (finding E0 #4): in `src/search/service.rs`, when `terms` and `tags` are empty, accepted `country_code` is preserved upon deterministic substitution.
    - `LlmCommandInterpreter` delegates to `LlmService::parse_command` and falls back to `DeterministicCommandInterpreter` with language-module dictionaries. Rescues local basic commands on `unknown` model verdicts. Volume phrases («громче», "set volume to 50") pass end-to-end through deterministic fallback.
  - **Language Intersection Integration:**
    - `LlmLanguageSource` connected to `LanguageIntersectionService` for real periodic polling of LLM loaded languages. STT remains unconnected stub until E7.
  - **Embedded Provider Removal:**
    - `src/providers/yandex_llm.rs`, `src/providers/yandex_llm/`, `tests/yandex_llm_live.rs`, `src/search/llm.rs` deleted.
    - `YANDEX_LLM_*` variables removed from `.env.example`, `compose.yaml`, `deploy/ops-001-d.psm1`, and `deploy/remote-ops-001-d.sh`.
    - `grep -ri yandex_llm src/ tests/` confirmed empty.
    - Production startup order for LLM service documented in `deploy/README.md`.
- Verification:
  - `cargo fmt --check` clean.
  - `cargo clippy --all-targets --all-features -- -D warnings` clean.
  - `cargo test` passing (264 lib unit tests + all integration test suites; >350 tests green).
- Next steps: Stage E7 (STT service & voice proxy).

## E5 language modules, languages list API, and communication language chain — 2026-11-15

- Stage E5 of the AI provider roadmap is implemented locally (nothing committed).
- Key deliverables:
  - **Schema and language files (`languages/<code\>.yaml`):**
    - JSON Schema draft 2020-12 in `languages/schema.json` validating format_version, code (= file basename), display_name, lexical rules (stop_words, negations, explicit_station_languages, country_names, nationality_modifiers, citation_station_names), and commands dictionary (unsupported, set_volume, stop, resume, add_favorite, volume_up, volume_down, play_genre).
    - Fully quoted YAML strings in `ru.yaml` and `en.yaml` preventing YAML 1.1 pitfalls.
    - Modules authored in `C:\repos\rockmodules\languages\` and vendored in `languages/` (`README.md` with SHA-256 digests). Configurable at runtime via `ROCKSERVER_LANGUAGES_DIR`.
  - **Loader and validation (`src/languages/`):**
    - Read strictly once at startup (`LanguageRegistry::load_from_dir`), no hot reloading (language change = coordinated release).
    - Strict validation: invalid module disables the language with an error log; other valid languages remain operational. Base language `en` must be valid.
    - Code organized into bounded modules < 400 lines: `schema.rs`, `loader.rs`, `translit.rs`, `registry.rs`, `intersection.rs`, `resolution.rs`, `mod.rs`, `tests.rs`.
  - **Lexical and command equivalence:**
    - Hardcoded lexical rules in `src/search/query.rs` (reduced to ~360 lines) and explicit broadcast language markers in `src/search/language.rs` replaced with delegates to `LanguageRegistry`.
    - `DeterministicCommandInterpreter` and basic command candidate checks in `src/voice/command.rs` (modularized into `deterministic.rs`, `tests.rs`, reducing `command.rs` to 347 lines) take command vocabulary from the language module.
    - All existing search query and voice command tests pass without changing expectations.
  - **Languages list API and intersection (`GET /api/v1/languages`):**
    - Returns sorted list of available communication languages `{languages: [{code, display_name}]}`.
    - Evaluates contract intersection: `rockserver ∩ LLM ∩ STT`.
    - Implements `en` exception: valid English in rockserver is published even before neural services are connected or when they fail.
    - Unconnected services (pre-E6/E7) do not block rockserver-valid languages.
    - Polling retry pause logic implemented for unknown/unresponsive service status.
  - **Communication language chain and account setting:**
    - Migration `0031_add_account_language.sql`: added `language varchar(8)` column to `users`.
    - Authenticated endpoints `GET /api/v1/account/language` and `PUT /api/v1/account/language`. Validates that language is in `published_languages()`, or resets to `null`.
    - Resolution chain: account setting (if authenticated and present) → request language / request locale mapping → fallback to `en`.
    - Explicit separation: communication language controls lexical parsing and command dictionary, and **does not filter stations** (station language filtering remains based on explicit query markers).
  - **OpenAPI & Contract Verification:**
    - Updated `api/openapi.yaml` with `/api/v1/languages`, `/api/v1/account/language`, and schemas.
    - Updated contract tests in `tests/openapi_contract/surface.rs` (17 tests passing).
- Verification:
  - `cargo fmt --check` clean.
  - `cargo clippy --all-targets --all-features -- -D warnings` clean.
  - `cargo test` passing (265 lib unit tests + integration test suites).
- Next steps: Stage E6 (LLM service, client, fallbacks).

## Production vector fill completed; slow-host deadline overrides — 2026-11-15

- The first production fill of `station_embeddings_v1` stalled at 16 384/16 825 for two reasons found in the logs: 249 stations had `fields_hash IS NULL` (migration 0030 adds the column without a backfill and the E3 deploy skipped the catalog import via the current-release marker, so nothing ever wrote their hashes), and single-core batches of 64 stations were hitting the default 30 s batch deadline — the client cancelled them (`code=Cancelled`), the service breaker cycled, and the vector branch degraded intermittently on live queries. Fixes: one idempotent `catalog_seed` run backfilled every `fields_hash` (NULL count now 0); commit `d281ed5` passes `ROCKSERVER_EMBEDDER_QUERY/BATCH/INFO_TIMEOUT_MS` into the production service and `release.env` sets the batch deadline to 120 s for this host.
- After redeploying `d281ed5` (OPS-001-D, `readiness=passed`), the lifecycle reached full coverage in about three minutes — `active=16825, covered=16825`, "embedding lifecycle completed" — with no breaker cycles since. Live semantic search verified through Caddy: en hard-rock probes return hybrid scores, the German semantic probe answers, and the ru voice-style query works (its >1 scores are the pre-E9 metadata scale, not a regression). Superseded release images were removed (kept `d281ed5` current and `d269e93` rollback pairs plus the embedder image); ~8.9 GiB free on the VPS.

## E4 database taxonomy with contract versioning and cache — 2026-11-15

- Stage E4 of the AI provider roadmap is implemented locally (nothing committed). Audit #10 is closed: the controlled genre taxonomy is loaded from PostgreSQL (`genre_hierarchy`, migration 0006) with in-memory TTL caching and contract versioning, and divergence with the static fallback is verified on a disposable database.
- Key components:
  - Canonical taxonomy version: implemented `taxonomy_version(tags)` (`src/search/taxonomy/version.rs`) strictly following §5.1 of `contract.md`. Tags are sorted lexicographically by UTF-8 bytes, formatted as a compact JSON array without whitespace, hashed using SHA-256, and formatted as `"sha256:<hex>"`. The fixed contract test vector `["rock", "jazz", "blues"]` matches `sha256:9ce0dd764d87a64be0c744d49c8c7fb39c059603649e1b0b42fc4f184d90a436` bit-for-bit with rockmodules. `GenreTaxonomy` calculates and exposes its version via `.version()` / `.taxonomy_version()`.
  - Non-per-query caching & TTL: implemented thread-safe `TaxonomyCache` (`src/search/taxonomy/cache.rs`) in `SearchService` with configurable TTL (default 300 s / 5 min via `ROCKSERVER_TAXONOMY_TTL_SECS`). Eliminates per-query database round-trips: repeated queries read from memory under read locks in sub-microsecond time. Proven by unit test `cache_avoids_per_query_database_hits` with atomic query counting. On database failure, graceful degradation falls back to `CANONICAL_TAGS` (`GenreTaxonomy::builtin()`) with explicit source (`db` vs `fallback`) and version logging.
  - Deterministic prompt tag selection: `genre_hierarchy` has 1,646 entries (too large for LLM enum schemas and exceeding the contract limit of ≤ 150 tags). `select_prompt_tags` (`src/search/taxonomy/selection.rs`) selects all canonical root genres (`parent_tag IS NULL`: 28 genres, including moods) plus intermediate branching category genres that have subgenres (43 genres, such as `house`, `techno`, `death metal`, `alternative rock`), while filtering out leaf subgenres (e.g. `mexican meditation`) which remain in PostgreSQL for post-filtering and ancestor broadening (`ancestors`/`broaden_tags`). On the migration 0006 catalog, this yields exactly 71 tags, well within the 150-tag limit.
  - Modularity: decomposed `src/search/taxonomy.rs` (previously 433 lines) into focused submodules < 400 lines each (`mod.rs`, `version.rs`, `selection.rs`, `cache.rs`, `builtin.rs`, `tests.rs`).
- Verification:
  - `cargo fmt --check` clean.
  - `cargo clippy --all-targets --all-features -- -D warnings` clean.
  - Unit tests: 24 tests in `src/search/taxonomy::tests` + 4 in `src/search::tests::taxonomy` + full `cargo test` (249 unit tests + integration suites) passing.
  - PostgreSQL integration: executed against disposable Docker database (`rockserver-srch011-eval-8bdc1608`). Confirmed DB taxonomy loads 1,646 canonical tags, computes version `sha256:87923b777b4f5f2bd234950d6e192d3bdc5b541ebe192d5ee81cfb8e275a23c5`, selects 71 prompt tags, and expectedly diverges in count from the 43-tag static fallback.

## E3 released; embedder live on production — 2026-11-14

- E3 (`Remove the local ONNX embedding path`) was committed and pushed with green CI, followed by two deployment-wiring commits: the production compose now passes `ROCKSERVER_EMBEDDER_ADDR`/`ROCKSERVER_EMBEDDER_TOKEN` into the service, and a stale `embedding_backfill` override in `compose.production.yaml` (left over from E3 — it made the merged compose invalid and failed the first deploy attempt at validation) was removed with a hardened `deploy_security` invariant covering the production override.
- Production bring-up of the vector path: the `rock-embedder:sha-6284631` image (built from `rock-llm-service` main) was shipped to the VPS and runs as `rock-embedder` on the internal `rockserver_database` network (alias `embedder`, pool 1, one intra thread, 1200 MiB limit, healthy); `release.env` carries `ROCKSERVER_EMBEDDER_ADDR=embedder:8080` and a generated token (not owner.env keys, so they survive redeploys). rockserver was then released as `d269e93…` through the standard OPS-001-D flow — `readiness=passed`, all containers healthy, and the startup lifecycle immediately began filling `station_embeddings_v1` through live gRPC batches (`embed_stations` with correlation ids in the embedder log). Fill progress on the single-core VPS is roughly 180 rows/min (full 16 825 expected within ~1.5 h; the sqlx "slow statement" warnings during batch inserts are the 1 s alert threshold on a busy box, not errors). Public `/api/v1/search` answers normally during the fill; memory headroom remains (≈800 MiB available).
- Cleanup: the now-unused 487 MiB ONNX asset directory was deleted from the VPS, superseded release images and staging leftovers removed (kept: current `d269e93` pair, previous `afaa457` rollback pair, embedder image). The legacy `station_embeddings` table stays in place until manual removal after an observation period, as planned. The first deploy attempt failed safely at compose validation — production never left the previous release during that attempt.

## E3 removal of local ONNX embedding path and classifier — 2026-11-14

- Stage E3 of the AI provider roadmap is implemented locally (nothing committed). Audits #4 and #5 are closed: the local ONNX Runtime embedding path, the `SemanticLanguageClassifier`, and all related assets and configurations are removed from rockserver.
- Code removed:
  - `src/providers/onnx_e5.rs`, feature `onnx-local` in `Cargo.toml`, and optional dependencies `ort`, `ndarray`, `tokenizers`. Dependency tree reduced by 11 transitive crates; `Cargo.lock` cleaned. Unused `src/providers/deterministic_embedding.rs` deleted.
  - `SemanticLanguageClassifier` and its diagnostic logs (SRCH-004 branch: `src/search/semantic_filters.rs`, `tests/search_language_eval.rs`, `ROCKSERVER_SEMANTIC_PROVIDER=onnx-e5-local`; `with_providers_and_language_classifier` constructor simplified to `with_providers`; public search trait contracts preserved).
  - Legacy `PostgresEmbeddingStore`, `station_documents`, `upsert_embedding`, `EmbeddingBackfill`, and all code operating on the old `station_embeddings` table: `src/persistence/embedding_postgres.rs`, `src/search/embedding_release.rs`, `tests/postgres_integration/embedding_backfill.rs`, and `tests/onnx_e5_live.rs`. Migrations 0004/0005/0027/0028 remain unchanged in sqlx history.
  - Environment variables removed from config and `.env.example`: `ROCKSERVER_SEMANTIC_PROVIDER`, `ROCKSERVER_ONNX_MODEL_PATH`, `ROCKSERVER_ONNX_TOKENIZER_PATH`, `ROCKSERVER_ONNX_INTRA_THREADS`, `ORT_DYLIB_PATH`.
- Evaluator:
  - ONNX mode in E0 evaluator removed (`ROCKSERVER_SEARCH_EVAL_WITH_ONNX`, `tests/search_eval/format_experiment.rs`, `e0_onnx_fill`, SHA-256 file helpers). Evaluator docs updated: semantic E0 evaluations run solely through the gRPC embedder service (`tests/search_eval/e0_semantic.rs`), which was proven bit-for-bit identical to the recorded baseline in E1/E2.
- Deployment chain:
  - `deploy/compose.yaml`: removed `embedding_backfill` service, ONNX volume mount `/opt/rockserver/assets/onnx`, and ONNX environment variables.
  - `deploy/remote-ops-001-d.sh`: removed `download_onnx` function, requirement for `onnx-assets.json`, and ONNX variables from owner.env allowlist.
  - `deploy/ops-001-d.ps1` and `deploy/ops-001-d.psm1`: removed `onnx-assets.json` bundling, `Test-Ops001DOnnxManifest`, and ONNX environment injection. Deleted `deploy/onnx-assets.lock.json`.
  - Updated `deploy/tests/ops-001-d-tests.ps1` and `tests/deploy_security.rs` with new invariants (9 tests passing).
  - Deployment note recorded in `deploy/README.md`: deploying to production without a running embedder service (rockmodules) puts the server in safe metadata-only mode.
- Verification:
  - `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and full `cargo test` clean and green (without any `onnx-local` feature).
  - Grep check for `\bonnx`, `\bort_`, `ORT_DYLIB` returns 0 matches in code, tests, deploy scripts, and `.env.example` (excluding sqlx migrations).
- Next steps: Stage E4 (taxonomy from DB).

## E2 embedder client, versioned vectors, deterministic ANN — 2026-11-14

- Stage E2 of the AI provider roadmap is implemented locally (nothing committed). rockserver now speaks to the embedding service over gRPC: the `embed.v1` schema (plus the reduced `google.rpc` ErrorInfo schema) is vendored in `proto/` from rock-llm-service commit `6284631` (SHA-256 in `proto/README.md`) and compiled by `build.rs` via tonic-prost with a vendored protoc. The client (`src/providers/embedder/`) sends the bearer token in `authorization` plus a correlation id, applies grpc-timeout deadlines (query 300 ms / batch 30 s / info 5 s, overridable), runs one contract breaker per service (5 failures → 30 s, reused `CircuitBreaker`), classifies errors by `ErrorInfo` reason without parsing messages (service-refused answers do not open the breaker), and rejects responses carrying a foreign API version. `ROCKSERVER_EMBEDDER_ADDR` absent means the no-vectors mode (not a startup error); an address without `ROCKSERVER_EMBEDDER_TOKEN` fails fast. Unit tests run against an in-process tonic server; no network in unit tests.
- Storage: migration `0030` adds `stations.fields_hash` (SHA-256 of the canonical serialization of the fields sent to the service: `name`, tag count, tags, `language`, `country_code` joined with NUL — impossible inside PostgreSQL `text`, so boundaries are unambiguous; the format is pinned by a unit test with an independently built string) and the versioned `station_embeddings_v1` table (`station_id` PK → stations ON DELETE CASCADE, `embedding vector(384)`, `fields_hash`, `created_at`, HNSW cosine). Migrations create no rows; the startup lifecycle (`EmbedderLifecycle`, spawned after the HTTP server starts — readiness never depends on it) does Info with 1…30 s backoff → advisory lock on a dedicated connection (released on disconnect; a second lifecycle waits — tested) → `ensure_table` with schema verification (wrong dimension/PK/missing valid HNSW keeps the no-vectors mode with an error log — tested) → enables the vector branch without waiting for full coverage → backfills pending stations in batches of ≤64 with RPCs outside transactions. A vector row is written only while the station's `fields_hash` still matches the sent one (import race — tested); legacy NULL hashes are stamped on first embed; field changes re-embed on the next pass (tested). Imports now write `fields_hash` and never touch vector tables (tested); the old SRCH-009/010 release gate in `main.rs` is gone (superseded by the no-vectors startup mode). `backfill_embeddings --version N` fills a table manually (staging v{N+1} leaves v{N} intact — tested, audit 8).
- Search ANN branch reads `station_embeddings_v1` joined by matching `fields_hash` and orders candidates `distance ASC, station_id ASC` — the E0 nondeterminism finding is closed (identical reruns produce identical lists: en 47/47, ru 39/39; the strict assertion is back in the evaluator). Honest plan fact, recorded for E9: the pure kNN query uses the `station_embeddings_v1_hnsw_cosine_idx` index (asserted in the evaluator EXPLAIN), but in the full search the two-key tie-break forfeits the index-ordered path and at 16 825 stations the planner picks a bounded seq scan + top-N sort (vector scan 6.5 ms, whole query 127 ms; the fields-hash join is also costed down to rows≈1). Quality is unaffected: the production candidate branch matches exact top-200 with recall 1.0000@10/@100 in both languages; the pure HNSW kNN shape at default `ef_search=40` measures 0.866/0.910 recall@10 and ≈0.43@100, quantifying what E9 must tune if the index path returns.
- Acceptance runs on a disposable pinned pg18 container and the local `rock-embedder:local` image (16 825 vectors over gRPC in 233 s; a second run filled the same table from local ONNX in 249 s — the two modes produced **identical** quality metrics): vs the E0 semantic baseline — en `top1 0.277→0.298, top3 0.404→0.426, top5 0.447→0.468, recall@5 0.385→0.406, recall@10 0.449→0.470, mrr 0.342→0.359, empty 0→0` (all at least baseline; the deterministic tie-break no longer loses duplicates at the candidate boundary), ru exactly at baseline (`0.205/0.256/0.308/0.269/0.359/0.250/0`); negatives en 18/20, ru 5/15 — unchanged. The regression criterion (recall@5/MRR ≥ baseline − 0.02, no new empties, top-k not worse) is asserted by the evaluator in both semantic modes. PostgreSQL integration suite: 28/29 on a clean disposable database — the one failure is the pre-existing `migrations::postgres_migrations_seed_search_and_readiness` isolation quirk (passes alone on a clean database, same as before E2).
- Production enablement of the v1 path is a separate deployment step, documented in `deploy/README.md`: start the embedder container first (rockmodules `compose.embedder.yaml`, pool 1), then run rockserver with `ROCKSERVER_EMBEDDER_ADDR` and drop the ONNX provider env — not performed in this task. The legacy `embedding_backfill` compose service is left as-is until E3. Known open items: relevance threshold (E0 finding 2, E9), rank.rs cases unchanged, ONNX/`onnx-local` untouched until E3.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, full `cargo test` (333 passed, 28 binaries) green; disposable containers removed after the runs.

## CI readiness smoke repair — 2026-11-14

- The GitHub Actions smoke has been red in practice since 2026-10-25: earlier runs died at compile/clippy stages, and the run for `924728d` (first to reach the smoke after the E1 toolchain/clippy work) failed there. Root causes reproduced locally: `docker compose up --wait` starts the `catalog_seed` and `embedding_backfill` one-shots in parallel, and their concurrent upserts (stations vs. `station_embeddings` with FK) deadlock on PostgreSQL (`deadlock detected` in the postgres log); additionally `embedding_backfill` requires verified ONNX assets that CI runners do not mount ("local E5 model file is missing"). Production is unaffected — `remote-ops-001-d.sh` always runs the one-shots sequentially. The smoke now mirrors that production order: `up --wait postgres`, then `run --rm catalog_seed`, then `up --wait rockserver caddy`, readiness via Caddy; `embedding_backfill` stays out of CI (no assets, service is metadata-only there). Verified locally end-to-end with the same compose files: 16 825 stations imported, no deadlock, all containers healthy, `readiness=200`. CI on GitHub is the final gate for this change.

## E1 modules service + Rust 1.100.0 — 2026-11-13

- Stage E1 of the AI provider roadmap is implemented in the `rock-llm-service` repository (`C:\repos\rockmodules`, branch `main`, nothing committed there yet): a shared library (bearer token via `ROCK_MODULES_TOKEN`, correlation ID, native gRPC deadline handling, 5→30 s breaker, `ErrorInfo`-based error codes, `grpc.health.v1`, Prometheus `/metrics`, config, taxonomy hash with the fixed test pair) and the embedding service as gRPC package `embed.v1` (`rpc Info/EmbedQuery/EmbedStations`). By the owner's decision of 2026-11-13 **all module services speak gRPC** (the public RockCast/web HTTP API of rockserver is unchanged); the contract was rewritten accordingly (`rock-llm-service/docs/contract.md`, gRPC edition) and E2/E6 sections of this roadmap now reference the gRPC client.
- Compatibility with `onnx-v1` was verified **bit-for-bit**: golden fixtures computed by rockserver's own `onnx_e5` code (`master` `43eb468`, pinned assets, ort 2.0.0-rc.13 / tokenizers 0.22.2) on 20 snapshot stations + 20 ru/en E0 queries match the new service's vectors exactly (also token ids and the built station text vs `searchable_text`). Consequence recorded in the roadmap: `vector_version` stays `"onnx-v1"`, the existing 16 825 production embeddings are not recomputed.
- Both repositories moved to **Rust 1.100.0** (`rust-toolchain.toml` in each; the deployment builder image is now `rust:1.100.0-bookworm@sha256:ade39a71…`). rockserver needed two small fixes for the new clippy (`result_large_err`: boxed the `Err` of private helpers `ha_bridge/read.rs::owner` and `http/relay.rs::station_access`). Checks on 1.100.0: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, full `cargo test` — all green (322 tests passed, 27 binaries).
- Embedder deployment facts (measured locally): image with model+tokenizer+ORT inside (assets fetched at build time per SHA-256 lock file), container healthy under `--network none`, compose fragment with internal-only network healthy; idle memory 896 MiB with session pool 2 (794 MiB with pool 1, ~+100 MiB per session), peak 974.8 MiB under 4×15 batches of 64 stations within the 1200m limit — pool 1 is recommended for the shared 2 GiB server. Note for future dependency updates: a fresh resolution of rockserver's manifest pulls ort 2.0.0-rc.15 with a changed API; keep the rc.13 pin.

## PostgreSQL 18 production migration and release af aa457 — 2026-11-13

- Released commit `afaa457027b32fe738f2d91a9d4899b71680e973` to rockplatform.win, moving production PostgreSQL from 17.10 to 18.7 (pgvector 0.8.7). Procedure per `deploy/README.md`: a live `pg_dump --format=custom` (37.7 MB, SHA-256 `80e15667…`) was copied off-VPS and rehearsed locally with `deploy/restore-rehearsal.ps1` into a disposable PostgreSQL 18 container — restore plus app readiness passed (the rehearsal script needed a committed fix to pass `ROCKSERVER_TRUSTED_PROXY_TOKEN`). During the maintenance window the 17 stack was stopped, the old volume was archived (`/opt/rockserver/backups/pg17-volume-20261113.tar.gz`, SHA-256 `1e14b92f…`), and PostgreSQL 18 image turned out to **require** mounting the data volume at `/var/lib/postgresql` instead of `/var/lib/postgresql/data` (18+ uses major-version subdirectories; the old mount is rejected) — fixed in both compose files, committed and verified locally before use. A fresh 18 cluster was initialized and the dump restored: 16 825 active stations, 16 825 embeddings, 29 migrations, all account/device/HA rows present. The official `ops-001-d.ps1 -Action deploy` then succeeded (`readiness=passed`, image `sha256:adc95b68…`); one earlier submission attempt failed on a transient SSH banner timeout and was safely resubmitted. Post-release checks: `/health/ready` HTTP 200, container reports `PostgreSQL 18.7`, and public `/api/v1/search` returns ranked semantic results for both en and ru queries.
- Cleanup afterwards removed the unused PostgreSQL 17 image, every superseded `rockserver`/`rockserver-caddy` release image except the current (`afaa457…`) and previous (`e593879…`) rollback pair, dangling images, the leftover `/tmp` staging directory, and old deploy status/log files; disk usage dropped from 12 GB to 8.5 GB. The migration rollback artifacts are deliberately kept: the pre-migration dump (also stored off-VPS) and the archived 17 volume under `/opt/rockserver/backups/`; they can be removed manually after an observation period. Nothing else in progress.

## E0 reference sets and quality baseline — 2026-11-13

- Stage E0 of the AI provider roadmap is implemented locally. New evaluator `tests/search_eval/e0_full_catalog.rs` imports the checksum-pinned full release (`2026.08.2-mobile.1`, SHA-256 `ad469d40…`, 16 825 stations) into a disposable PostgreSQL 18 container and measures Top-1/3/5, Recall@5/10, MRR, empty answers and latency per language/category over reference sets from `tests/fixtures/search_eval_e0_full_catalog.json` (en 47+5 paraphrase+20 negative cases, ru 39+5+15; all 54 unique `station_id` labels verified offline against the snapshot; the two `rockcast/src/voice/rank.rs` cases are asserted present). Metadata-only baseline (deterministic; two full runs produced identical quality metrics): en `top1=0.277 top3=0.298 top5=0.340 recall@5=0.314 mrr=0.295 empty=10/47`, ru `top1=0.077 top3=0.154 top5=0.231 recall@5=0.205 mrr=0.129 empty=10/39`. Semantic baseline with local E5 (16 825 embeddings in ~380 s): en `top1=0.277 top3=0.404 top5=0.447 recall@5=0.385 mrr=0.342 empty=0`, ru `top1=0.205 top3=0.256 top5=0.308 recall@5=0.269 mrr=0.250 empty=0`.
- Findings recorded in the roadmap: the ANN candidate selection is order-unstable on equal distances (4/47 en queries changed their top-10 tail between identical passes; the final `ORDER BY score DESC, id ASC` is fine — the candidate CTE is not); the semantic branch removes empty answers but answers 18/20 en negative queries (no relevance threshold); mood/synonym/language_country/semantic_probe categories stay at 0.000 even with vectors; the server currently fails both `rank.rs` cases («включи радио рок» — expected station outside top-10, «включи радио рокс» — rank 5), confirming RC2 stays blocked until server-side ranking fixes it.
- Checks: `cargo fmt --check`, strict all-feature Clippy and full `cargo test` (27 test binaries, no failures) passed; the E0 evaluation itself ran twice per mode against a disposable `pgvector/pgvector:pg18` container that was removed afterwards. Proposed regression criterion (recall@5/MRR not below baseline − 0.02, no new empty answers, rank.rs cases not worse) awaits owner approval; sets and criterion go to external review. Nothing committed.

## PostgreSQL 18 image switch — 2026-11-13

- Pinned database image moved from `pgvector/pgvector:pg17@sha256:7ae6051e…` (PostgreSQL 17.10) to `pgvector/pgvector:pg18@sha256:38681dc6…` (PostgreSQL 18.7, pgvector 0.8.7, same Debian `pgdg12` base family) in `deploy/compose.yaml` and the `deploy/restore-rehearsal.ps1` default; the development `compose.yaml` moved to the floating `pgvector/pgvector:pg18` tag and `docs/architecture.md` now says PostgreSQL 18. Verification: both compose files pass `docker compose config`; a disposable pinned-image container reports `PostgreSQL 18.7` and accepts `CREATE EXTENSION vector` (0.8.7); the full `postgres_integration` suite on a clean disposable PostgreSQL 18 database passed 24/25 with one failure, and the **identical** result (24 passed / 1 failed, same test) was reproduced on a clean disposable PostgreSQL 17 container — the failing `migrations::postgres_migrations_seed_search_and_readiness` is a pre-existing suite isolation quirk (earlier serialized tests insert extra stations that push the seeded `rock-antenne` out of the `rock` top-10), not a version regression; run alone on a clean 18 database that test passes. PowerShell script parse check passed. The live production volume was initialized under 17: switching it to 18 requires the documented dump/restore procedure (encrypted off-VPS `pg_dump` backup, restore into a fresh volume) from `deploy/README.md`, which has not been performed yet. Nothing committed.

## AI provider architecture roadmap — 2026-11-13

- Added `docs/roadmap/ai-provider-architecture.md`: the staged plan for moving embeddings, STT and LLM out of `rockserver` into separate versioned services (stages E0–E11 plus RockCast RC1/RC2). Facts in the plan were re-verified against the current code: the search logic now lives in `src/search/service.rs` and `query.rs` (the plan's `mod.rs:727`/`mod.rs:743` references are stale — the filter-loss bug is at `service.rs:251-256`, query-text logging at `service.rs:163`/`303`); `ranking.rs:8-10` still holds the 0.70/0.30 weights; `taxonomy.rs:165` still holds `CANONICAL_TAGS`; migrations `0027`/`0028` partially cover the vector audits, and the existing SRCH-009/010 incremental backfill will be superseded by the per-version `station_embeddings_v{N}` design. No code was changed; all stages remain «Не начат» pending owner approval of the source specification. Nothing committed yet.

## Home Assistant selection authentication message — 2026-11-13

- A reported selection save returned HTTP 401. The endpoint checks the browser cookie and CSRF token before validating entity IDs; a missing, expired or mismatched session proof returns `authentication_required`. After refreshing the page, the owner reported the selection saved successfully. The cabinet now tells the user to refresh or sign in again for authentication/CSRF errors instead of blaming IDs. Required Rust checks and web typecheck passed. Release `e5938794e982db83abdd507dcdc83ac20d96bcf9` reported success and public readiness returned HTTP 200. Read-only HA log inspection also showed repeated bridge disconnect/retry and forecast-refresh warnings; their cause and live forecast remain unverified.

## Home Assistant selection without key rotation — 2026-11-13

- The browser card now has a separate **Save list** action for approved `sensor.*` IDs and one `weather.*` ID. The new owner/CSRF-protected `PUT /api/v1/browser/home-assistant/selection` keeps the credential hash and integration ID, clears old observations, invalidates the active connection epoch, and makes the HA component reconnect with the new allowlist. The weather target `weather.forecast_home_assistant` passes the existing entity-ID rules. Required Rust checks, web typecheck/tests/build, and two isolated PostgreSQL tests passed. Release `ce59ce47014a97a7b65e33f16870d621671b147c` reported `succeeded`; public readiness, page and published bundle returned HTTP 200, and the bundle contains the new button and route. The owner's live selection has not been changed; the real HA forecast for this entity still needs checking.

## Home Assistant visual setup load fix — 2026-11-13

- A live HA configuration entry was created, but HA reported that `rockserver_bridge` failed to load. Read-only SSH log inspection found `Invalid config ... required key 'rockserver_bridge' not provided` for `configuration.yaml`. The component's `CONFIG_SCHEMA` now makes the legacy YAML block optional so UI-only setup can load. The targeted deterministic Python test and required Rust checks passed. The owner ran the checked installer with interactive sudo; the installed SHA-256 is `bf0019705f88e2c436f70df96aad6e8277eb14e8a81052ed7e5a2c854f3b5fcb`, HA restarted and local HTTP returned 200. The new log has no YAML setup error. It does have one `RockServer bridge forecast refresh failed` warning; because that code path follows the server welcome and snapshot acknowledgment, the bridge reached the forecast step, but live account data and forecast content have not been independently checked. Next: inspect the weather entity's daily-forecast support if the warning persists and verify readings in the cabinet.

## Yandex Home numeric display — 2026-11-13

- The Yandex Home response formatter now rounds numeric property display strings to at most two decimal places while preserving integer values, text states and units. The raw `value` field remains unchanged. A deterministic test covers the floating-point tail from the reported power reading, 0.066 A, 220 V and a text state. The public OpenAPI descriptions for `formatted_value` are updated. Required local Rust checks passed. Release `d6d63c831b99972c3727c8bf1c1290e53a8e1eb2` reported `succeeded` remotely, and the public `/health/ready` endpoint returned HTTP 200. Live Yandex account rendering was not checked; a supplementary SSH container-list check timed out.

## Home Assistant browser self-service — 2026-11-13

- Installed the five-file `rockserver_bridge` component on `alex-center` at `/var/lib/homeassistant/custom_components/rockserver_bridge` through an owner-entered interactive `sudo` step. The install script verified source SHA-256 and the Docker `/config` bind mount before copying and restarting the HA container. Independent read-only SSH confirmed matching installed SHA-256, a new HA 2026.9.4 process, local HTTP 200, and only HA's standard untested-custom-integration warning in the current log. No key has been entered or live WSS data checked yet.
- In the main checkout, the Devices → Home Assistant card now accepts owner-chosen `sensor.*` and `weather.*` IDs, issues a one-time visible `ha1.` credential, replaces the credential/policy, and revokes the connection. Mutations derive the owner from browser cookie plus CSRF and trusted proxy proof. The new credential's hash alone is stored; old observations are cleared on replacement and hidden on revocation. The overview now returns the owner's configured IDs for editing while readings keep public hashed IDs.
- The HA custom component has a config flow and password field in its UI; a key entered there starts the existing outbound WSS bridge. HA options can replace the key and reload the entry. Legacy YAML setup remains supported. The revised files are now installed on HA, but the visual config flow has not yet been completed.
- Local checks: final sequential `cargo fmt --check`, strict Clippy and full `cargo test` passed. TypeScript, 48 web tests, Vite build, three offline HA fake tests, and two disposable PostgreSQL tests for owner/provision/replace/revoke plus browser cookie/CSRF passed. The disposable database was removed.
- Deployed commit `f38ad61a2c7a8e9c1cb112c4f6e4a22a413a5c78` by OPS-001-D. The remote worker reported `succeeded`; an SSH banner timeout ended the local watcher after that result, so a separate read-only SSH check confirmed the worker status, matching healthy RockServer/Caddy images and healthy PostgreSQL at migration 29. Public readiness/page/bundle returned 200, the bundle contains the new **Get key** form, and anonymous credential issuance returned 403.
- Next: select real HA sensor/weather IDs, issue the key in the RockServer cabinet, paste it into HA's visual config flow, then run a live browser-account/WSS pilot. No authenticated account issuance or live HA config flow has been tested. The previous lack of a production backup remains a recovery limit; no schema migration was added in this release.

## Home Assistant custom integration bridge — 2026-11-12

- The account's Devices section now includes a Home Assistant card showing approved sensors, current weather and a short daily forecast. It labels fresh, stale and unavailable readings, shows connection state, and offers manual refresh. `GET /api/v1/browser/home-assistant` uses the existing browser cookie and trusted proxy boundary; native HA entity IDs are replaced by stable integration-scoped public IDs. An unconfigured owner receives an empty disconnected overview.
- Migration 0029 and the owner-only sensor projection passed an opt-in test on a disposable PostgreSQL 17/pgvector container, including owner isolation and revocation. The container was removed. The local TypeScript check, 48 web tests, Vite production build, and two offline Python fake tests passed.
- The production Docker image includes the `ha_bridge_admin` operator binary so credentials can be provisioned from the protected Compose environment on the VPS. The first release build was stopped before upload when this omission was found; no production change was made by that attempt.
- Final sequential `cargo fmt --check`, strict Clippy, and full `cargo test` passed with local loopback/file access (231 library tests). A restricted-sandbox run had the same 15 known local socket/HTTP/filesystem failures. No external provider test was run.
- Implemented locally: separate owner-bound WSS integration ingress, operator-issued and revocable credential, explicit sensor/weather allowlist, PostgreSQL latest observations, and browser weather read with independent current/forecast freshness and 60-second connection presence. The Home Assistant custom integration lives under `home_assistant/` and makes only outbound WSS connections; no HA API token, inbound port or paired-device session is used. It has not been installed on live HA.
- An operator run guide is in `docs/home-assistant-bridge.md`; a resumable work ledger is in `docs/ha-bridge-handoff.md`. The original roadmap now points to the owner-approved custom integration topology.
- Deployed commit `1d6eaa630d5acd59bb499b66981f59ed5a4dd5ee` through OPS-001-D. The remote worker reported `succeeded`; RockServer, Caddy and PostgreSQL were healthy. Public `/health/ready` and the web page/bundle returned 200; the bundle contains Home Assistant, and an anonymous overview returned 401. Production migration version is 29 and `ha_bridge_admin` is executable in the application container.
- Current limits: no live HA/WSS pilot or authenticated account read yet. On `alex-center`, the HA process uses `--config /config`; the host mount path is not verified because the SSH user lacks noninteractive Docker access. Next: identify the host config mount and real HA entities, provision the owner credential, install the component, then verify fresh/stale data and reconnect. No production backup was present before this additive migration; the previous image cannot start against migration 29 without a compatibility update or database restore.

## Local Home Assistant bridge plan — 2026-11-12

- Documented an outbound-only home-network bridge in `docs/roadmap/home-assistant-local-bridge.md` for read-only HA sensors and weather. The plan adds a separate integration identity/endpoint, explicit allowlists, full resync and stale handling; existing native-device auth cannot be reused. This is documentation only: no endpoint, agent, weather runtime, client or ESP32 change is implemented.
- Checks: `cargo fmt --check`, strict all-target/all-feature Clippy, and `cargo test --quiet` passed sequentially; no live HA validation. Next step: agree on the always-on host, selected HA entities/weather source and credential provisioning, then implement contract and identity before the local agent.

## Production search hotfix deployed — 2026-11-10

- Exact clean HEAD `abdc02b934ceae42f02a8e71095eb3a9a812975a` was built and deployed by OPS-001-D on the existing server. The detached worker reported `status=succeeded`; RockServer and Caddy run the matching `sha-abdc02b...` images, and both containers are healthy. A brief public HTTPS connection refusal was observed during the Caddy switch; the listener and public service recovered. PostgreSQL stayed healthy. The owner waived a backup for this release, so the database cannot be restored by image rollback; the pre-release `930d31dd` image cannot start against migrations `0027`/`0028` because SQLx rejects unknown migration `0027`.
- Public readiness returned HTTP 200 in 0.149 s; catalog browse returned HTTP 200 in 0.722 s with three stations. Ten representative public text searches all returned HTTP 200 with nonempty responses in 1.96–6.21 s. The synthetic privacy probe returned 200 in 1.23 s. In the new container's five-minute stdout window, 11 completed-search observations had `vector_branch=true`, and the probe marker appeared zero times in stdout and the daily application log. One `search_timeout` event occurred outside those 11 successful probes; no new timeout appeared in a subsequent two-minute window. End-to-end latency remains variable, and a longer observation window is needed before claiming a p95 improvement.
- The running process uses `onnx-e5-local` and `YANDEX_LLM_TIMEOUT_MS=500`. The shared Yandex AI key is present, preserving the SpeechKit credential path; no separate SpeechKit key is configured. A rapid anonymous voice-command burst with invalid bodies returned 422 four times, then 429, confirming admission pacing without invoking speech recognition. Active catalog/source-hash-attested E5 embedding counts are both 16,825. Available memory was 589 MiB, swap used 216 MiB, and free disk 7.6 GiB immediately after deployment.
- Hotfix behavior: the forced HNSW `ef_search=200` and strict iterative scan are removed; public text search has a ten-second deadline while voice stays at five seconds. Existing E5 vectors and schema were not changed by the hotfix. The earlier deterministic metadata fallback is no longer active. The matching hotfix image pair is the current restart target; the old `930d31dd` pair is not a compatible rollback. Local checks before commit and deploy and again after the deployment documentation update passed sequentially: `cargo fmt --check`, strict all-target/all-feature Clippy, full `cargo test --quiet`, and `git diff --check`. The initial Git push was rejected by automatic approval review because remote ownership/authorization could not be established; the deployed commit remains local and was not pushed.

## Search outage during production release — 2026-11-10

- Release `f74ce1110fe5d2f917e1e51b8268f92c5a6dc867` completed on `rockplatform.win`: the detached worker reported `status=succeeded`, both new images and PostgreSQL were healthy, public readiness returned 200, migrations reached `0028`, and all 16,825 embeddings received source hashes. The owner explicitly waived backup for this release; `backup_sha256` remains `-`.
- Public catalog browse returned HTTP 200 in 0.213 s, but representative `POST /api/v1/search` returned 504 after 5.68 s and station lists failed in web/native clients. A direct application-image rollback to pre-release `930d31dd` failed startup with SQLx `VersionMissing(27)`; the new image pair was immediately restored. No schema or vector rows were reverted. The pre-release image pair is therefore not a usable rollback target after migrations `0027`/`0028` without a compatibility build or database restore.
- A temporary runtime mitigation used `ROCKSERVER_SEMANTIC_PROVIDER=deterministic-dev` and `YANDEX_LLM_TIMEOUT_MS=500` with Yandex credentials present. Five public search probes returned HTTP 200 in 1.90–4.07 s, with nonempty responses; five `search_observation` events had `vector_branch=false` and no timeout. This restored metadata-based station lists but reduced semantic ranking quality until the hotfix above restored E5. The E5 vectors remained stored.
- Structured completed-search timings before mitigation showed parser/embedding 0.90–2.00 s and repository 1.90–2.05 s; cancelled searches emitted `search_timeout` without a completion event. The deployed hotfix removes forced HNSW depth/iterative scans and gives only public text search a ten-second deadline; voice retains five seconds. Production-sized E5 p95 latency and candidate-quality effects remain to be measured over a longer window.
- Read-only, three-second-bounded `EXPLAIN (ANALYZE, BUFFERS)` on simplified live-catalog probes confirmed the `station_embeddings_e5_small_hnsw_cosine_idx` Index Scan for an E5/384 nearest-neighbour selection (20 rows, 28.872 ms). A rare synthetic FTS term used `Bitmap Index Scan on stations_searchable_tsv_idx` (18.538 ms); common `rock` used a Seq Scan (69.970 ms), which the planner preferred for 4,640 matches. These isolated probes do not establish the full prepared `SEARCH_SQL` plan or end-to-end route latency.

## Production release preflight and owner decision — 2026-11-10

- The owner authorized updating the existing `rockplatform.win` server directly and explicitly waived a backup for this release. The earlier isolated-canary requirement and SSH failure below describe the first preflight, before the owner clarified the target and network access. SSH read-only access now succeeds through the permitted network path. No production mutation has occurred as of this entry.
- The running RockServer and Caddy images are both tagged with release `930d31dd05bd69c4e652db29bdabf393c2a72a27`. Its protected release record reports readiness passed, 16,825 catalog stations, and `backup_sha256` as `-`; the on-server backup directory is empty. Database migrations currently end at `0026`, and 16,825 active stations have 16,825 embeddings. The database is about 137 MiB. A previous image pair remains loaded, and the current image pair is the intended application rollback target after update. Image rollback cannot restore database rows or schema changes; the owner accepted this limit by waiving backup.
- Pending migrations `0027` and `0028` are additive: a nullable source-text hash and a version-neutral E5/384 HNSW index. The existing `onnx-v1` index remains. The old image does not require the new column/index, so application rollback should remain schema-compatible; migration `0028` can briefly block writes while building the index. The existing HNSW index occupies about 31.5 MiB, compared with about 7.8 GiB free disk. The VPS has 2 GiB RAM, about 928 MiB available, plus 2.48 GiB free swap; the current RockServer container uses about 467 MiB. The first hash-aware backfill will likely infer all 16,825 legacy vectors once. It uses keyset pages and persists each completed vector, so a failed job can resume; its runtime and peak memory on this VPS have not yet been measured. The detached deploy worker must be observed through completion, with memory/disk checks during backfill.
- Release preparation is next: review the explicit project-file inventory, create a clean commit in the main checkout with no ignored local secrets, run the required serial checks, build the exact-HEAD artifact, then deploy through OPS-001-D. Health, representative search, log privacy, limiter behavior, and rollback readiness must be checked on the live release. No production success is claimed until those gates pass.

## Release/canary preflight — 2026-11-10

- Release preparation remains blocked before immutable artifact creation: the main checkout has approved but uncommitted search, migration, deployment, and documentation changes, while OPS-001-D requires a clean tree and tags the built image with the exact HEAD. Only disposable local image tags were built; no release commit, release artifact, push, remote migration, or deployment was made in this preflight.
- The configured private inventory and SSH key exist, but no separate remote canary target is configured. The OPS-001-D launcher targets the existing single `rockserver` Compose project and would update its PostgreSQL schema, catalog/vectors, service, and Caddy. Its deploy-time database dump is disabled by operator decision. A read-only SSH connection to the configured host was denied before authentication, so the current release record, previous image, backup freshness, and rollback readiness could not be verified. Do not treat this singleton command as an isolated canary rollout.
- A disposable **local** smoke built the current uncommitted source into uniquely tagged Rust and Caddy/web images in sequence. The first separate Compose project failed readiness: the base YAML passed an empty `ROCKSERVER_SEMANTIC_PROVIDER`, which startup rejects. `deploy/compose.local.yaml` now defaults that variable to the local `deterministic-dev` provider while retaining explicit overrides. A fresh unique project with no provider override made PostgreSQL, RockServer, and Caddy healthy; `GET /health/ready` returned HTTP 200 on loopback port 18088. Each disposable project's containers, networks, and volumes were removed after verifying project ownership. The optional station-icon store reported an unavailable path in the first run but did not prevent readiness. Production OPS-001-D generates `onnx-e5-local` in its protected owner env when the pinned ONNX manifest is enabled; the ignored root `.env` does not supply this variable. The local smoke did not run the production ONNX/full-catalog seed path or provide production latency, privacy, or rollback evidence. The existing `verify-compose.ps1` still fixes its readiness check to port 80.
- Next release step: create an explicit isolated remote canary target and confirm access, log retention/access, a verified previous image/config and compatible rollback, plus a current restorable backup before applying migrations `0027`/`0028`. Then build a clean, reviewed release artifact, run the required serial checks, and measure canary health, synthetic search/voice privacy, limiter behavior, and observation aggregates before wider traffic.
- Final local checks after the Compose fix: `cargo fmt --check`, strict `cargo clippy --all-targets --all-features -- -D warnings`, and full `cargo test --quiet` passed sequentially with loopback access; all 226 library tests and regular integration targets passed. Opt-in PostgreSQL/live-provider/asset cases stayed ignored. Local readiness is verified, but remote canary remains blocked.

## Anonymous voice rate limiter correction — 2026-11-10

- The anonymous voice command and WebSocket upgrade routes now use separate process-wide token buckets. Command capacity is 4 tokens, refilled at 12/minute (one every 5 seconds); upgrade capacity is 2 tokens, refilled at 6/minute (one every 10 seconds). Each admitted request consumes one token. Rejected requests return the existing 429 error shape and `Retry-After` rounded up to the next token (1–5 or 1–10 seconds). This is a sustained refill rate, not a hard count in each sliding minute. Limits remain global to a server process, so multiple callers share them and multiple processes have independent buckets.
- Search, catalog, browser sync, and device-facing routes retain their existing 60-second sliding-window admission and 60-second `Retry-After`. Legacy authenticated voice routes are unchanged. Deterministic clock tests cover depletion and refill; an HTTP test covers command rejection and its response shape. `cargo fmt --check`, strict all-target/all-feature Clippy, and full `cargo test` passed sequentially with loopback permission; all 226 library tests and regular integration targets passed. Existing opt-in PostgreSQL/live-provider/asset tests remain ignored. Next step is operator rollout when scheduled; no deployment was made here.

## Local test verification and device voice genre fix — 2026-11-10

- The 15 library failures reported in earlier entries were caused by this Codex Windows sandbox: a loopback listener can bind, but a client connection to `127.0.0.1` fails with Windows 10013. The existing socket and local HTTP mock tests passed unchanged when Cargo ran with loopback permission. The station-icon filesystem test passed there too. Keep these tests enabled; run the full suite in an environment that permits loopback connections and temporary file writes.
- The full suite then exposed a separate device-voice integration failure: canonical `jazz` from the classified `RadioQuery` was discarded, leaving transcript-derived `rock`. Device voice search now accepts canonical genre/mood tags as well as its existing Russian aliases, and retains transcript tags only when the classified values yield no canonical tag. No HTTP contract changed.
- Verification outside the restricted socket sandbox: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and full `cargo test --quiet` passed. All 224 library tests and all regular integration targets passed; PostgreSQL, live-provider, and asset-dependent opt-in tests retained their existing ignored gates. No deployment or SRCH-012 work was done in this task.

## SRCH-012 search log audit and operator observations — 2026-11-10

- Current checkout: ordinary text search, device catalog search, HTTP voice command search, and private voice transcript search now use the same text-free SearchService logging path. The previous debug fields `original`, `terms`, derived tags, and top-five result reasons/IDs/names were removed. Provider and parser failures log fixed messages without formatting opaque error objects; Yandex intent debug events already exclude request/response bodies. Voice command fallback no longer logs an error object. This prevents raw search commands from appearing in these application events at both console info and daily debug file levels. Existing HTTP response DTOs still return normalized query data to the caller; the HTTP contract is unchanged.
- Operators can aggregate the JSON `search_observation` event from stdout or `ROCKSERVER_LOG_DIR/rockserver.log.YYYY-MM-DD`. One event per completed interpreted search carries `outcome` (`ok` or `repository_error`), total/parser/embedding milliseconds, `parser_fallback` (`none`, `error`, `empty_intent`, `missing_terms`), `embedding_failed`, `vector_branch`, `empty`, and `result_count`. `vector_branch` means a compatible E5/384 embedding was supplied to the PostgreSQL ANN candidate path; it does not prove an ANN row appeared in the final results or that the index was chosen. Count events by these fixed labels, divide `empty=true` by `outcome=ok`, and derive p50/p95 from `elapsed_ms`. HTTP search timeouts emit a separate `search_timeout` event with a fixed endpoint label; cancelled service futures cannot emit a completion event. These log events have no public metrics endpoint; access is limited to existing server log readers. File retention remains the configured log retention (default 14 days). Existing logs from before this change may contain raw commands and need restricted access/retention handling.
- SRCH-008 repeat-rate/hit-rate measurement remains open. A stable hash, in-memory key, or per-command counter would still process identifiable command content; no such key or command text was stored or logged without an agreed data policy. The new aggregates show parser latency/fallback, but do not determine cache hit rate or provider cost.
- Same-catalog comparison: the pinned 41-station/50-query SRCH-011 baseline was metadata Recall@5/10 `0.647/0.660`, MRR `0.647`, 12 empty and E5 `0.713/0.720`, MRR `0.700`, 5 empty. Later same-catalog E5 evaluation after retrieval/ranking changes reached `0.833/0.840`, MRR `0.820`, 0 empty; after the German-lyrics label correction it measured `0.813/0.820`, MRR `0.810`, 1 empty. SRCH-012 changes only logging/observation, not ranking. No fresh PostgreSQL/model evaluation or production latency/quality measurement is claimed for this step.
- Controlled release: first deploy to an isolated canary after a release owner confirms log access/retention; verify no raw commands in new file/stdout events using synthetic requests across text and voice routes, check event counts against route success/timeout counts, and watch p50/p95, error, fallback, empty, and vector-branch rates. Expand traffic only after comparison with the same catalog/model and reviewed baseline. Roll back by restoring the prior service image/config; restrict or purge legacy debug files containing commands according to the agreed retention process. Rollback restores the old logging behavior, so keep debug log access restricted until a privacy-safe image is deployed. No production deploy occurred here.
- Verification: `cargo fmt --check` and strict `cargo clippy --all-targets --all-features -- -D warnings` passed. Full `cargo test` compiled and ran 224 library tests: 209 passed, including a captured-JSON privacy regression for normal/private service calls, and the same 15 previously documented sandbox-dependent socket/local HTTP/filesystem tests failed. No new PostgreSQL/model evaluation or production measurements; no release claimed.

## Windows all-feature Clippy tokenizer dependency fix — 2026-11-10

- Current state: the optional `onnx-local` feature still loads the same local E5 `tokenizer.json` and performs real tokenization, but `tokenizers` now uses its supported `fancy-regex` backend without default features. Its prior defaults enabled native `onig` and the Windows `onig_sys` archive build that failed with `LNK1114` before RockServer code was checked. `cargo tree --offline --all-features` confirms `onig_sys` is absent from the active graph. No HTTP behavior or E5 model format changed.
- Verification: `cargo fmt --check` and strict `cargo clippy --all-targets --all-features -- -D warnings` passed on Windows. A focused all-feature smoke test loaded the pinned `intfloat/multilingual-e5-small` tokenizer asset and encoded German and Russian E5-prefixed text; the temporary test was removed after verification. Full default-feature `cargo test` compiled and ran 223 library tests: 208 passed, the same 15 previously observed sandbox-dependent socket/local HTTP/filesystem tests failed. Full ONNX inference and output-equivalence against the former regex backend were not tested. Next: aggregate measurement for the SRCH-008 cache decision in SRCH-012; no commit created.

## SRCH-008 LLM outage control — 2026-11-10

- Current state: search-only `LlmQueryParser` opens its circuit after three consecutive transient provider failures (transport/timeout, HTTP 429/5xx) for 30 seconds. While open, requests skip the provider and `SearchService` uses its existing deterministic parser. After cooldown, exactly one probe is admitted; a successful response closes the circuit, a transient failure restarts cooldown, and cancellation also releases the probe slot. Malformed completions, invalid tags, and other HTTP 4xx do not count toward opening. Device voice command interpretation still uses the same provider directly and is outside this search breaker.
- Configuration: `YANDEX_LLM_MODEL_VERSION` permits a validated fixed model version instead of default `/latest`. The deployment allowlist and Compose service pass the value through. The existing global search limit and HTTP contract are unchanged.
- Cache assessment: no intent cache was added. The available 50-query diagnostic fixture is a curated quality set, not observed repeat traffic, so it cannot yield a credible cache hit rate or benefit estimate. No anonymized production repeat-rate, LLM latency, or cost distribution is available. A cache key derived from commands needs an agreed data policy even if bounded by size and TTL. This portion of SRCH-008 remains open for aggregate measurement in SRCH-012; a per-client limit likewise needs load evidence.
- Verification: `cargo fmt --check` passed. Strict Windows all-feature Clippy stopped in third-party `onig_sys` (`LNK1114`) before checking the crate; default-feature all-target strict Clippy passed. Final full `cargo test` compiled and ran 223 library tests: 208 passed, 15 existing sandbox-dependent socket/local HTTP/filesystem tests failed. Focused `cargo test search::` passed, and the fixed-model-version config test passed separately. Breaker tests use controlled `Instant` values and deterministic fake providers without network. PostgreSQL and live Yandex checks were not run. Next: measure aggregate LLM/repeat behavior and finish SRCH-008 cache decision as part of SRCH-012; no commit created.

## SRCH-007 live genre vocabulary — 2026-11-10

- When structured LLM search is configured, each request loads at most 2048 taxonomy rows from PostgreSQL. One snapshot supplies the prompt, JSON Schema, LLM-response validation, final service tag filtering, and genre ancestry fallback. A new canonical database tag is available on the next request without rebuilding the binary. The LLM still receives no station rows. Deterministic-only mode uses builtin tags without the additional database read. Public HTTP DTOs and OpenAPI remain unchanged.
- An unavailable, empty, oversized, or malformed taxonomy selects the builtin vocabulary for the whole request. A provider tag outside the selected vocabulary is rejected and triggers the existing deterministic search fallback. The database read adds a round trip before the concurrent LLM/embedding stage when LLM mode is enabled; production latency has not been measured.
- Verification: `cargo fmt --check` passed. Strict Windows Clippy stopped in third-party `onig_sys` (`LNK1114`) before checking the crate. `cargo test` compiled and ran 218 library tests: 203 passed, including fake snapshot and invalid-provider-tag tests, while the same 15 sandbox-dependent socket, HTTP, and file tests failed. Focused `cargo test search::` passed 50 tests before the additional invalid-tag test; that test passed in the final full run. The targeted PostgreSQL test passed on separate disposable database `rockeval_srch007_tests`: INSERT made a new canonical child genre visible to the next read. Docker required the approved escalated path; read-only inspection `rockeval` still has 41 active stations, 41 embeddings, and no SRCH-007 test tag. Remaining limit: production latency of one taxonomy read per LLM search is unmeasured. Next: SRCH-008 only after separate approval. No commit created.

## SRCH-011 German-lyrics label review — 2026-11-10

- The [official ROCK ANTENNE Deutschrock page](https://www.rockantenne.de/rockhoeren/streams/deutschrock) describes the stream as round-the-clock rock in German and lists German-lyric songs. It does not establish the language of announcements or other spoken content. The pinned `rock-antenne-deutschrock` relevance label is justified for songs with German lyrics, but its broadcast `language` remains unknown (`null`); the pinned 41-station catalog and SHA-256 are unchanged.
- Replaced the ambiguous 50-query probe `German language rock music` with the natural German music request `deutschsprachige Rockmusik`. `normalize_query` now yields neither a language nor a country hard filter for that probe, as the fixture test asserts. The old wording set both `language=de` and `country_code=DE`; the label was therefore testing broadcast-language filtering despite having only music-language evidence. No runtime search, public HTTP behavior, or OpenAPI contract changed.
- Before/after real PostgreSQL baseline on separate disposable `rockeval_language_label_20261110`: metadata Recall@5/10 `0.647/0.660`, MRR `0.647`, 12 empty in both runs; pinned local E5 Recall@5/10 `0.813/0.820`, MRR `0.810`, one empty in both runs. In the revised probe, `rock-antenne-deutschrock` ranked first among raw E5 candidates at score `0.290`, but the service's `0.35` gate removed it, leaving an empty response. This label correction is not a search-quality gain. The 50-query set remains diagnostic and awaits broader product review. Read-only SQL confirmed inspection `rockeval` remains at 41 active stations/41 vectors.
- Verification: `cargo fmt --check` and `cargo test --test search_eval` passed (3 tests, one opt-in ignored); both before/after evaluators passed in metadata and pinned local E5 modes. Strict Windows Clippy stopped in third-party `onig_sys` (`LNK1114`); full Windows `cargo test` ran 216 library tests, 201 passed and the same 15 sandbox-dependent socket/local HTTP/file tests failed. `git diff --check` passed after documentation cleanup. Next step remains the previously planned SRCH-007 only after separate approval; no commit created.

## SRCH-006 E5 query/document format experiment — 2026-11-10

- Current state: an opt-in evaluator compares raw versus leading-command-cleaned E5 query text and current versus connected station document text on the same pinned E5 model and 41-station catalog. Alternative documents use separate embedding provenance in disposable `rockeval_srch006_tests`. The deterministic parser, SQL scoring, production query/document formats, model version, and inspection `rockeval` database are unchanged. The cleaner preserves complete station names and noncommand queries.
- Result: on 50 labelled positives, current/raw and current/cleaned both gave Recall@5/10 `0.813/0.820`, MRR `0.810`, one empty. Connected/raw and connected/cleaned kept Recall@5/10 `0.813/0.820` but reduced MRR to `0.807`. On the full 55 positives including five pure-semantic paraphrases, all four gave Recall@5/10 `0.739/0.745` and six empty; MRR was `0.736` with the current document versus `0.733` with the connected document. Exact-name, genre, and spoken Recall@5 stayed `0.900`, `0.711`, and `1.000`; semantic-probe Recall@5 was `0.200`. All four returned the same two false answers among 20 out-of-domain requests. Connected documents changed 39–40 of 55 visible ranked lists, but provided no user-facing metric gain. Candidate-level Recall@5 shifted `0.908→0.898` while MRR shifted `0.874→0.885`; this does not justify a runtime change. Local service latency p50 ranged `17.0–20.7` ms across cells and is not a production trend.
- Decision: close SRCH-006 without changing runtime preprocessing or backfilling vectors. Its 50-query control was below the earlier SRCH-005 `0.833/0.840` baseline. The subsequent German-lyrics label review above removed the unintended hard filters, but the same query remains empty because its raw E5 candidate score is below the `0.35` service gate; the format variants did not cause this gap. Five additional pure-semantic paraphrases also still yield no visible result.
- Verification: the real E5/PostgreSQL factorial evaluator passed in an offline-built Linux Docker image using pinned local model/tokenizer/runtime assets and disposable database `rockeval_srch006_tests`. The separate `command_cleaning_preserves_names_and_noncommands` test passed; default `cargo test --test search_eval` passed 2 tests and ignored the opt-in evaluator. `cargo fmt --check` passed. Windows strict all-target/all-feature Clippy stopped in third-party `onig_sys` (`LNK1114`). Full Windows `cargo test` ran 216 library tests: 201 passed, the same 15 sandbox-dependent socket/local HTTP/file tests failed. Read-only SQL confirmed the preserved inspection `rockeval` database still has 41 active stations and 41 E5 vectors. Next roadmap step is SRCH-007, pending confirmation. No commit created.

## SRCH-010 offline E5 version change preparation — 2026-11-10

- Current state: a model-version change now uses an offline maintenance window; no hot switch or new model is installed. SRCH-009 backfill can build another `(model, version)` while retaining the old rows. Migration `0028` adds a validatable E5/384 HNSW index across versions while preserving the `onnx-v1` partial index. The ANN SQL takes the version from the actual query embedding, so a future E5/384 provider uses only its own rows. The active version is the provider loaded by the server process, not a database flag.
- Before binding the HTTP listener, an E5 provider now must cover every active station with the same model/version/dimension and current source-text SHA-256, and the PostgreSQL index must match the ANN SQL expression and version-neutral predicate. A provider version other than `onnx-v1` must also present an operator-approved comparison report for the exact provenance and pinned query dataset. The report records baseline/candidate Recall@5/10, MRR, empty counts, reviewer, and rationale; the operator judges the trade-off rather than a guessed quality threshold. The [offline procedure](../deploy/README.md) stops the service before backfill and keeps the previous image/assets and vector rows for rollback.
- Disposable PostgreSQL proof: a deterministic two-station, 384-dimensional fake `onnx-v1` ranked Alpha first; a half-filled fake `onnx-v2` had coverage 1/2, failed readiness, and did not alter v1 ranking. After v2 reached 2/2, selecting the v2 query provider ranked Beta first; returning to v1 restored Alpha first without rebuilding old vectors. Forced EXPLAIN on the v2 ANN expression used `station_embeddings_e5_384_hnsw_cosine_idx`. This proves index eligibility and provider-version isolation on a tiny fixture, not production planner choice or semantic quality. The previous three v1 ANN integration tests also passed.
- Verification: `cargo fmt --check` passed. `cargo clippy --all-targets --all-features -- -D warnings` stopped in the third-party Windows `onig_sys` build (`LNK1114`), before checking project code. `cargo test` built and ran 216 library tests: 201 passed and the same 15 sandbox-dependent socket/local HTTP/file tests failed. Targeted disposable-PostgreSQL rollout test (1), existing v1 ANN tests (3), and quality-review unit test (1) passed. `cargo check --all-targets --all-features` passed in the prebuilt Linux Docker image with read-only source/test/migration/API mounts. This is compilation, not a full Linux test run.
- Limitations: no new ONNX model/version or production switch was performed. The current `onnx_e5` adapter and automatic deploy seed are still pinned to `onnx-v1`; a future version release needs reviewed provider/assets configuration, a quality report, and updated deploy wiring. The review file must be mounted into the runtime container. A different model name or dimension needs its own SQL/index change. Next step: SRCH-006 only after approval. No commit created.

## SRCH-009 incremental embedding backfill — 2026-11-10

- Current state: migration `0027` stores nullable `source_text_sha256` beside each vector's model/version/dimension. A `NULL` legacy or direct-test value is stale for controlled backfill. The provider declares provenance before inference; PostgreSQL pages only active stations missing that provenance or holding a different source hash. Stable station-ID keyset pagination means completed rows disappear safely from later pages and a restarted run picks up the remainder. Each write locks and rechecks the station text hash, refusing a stale vector if import changed the document during inference.
- Import now invalidates vectors only when the generated `searchable_text` changes, preserving them on homepage-only updates. `deploy/compose.yaml` exposes distinct import and backfill jobs; deployment runs both sequentially and writes its ready marker only after both succeed. The deployment skip check is fail-closed: it requires the expected active-station count and a matching SHA-256 for each current E5 `intfloat/multilingual-e5-small` / `onnx-v1` / 384-dimensional vector. Other models, stale hashes, retired stations, or legacy hashless vectors cannot satisfy it. `fill-database.ps1` runs import/probe only and prints the explicit backfill command. No HTTP contract changed.
- Verified against separate disposable Docker database `rockeval_srch009_tests` in preserved container `rockserver-srch011-eval-8bdc1608`: `cargo test --test postgres_integration embedding_backfill -- --ignored --test-threads=1` passed three tests. A scripted second-inference interruption left one vector; restart inferred the two remaining stations, repeat inferred zero, and one text change inferred one. A stale write after text changed was refused. Importing only a homepage change preserved the vector and triggered zero inference; changing a name invalidated and recomputed one. Read-only SQL confirmed the separate inspection `rockeval` database still has 41 active stations and 41 E5 vectors. `docker compose ... config --quiet` and the OPS-001-D local safeguards test passed.
- Verification: `cargo fmt --check` passed. Strict `cargo clippy --all-targets --all-features -- -D warnings` stopped in third-party `onig_sys` on Windows (`LNK1114`, `libonig.a` supplied as both linker input and output). `cargo test` compiled and ran 214 library tests: 199 passed, 15 previously observed sandbox-dependent socket/local HTTP/file tests failed. `cargo test --test search_eval` passed two tests, one opt-in evaluator ignored. The deployment skip-query follow-up passed `bash -n`, the OPS-001-D static test, and `git diff --check`; read-only SQL on the disposable DB returned `3|0` for active stations/current E5 vectors, correctly excluding three fake-model rows. No Rust file changed in that follow-up. Full-suite/strict-Clippy success is not claimed.
- Operational limit: already stored vectors with no source hash need one inference per active station on the first controlled run. A direct/manual embedding upsert intentionally has a null hash and will be revisited by backfill. The deterministic test proves call counts and persistence; a production-size ONNX throughput benchmark is still needed before adding batching. Next step: SRCH-010, pending approval. No commit created.

## SRCH-004 explicit station-language filter — 2026-11-10

- Current state: `SearchService` derives the station-language hard filter only from one unambiguous explicit marker in the original request text. The deterministic and LLM parsers use the same 28-language marker table; an LLM guess, semantic classifier suggestion, or STT/UI locale cannot create the filter. Recognized forms include `in French`, `French language`, `на французском`, `французский язык`, and the existing `русскоязычный`/`англоязычный`. A conflicting second language or an `in French style` phrase leaves the filter unset. The semantic classifier runs only as a diagnostic for an explicit language request; its result does not control filtering. The HTTP examples and language field description in OpenAPI reflect this behavior.
- Pinned E5 diagnostic: the existing 28 prototype embeddings classified 2 of 28 labelled explicit English-language requests correctly, missed 26, and chose no wrong language. On 20 requests without a language marker, they produced no suggestion. This small synthetic set does not measure all language forms or production traffic; it shows the classifier is not reliable enough to authorize a hard filter.
- Verification: `cargo fmt --check` passed after formatting. `cargo test` compiled the project; 199 library tests passed and the same 15 sandbox-dependent socket, local HTTP, and file tests failed. Targeted `cargo test search::`, `cargo test --test search_api` (11 passed), and `cargo test --test openapi_contract` (13 passed) passed. `cargo test --test search_language_eval` compiled its opt-in E5 evaluator, which is ignored without local asset paths. Strict all-target/all-feature Clippy stopped in third-party `onig_sys` on Windows (`LNK1114`) before checking project code. Next roadmap step: SRCH-009, pending confirmation. No commit created.

## SRCH-005 hybrid ranking and HNSW depth (partial) — 2026-11-09

- Current working state: for compatible E5 embeddings, SQL caps the metadata contribution to `[0,1]` before applying the existing `0.70/0.30` blend; no-embedding metadata scores and order remain unchanged. The unused Rust `hybrid_score` helper was removed while its shared weight constants still feed SQL. `MIN_RELEVANCE_SCORE=0.35` remains unchanged because the available labels cannot safely calibrate a pure-vector exception. E5 ANN requests use transaction-local `hnsw.ef_search=200` and `hnsw.iterative_scan=strict_order`; non-ANN requests use the existing single-query path. The public `StationResult.score` schema in `api/openapi.yaml` now removes its incorrect maximum of 1 and describes the bounded hybrid versus possibly greater-than-1 metadata-only score; runtime output is unchanged. `docs/service-diagrams.html` describes the verified ANN union, hybrid score, and current service gate.
- Fusion comparison: an offline rerank of the **same raw PostgreSQL candidates** from the 50 labelled positive queries compared current 0.70/0.30, capped metadata 0.70/0.30, and weighted RRF with `k=60`, under the existing 0.35 gate. Candidate-level Recall@5/10/MRR was `0.948/0.955/0.930` for both blends and `0.923/0.965/0.897` for RRF. RRF lowered spoken MRR `1.000→0.883` and five semantic-probe Recall@5 `0.600→0.400`. These are candidate-level comparisons before `SearchService` genre handling, so they are not user-facing quality figures. The capped blend was selected and validated end-to-end.
- Full PostgreSQL/SearchService evaluation on pinned catalog/model: 50 E5 cases remained Recall@5/10 `0.833/0.840`, MRR `0.820`, 0 empty; exact-name Recall@5 remained `0.900`, genre `0.711`, spoken `1.000`, semantic-probe `0.600`. E5 p50/p95 was `17.8/21.2` ms in this local run, versus `14.2/17.3` in the prior SRCH-002 run; this does not establish a production trend. Metadata-only remained `0.647/0.660`, MRR `0.647`, 12 empty, p50/p95 `4.6/7.0` ms. Three targeted PostgreSQL tests verified bounded hybrid score, unchanged metadata score, vector fallback, filters, pagination, totals, and 200 ANN candidates after hard filters on 3000 deterministic synthetic vectors.
- Relevance gate evidence: five added provisionally labelled pure-semantic paraphrases returned no station (`Recall@5=0`, 5 empty), while 20 explicitly out-of-domain negatives produced two existing lexical false answers in E5 mode (`what is the stock price`, `directions to the airport`) and none in metadata-only mode. Relevant paraphrase E5 similarity ranged `0.880–0.893`; negative top similarity reached `0.903`. A similarity-only gate cannot separate them on this small catalog. Pure-vector user visibility stays closed; SRCH-002 and SRCH-005 remain partial pending more reviewed labels and model/query-format work. The two lexical false answers were present before this stage and should be revisited with SRCH-006 query cleaning.
- HNSW proof: on a separate disposable Docker DB with 3000 synthetic vectors, 1500 degraded streams, and 1000 wrong-language stations, default `ef_search=40`/iterative off produced 17 eligible results from 40 ANN rows for `LIMIT 200` (`1.237 ms`). Transaction-local `ef_search=200`/`strict_order` produced 200 eligible results from 607 scanned (`9.776 ms`), with the partial HNSW index in both [full plans](roadmap/srch005-hnsw-depth.txt). In a single PostgreSQL session, GUCs were `40/off` before, `200/strict_order` inside, and `40/off` after COMMIT. These synthetic plans do not prove production latency or prepared-plan behavior.
- Verification: `cargo fmt --check`, `cargo test --test search_eval` (2 passed, 1 ignored), all three targeted PostgreSQL ANN tests, metadata evaluator, E5 evaluator, `cargo test --test openapi_contract` (12 passed, including the score-above-1 schema check), and `git diff --check` passed. Windows `cargo clippy --all-targets --all-features -- -D warnings` stopped in third-party `onig_sys` (`LNK1114`); Windows `cargo test` ran 210 library tests, with 195 passed and the same 15 sandbox-dependent socket, local HTTP, and file tests failing. Full-suite/strict-Clippy success is not claimed. All evaluation/truncation used `rockeval_srch002_tests`; a read-only final SQL count confirmed the preserved inspection `rockeval` database remains at 41 active stations and 41 E5 vectors. Next step: review labels and decide whether SRCH-006/query format or a larger catalog can support safe pure-vector calibration; SRCH-004 has not started.

## SRCH-002 independent E5 ANN candidate branch — 2026-11-09

- Current working state: `src/persistence/postgres.rs` adds a bounded ANN candidate branch ordered by `embedding::vector(384) <=> query::vector(384)` and unions its IDs with the bounded lexical branch before the unchanged final score. The ANN parameter is set only for `intfloat/multilingual-e5-small` / `onnx-v1` / dimension 384, matching the existing partial HNSW index. Queries without that provenance retain the lexical path without a 384-dimension cast. The ANN branch applies retired, language, country, exclusion, and selected-stream health filters. HTTP contract and final score formula are unchanged; the search flow in `docs/service-diagrams.html` remains accurate at its current abstraction level.
- Targeted PostgreSQL checks: two ignored tests in `tests/postgres_integration/search_ann.rs` passed against separate disposable Docker database `rockeval_srch002_tests`. They prove repository retrieval of a vector-only station, metadata/no-vector/other-model/wrong-dimension fallback, language/country/exclusion/health filters, total count, and stable pages. They also explicitly pin the current full-`SearchService` limitation: a pure vector-only match is removed by its 0.35 minimum score gate. Run only this module with `TEST_DATABASE_URL` pointed at an isolated disposable DB, `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1`, and `cargo test --test postgres_integration search_ann -- --ignored --test-threads=1`; both tests truncate that database.
- Fixed-catalog comparison: the metadata-only 50-query run kept all ranked-ID lists and quality metrics unchanged from SRCH-011 (`Recall@5/10=0.647/0.660`, `MRR=0.647`, 12 empty, p50/p95 `4.3/6.4` ms). E5 on the same pinned model/catalog improved `Recall@5/10` from `0.713/0.720` to `0.833/0.840`, `MRR` from `0.700` to `0.820`, and empty responses from 5 to 0 (p50/p95 `14.2/17.3` ms; previous local SRCH-003 run `12.2/16.3`). Twenty-six ranked-ID lists changed; six previous labelled misses were recovered and no new labelled miss appeared. This is a diagnostic 41-station catalogue with preliminary labels, not a production quality or latency claim.
- ANN plan evidence: on 3000 synthetic E5-compatible vectors used **only to inspect the plan**, PostgreSQL chose `Index Scan using station_embeddings_e5_small_hnsw_cosine_idx`; the branch returned 40 rows for `LIMIT 200`, with `Execution Time: 1.160 ms` under `hnsw.ef_search=40`. The [full EXPLAIN ANALYZE](roadmap/srch002-hnsw-plan.txt) is retained. HNSW candidate depth, post-filter underfill, prepared-query plan reuse, and production-scale latency remain unverified.
- Known limitation and status: this stage is partial for public pure-vector retrieval. The unchanged final score gives semantic-only matches at most 0.30, below `SearchService`'s 0.35 gate. Five semantic probes and five clearly unrelated requests showed overlapping E5 similarity (roughly 0.87–0.92), so no uncalibrated exception was added. SRCH-005 must calibrate score/gate and verify precision before such results become visible. The preserved inspection database `rockeval` was not reset for this stage; evaluation used `rockeval_srch002_tests`.
- Verification: `cargo fmt --check` passed; the two targeted PostgreSQL tests, metadata evaluator, and E5 evaluator passed. Windows `cargo clippy --all-targets --all-features -- -D warnings` stopped in third-party `onig_sys` (`LNK1114`). Windows `cargo test` completed 196 library tests and failed the same 15 sandbox-dependent socket, HTTP, and file tests seen before this stage. Full-suite/strict-Clippy success is not claimed. A read-only post-evaluation SQL count confirmed the preserved `rockeval` inspection database still has 41 active stations and 41 E5 vectors. SRCH-005 has not started.

## SRCH-003 playable lexical prefilter — 2026-11-09

- Current working state: PostgreSQL selects the same preferred non-retired stream and rejects `degraded` health before the bounded candidate prefilter. The selected stream fields pass into final scoring without a second selection. The prefilter now includes the station-name trigram term before `LIMIT`, so equal-tag candidates no longer win solely by earlier ID. Hard language/country/exclusion filters, final score formula, and stable score/ID pagination remain unchanged. HTTP behavior and schema are unchanged; `docs/service-diagrams.html` remains accurate.
- Targeted database proof: two ignored tests in the existing `postgres_integration` target passed against a separate disposable Docker database `rockeval_srch003_tests`: 220 degraded early-ID matches cannot exclude a late playable station; a late-ID trigram candidate outranks 220 equal-tag matches. The second test also checks two-page ordering, total count, and excluded IDs. The tests require `TEST_DATABASE_URL` and `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1` because they truncate stations in that test database. Run only this module with `cargo test --test postgres_integration search_prefilter -- --ignored --test-threads=1`; the target does not serialize its tests by itself.
- Same-fixture SRCH-011 comparison: the metadata-only and E5 evaluations passed again on the pinned 41-station RockCatalog in the saved `rockeval` Docker database, using the same deterministic parser and E5 model/tokenizer hashes recorded below. All 50 ranked-ID lists were identical to the previous baseline in each mode. Metadata quality remained Recall@5/10 `0.647/0.660`, MRR `0.647`, 12 empty; E5 remained `0.713/0.720`, MRR `0.700`, 5 empty. Metadata p50/p95 was `6.0/13.7` ms (earlier two runs `4.3/6.6` and `4.3/6.5`); E5 was `12.2/16.3` ms (earlier `12.3/18.5` and `12.1/14.3`). This small local fixture does not establish a production latency trend or exercise prefilter overflow.
- Verification: `cargo fmt --check` passed; the two targeted PostgreSQL integration tests and both baseline evaluators passed. Windows `cargo clippy --all-targets --all-features -- -D warnings` again stopped in third-party `onig_sys` (`LNK1114`). Windows `cargo test` stopped before tests with incremental-cache hard-link warnings and `E0463` resolving crate `rockserver`. The existing Linux Docker evaluator compiled and passed, but that image lacks `cargo-clippy`; a full Linux `cargo test --locked` container failed during compilation when Docker returned `unexpected EOF`. After Docker restarted, the isolated database was recreated on a named volume, the E5 evaluator passed again (Recall@5/10 `0.713/0.720`, MRR `0.700`, 5 empty), and direct SQL confirmed 41 active stations and 41 E5 vectors. No full-suite success is claimed.
- Next step: investigate independent vector candidate retrieval in SRCH-002 after user confirmation. Product review of the 50 relevance labels and a larger catalog remains necessary for a release-quality comparison.

## SRCH-011 diagnostic search baseline — 2026-11-09

- Current working state: added a manually labelled 50-query set tied to checksum-pinned RockCatalog `2026.08.2` (41 stations) and an opt-in evaluator that resets only an explicitly designated disposable PostgreSQL database, imports that exact catalog, runs the real `PostgresStationRepository` search path, and reports Recall@5/10, MRR, empty responses, and p50/p95 request latency by category and overall. Metadata-only mode is the default; optional `onnx-local` mode embeds the imported documents and queries from one local E5 model and reports model/tokenizer SHA-256 and model provenance. ONNX configuration and model loading are checked before the database reset. The fixed catalog is a small diagnostic fixture, not representative of production catalog quality.
- Measured baseline on the fixed 41-station catalog and 50 labelled queries, using the actual PostgreSQL repository SQL and deterministic intent parser. Both runs in each mode produced identical ordered station IDs for all 50 cases and identical quality metrics; latency varied. Metadata-only: Recall@5 `0.647`, Recall@10 `0.660`, MRR `0.647`, 12 empty responses, p50/p95 `4.3/6.6` and `4.3/6.5` ms. E5 ONNX: Recall@5 `0.713`, Recall@10 `0.720`, MRR `0.700`, 5 empty responses, p50/p95 `12.3/18.5` and `12.1/14.3` ms. The five semantic probes improved from Recall@5 `0.000` to `0.600`; exact-name Recall@5 stayed `0.750`.
- Provenance: catalog `2026.08.2`, SHA-256 `3fa20dca94fc059bd433a47b9fba9bb6d5e5e1aa2957a5ffb58b2a7b20b1d74d`; E5 `intfloat/multilingual-e5-small/onnx-v1/384`, model SHA-256 `ca456c06b3a9505ddfd9131408916dd79290368331e7d76bb621f1cba6bc8665`, tokenizer SHA-256 `0b44a9d7b51c3c62626640cda0e2c2f70fdacdc25bbbd68038369d14ebdf4c39`; Linux ONNX Runtime 1.23.2 archive SHA-256 `1fa4dcaef22f6f7d5cd81b28c2800414350c10116f5fdd46a2160082551c5f9b`; disposable `pgvector/pgvector:pg17` image digest `sha256:7d0a41464797aeb9862dfdc0bbf1526b82cfd324cdd8036df19e3545f4a9ccb8`. Model/tokenizer/runtime archives were checked against official pinned hashes before use. The Linux evaluator built from the repository's pinned Rust 1.98 Docker base.
- Preserved inspection database: Docker container `rockserver-srch011-eval-8bdc1608` on `127.0.0.1:61252`, with 41 active stations and 41 matching E5 embeddings after the final run. Access without a password using `docker --context desktop-linux exec -it rockserver-srch011-eval-8bdc1608 psql -U rockeval -d rockeval`; the disposable database accepts trusted local connections only and is separate from the existing `.env` database. The first `--rm` container disappeared when Docker Desktop disconnected during a full-suite build; the database was recreated and reloaded from the pinned catalog on named volume `rockserver-srch011-data-8bdc1608`. `docker --context desktop-linux stop rockserver-srch011-eval-8bdc1608` now preserves its data. When inspection is finished, remove the stopped container with `docker --context desktop-linux rm rockserver-srch011-eval-8bdc1608`, then remove the volume with `docker --context desktop-linux volume rm rockserver-srch011-data-8bdc1608`. The independent Docker network is `rockserver-srch011-net-8bdc1608`.
- Known limitations: the curated 41-station development catalog and preliminary relevance labels are not representative of production quality; spoken/semantic labels need product review before becoming a release gate. The deterministic parser was used, so these figures do not evaluate YandexGPT intent quality. The HNSW retrieval plan remains unmeasured because current SQL has no vector retrieval branch. An unused standalone PostgreSQL cluster was created under ignored `target/srch-011-pg-8bdc16083f9a46318131d5c472d0e39b` before the Docker-only direction; it is stopped and was never used for evaluation or connected to the `.env` database.
- Verification: the opt-in PostgreSQL evaluator passed twice in metadata-only Windows mode and twice in E5 Linux Docker mode; all ranked lists and quality metrics matched within each mode. The optional ONNX evaluator compiled successfully in the pinned Linux Rust image. Final `cargo fmt --check` and the fixture/metric tests passed. Strict Windows `cargo clippy --all-targets --all-features -- -D warnings` and targeted all-feature check stopped in third-party `onig_sys` with `LNK1114`; full Windows `cargo test` failed 15 unrelated sandbox-dependent tests among 211 library tests (socket error 10013 and local HTTP/file fixtures). These failed checks were not rerun after the documentation-only update.
- Next step: review the 50 relevance labels, then compare SRCH-003 against this diagnostic baseline on the same catalog and model after user confirmation.

## Search improvement roadmap reconciled — 2026-11-09

- Current working state: documentation-only update to `docs/roadmap/voice-search-improvements.md`; the server search behavior and public API are unchanged. SRCH-001 (ONNX blocking-task session pool) is implemented, and query parsing and embedding already run concurrently. PostgreSQL search still selects lexical candidates before vector scoring; the available HNSW index does not retrieve independent semantic candidates.
- The roadmap now starts with a reproducible search-quality baseline (SRCH-011), then fixes SQL prefiltering (SRCH-003), adds vector retrieval (SRCH-002), and calibrates ranking (SRCH-005). Language safety, embedding lifecycle, taxonomy, LLM resilience, and observability follow with explicit acceptance checks. RockCast audio work remains a separate client task.
- At the time of this roadmap reconciliation there was no golden query set or measured recall/MRR; the SRCH-011 section above records the later diagnostic baseline. Production-scale quality and HNSW plans remain unverified.
- Verification: `cargo fmt --check` passed, and `cargo test search::` passed (45 search unit tests). Strict Clippy failed while building `onig_sys` (`LNK1114`, unable to overwrite `libonig.a`), including a single-job retry. `cargo test` compiled the project but failed 15 of 211 library tests in this sandbox; socket tests reported Windows error 10013, and local HTTP/file-storage fixtures were unavailable or timed out. PostgreSQL and live-provider tests were not run. No application code was changed.
- Next step recorded at that time: implement SRCH-011 on a fixed catalog snapshot. The later SRCH-011 result above supersedes this action.

## Device voice reliability: interpreter rescue and wake-word stripping — 2026-10-26

- Diagnosis from the ESP32 board (RE-8): every spoken device command answered «Команда не поддерживается» (`VOICE_UNSUPPORTED=7`). Serial capture with exact stream error codes showed the device branch and the command pipeline healthy (a recorded «Роксервер стоп» executed twice); failures came from interpretation. Two measured modes: `intent_resolution_failed` when the LLM provider errored and the transcript missed the narrow fallback whitelist (device state 14), and `unsupported_intent` when the provider returned `unknown` for a valid command — no deterministic rescue existed for an `unknown` verdict (device state 7).
- The interpreter now rescues `unknown` verdicts through the local deterministic classifier whenever a basic-command token is present, and the outage fallback vocabulary grew to the verified core commands: старт/продолжи (resume), лайк/избранное (add_favorite), громче/тише (volume_change ±5) alongside the existing стоп and genre words. Unrelated speech («какая погода») still yields `unknown`/`intent_resolution_failed` and never becomes radio playback.
- A second measured failure: the recognizer glues the spoken wake word to the command — transcript «Роксерверрок» contains no «рок» token, so the search phrase classified as `unknown` every time. Device sessions now strip the wake word («роксервер», «рок сервер», «рок-сервер», glued forms included) before interpretation and search ranking; the result frame still echoes the original transcript.
- Post-deploy board verification (synthetic TTS through the device microphone, serial log with STT transcripts): «Роксервер стоп» → `intent=stop status=succeeded`; «громче» executed through the command pipeline; «Роксервер рок» transcripts read exactly «Роксерверрок». One flaky sample stays open: a single «тише» returned a failed command result with no `device.command` reaching the board.
- Verification: sequential `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` passed (285 tests, then 287 with wake-word strip tests). OPS-001-D deployed `d0b7f6e04565d433d69b99d6dae3003c8386410c` with `status=succeeded`, `readiness=passed`, `yandex_keys=4`; transient infra failures (Docker Hub TLS timeout, SSH banner timeout, a Docker context file lock) cleared on retry.
- Known remaining gaps, by design or open: «дальше»/«назад» stay manifest-gated `capability_not_supported` until firmware declares `next`/`previous`; `add_favorite` with nothing playing is a terminal `station_not_found`; resume after stop executes the command but the firmware player does not restart playback; owner live-voice verification is pending.

## Device voice intents and list-based voice search — 2026-10-25

- Implements items 1–2 of `rock-esp32/docs/plan-voice-control.md` inside the opt-in device voice flow (`surface_id=voice.main` device sessions). The structured interpreter schema gained `resume` and `add_favorite`; the system prompt describes every supported action language-neutrally, including the default ±5 relative volume step. The deterministic outage fallback is deliberately unchanged and does not cover the new intents.
- Control intents now execute through the same command pipeline as device buttons: stop/resume route playback actions, `volume_change` routes the interpreter's signed `media.volume` delta, and station navigation is manifest-gated — the current ESP32 firmware manifest declares only play/pause/stop, so «дальше»/«назад» return `capability_not_supported` without touching playback and will work without server changes once a firmware manifest declares `next`/`previous`. `add_favorite` writes the device's currently reported station into the personal-data store behind `POST /api/v1/sync` (the RE-15 star and RockMobile path): idempotent, confirmed only after the stored outcome shows the live record, with the new `favourite_limit_exceeded` stream error; no current station is a terminal `station_not_found`.
- Voice search no longer executes server-side. A recognized station request terminates in the ranked station list (`VoiceStreamResult` with `intent=play_radio`, up to the session limit) and the device itself plays the first entry through the same `station.play_station` path as a catalog tap — RockMobile autoplay semantics. Empty results remain `station_not_found`, a failed search reports `search_unavailable`, and the equal-top-score clarification is gone because the visible list resolves ambiguity. Terminal command results (`VoiceDeviceCommandResult`) now echo a typed `intent` on both success and failure.
- Anonymous, RockMobile, RockCast, and web voice sessions are unchanged: the legacy result frame never carries the intent marker. The current ESP32 firmware (start frame without `surface_id`) keeps today's behavior exactly; enabling the new flow needs the rock-esp32 follow-ups recorded in `docs/tasks.md`.
- Verification: sequential `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` passed (204 library tests, voice stream API 19/19, OpenAPI contract 11/11; 281 tests total). Live-provider and PostgreSQL suites remain gated. Docker built the Rust release and Web assets from commit `aa352f9`.
- Deployment: OPS-001-D deployed `aa352f9bc70618b77fb7b3fdbcb800ff2970699d`; the remote worker reported `status=succeeded` and `readiness=passed`. The first local build stalled on a Docker Hub layer; the retry reused the cached layers and reattached successfully to the same remote release.
- Next step: firmware adoption in rock-esp32 (start-frame `surface_id`, result handling by `status`/`intent` with autoplay-first, error-code mapping), then live verification of the seven commands and voice search.

## Device voice command fallback — 2026-10-22

- After the ESP32 bearer was refreshed, two live requests recorded non-silent audio and received `intent_resolution_failed` after speech recognition. The failure occurs in the server's structured command interpreter.
- The structured interpreter now uses the existing local command classifier when its provider fails or returns an invalid command. The fallback preserves basic rock/jazz/metal genre requests and stop/volume commands. Provider failures are logged without transcripts or credentials.
- The public voice protocol is unchanged. Local checks and deployment status are recorded in `docs/tasks.md`; production still needs the updated server release before the radio can benefit from this fallback.

## Web player relay reconnect — 2026-10-20

- The relay deliberately ends each stream after 60 minutes (`STREAM_LIFETIME`); an upstream EOF or read timeout can end it sooner. The Web player's `<audio>` previously had no `ended` handler and treated `error` as terminal, so playback stayed stopped until the station URL was reloaded.
- The Web player now reloads the same station after `ended` or `error`, and after 20 seconds of continuous buffering. Reconnect uses up to five delayed attempts with backoff and jitter; a user pause or station change cancels pending timers. The existing Retry action remains available after attempts are exhausted.
- Verification: `pnpm typecheck`, 48 Web tests, `pnpm build`, `cargo fmt --check`, strict Clippy, and `cargo test` passed sequentially. The existing Web suite does not simulate a timed media-stream cutoff. An initial SSH attempt in the sandbox lacked the trusted host key; the normal operator context verified the host and used the configured key successfully.
- Deployment: OPS-001-D deployed `e2fe35ac52da7ae00e3be3cc938d25486287d945` with `status=succeeded`. Public readiness and the Web page returned HTTP 200, and the page served the new `index-CtKr2FDc.js` bundle.
- Next step: verify automatic reconnection during live browser playback beyond one hour.

## Legacy ICY relay support — 2026-10-17

- Reproduced the upstream status line `ICY 200 OK` for catalog station `rb-96427c67-0601-11e8-ae97-52543be04c81` (`http://79.120.77.11:9003/`); the existing HTTP client rejected it before audio delivery, leading to relay `502 upstream_unavailable`.
- RockServer now accepts a bounded legacy ICY response from a revalidated, pinned plain-HTTP destination after the normal HTTP client rejects the response. Existing audio/metadata parser, authentication, URL/IP/redirect policy, connection cap and cancellation remain in use. HTTPS and conventional HTTP retain the ordinary client path.
- Local deterministic ICY tests verified interleaved audio/metadata, clean audio, malformed source errors and disconnect slot release. Existing HTTP, SSRF and redirect tests passed in the complete suite. OpenAPI documents the additional upstream response form; `docs/service-diagrams.html` remains accurate because the relay topology is unchanged.
- Verification: sequential `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` passed. PostgreSQL and live-provider opt-in suites remained ignored. OPS-001-D deployed `d71eec847e2be300f8efe04a614e503c05964ecc`, and public readiness returned HTTP 200. The owner confirmed audible playback of this station and `1-fm-classic-rock` in the authenticated Web player; production access logs recorded HTTP 200 for both `/stream` requests.
- A separate 502 appeared for T-Rock (`rb-3493572b-9798-40b2-98fb-aef2295b6133`): its unrelated HTTPS source host `trock.fluidstream.eu` did not resolve in a direct DNS check. An overbroad rollback interpretation briefly redeployed prior release `8c1f8189be7e30f72e26af9e1a32df2273bb1521`; after owner clarification, OPS-001-D restored `d71eec847e2be300f8efe04a614e503c05964ecc` with `status=succeeded` and readiness passed. This DNS failure remains a catalog/upstream limitation, not an ICY regression.
- Next step: separately investigate T-Rock's unavailable source; retain the ICY fix in production.

## ESP32 and device-control status sync — 2026-10-17

- Reconciled the RockServer device-control roadmaps and service diagram with the
  accepted firmware/hardware records in `rock-esp32`: DC-017, DC-018 and the
  product extension DC-039 are complete; the radio's local player/audio and
  Chromecast client are implemented and the owner confirmed the physical
  speaker. DC-040 remains in progress only for the separate 24-hour integrated
  soak tracked as RE-10.
- DC-019/DC-020 remain deferred until sensors are available. ESP32 PTT and wake
  word remain unimplemented. Local CASTV2 on the radio is not RockServer remote
  Cast support: RS-7 and RockMobile RM-3 remain open.
- Scope: documentation only; no API, fixture, runtime or deployment behavior
  changed. No documentation files were deleted: the candidate older progress
  notes contain hardware evidence, while superseded analytics designs are
  already labeled as historical in this status log.
- Verification: reviewed the ESP32 plan, hardware acceptance records, server
  device-control roadmap and OpenAPI implementation markers; `git diff --check`
  passed. Build and test suites were not run for this documentation-only update.

## Documentation audit — 2026-10-16

- Reconciled [architecture notes](architecture.md) with the current runtime, OpenAPI contract, and migrations. The document now correctly records the implemented optional Yandex SpeechKit buffered-v1/streaming-v3 adapters, actual WebSocket voice limits, native-device voice admission, the required PostgreSQL process startup path, and the partial E5 cosine HNSW index from migration `0005`.
- Confirmed that listening/search analytics remains proposal-only: no analytics tables or writes exist in migrations or Rust modules. Existing `history_records` remains the separate client-synchronised personal-data feature.
- Scope: documentation only; no runtime, API, migration, or deployment behavior changed.
- Verification: sequential `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test`, and `git diff --check` passed. The ordinary suite ran 195 library tests plus target and API suites; PostgreSQL and live-provider suites remained explicitly ignored.

## Minimal server-side listening/search history plan — 2026-10-16

- Replaced the earlier detailed analytics and online-profile design with [a three-table proposal](listening-search-analytics-plan.md): `search_history`, `relay_listening_sessions`, and `listening_track_observations`. MIN-001—MIN-003 supersede AN-001—AN-007 below.
- Goal: collect server-visible search text, authenticated station connections and per-connection song metadata without new client analytics events. Next-search personalization reads bounded recent history; dedicated profile tables and event journals are deferred.
- Verified constraints: search/voice may be anonymous or use a shared application token; personal attribution requires an already-transmitted valid user session. Only relay traffic is observed. Exact search-to-choice links, impressions and manual-switch reasons are unavailable without additional client context.
- Scope: documentation only; no code, migrations, API or client behavior changed. Queue/checkpoint freshness and per-listener ICY accuracy remain design limitations, not measured guarantees.
- Verification: sequential `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` passed; `git diff --check` passed. Opt-in PostgreSQL/live-provider suites remained ignored. The proposed tables and personalization remain unimplemented and are not validated by these checks.
- Next step: discuss MIN-001 identity coverage and the three-table schema with the search developer; then agree a simple personal ranking rule and stable pagination.

## Real-time search personalization design — 2026-10-16

Superseded by the minimal server-side plan above; the dedicated online-profile design is no longer required for the first stage.

- Expanded [the analytics plan](listening-search-analytics-plan.md) with required online personalization: per-user durable feature projections, short-lived listening contexts, versioned search snapshots, bounded personalized candidate retrieval/ranking and a separate projection cursor.
- Specified signal strength, time decay, reconnect/progress deduplication, explicit-intent priority, anonymous/cold-start behavior, stable paging, deletion epochs and generic fallback. Proposed freshness/latency targets are design goals, not measured guarantees.
- Current stage: planning only. AN-007 follows the basic event stages without waiting for daily reports, genre inference or model retraining. No implementation, migrations or API changes.
- Verification: sequential `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` passed; `git diff --check` passed. Opt-in PostgreSQL/live-provider suites remained ignored. These checks do not validate the unimplemented online profile or its proposed SLOs.
- Next step: agree profile/event schemas, identity propagation, weights, context lifetime and measurable SLOs with the voice-search developer.

## Listening and search analytics design — 2026-10-16

Superseded by the minimal server-side plan above; client analytics events and detailed reporting are outside the first stage.

- Added [the Russian-language discussion plan](listening-search-analytics-plan.md) for the voice-search developer: proposed table formats, write lifecycle, correlation IDs, architecture diagram, worked scenario, quality metrics, export shape, retention/deletion, failure handling and phased acceptance criteria.
- Current stage: design only, AN-001 pending discussion. No application code, migrations, HTTP contracts, clients or deployed behavior changed.
- Verified baseline: relay currently uses independent upstreams and process-local metadata; search can be anonymous; existing client-synced `history_records` remains separate. Proposed airplay attribution preserves per-upstream evidence instead of assuming a single station timeline.
- Known limitations: schema/policies are proposals; metadata is approximate, direct/offline playback is outside relay coverage, and actual analytics collection is not implemented.
- Verification: sequential `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` passed; `git diff --check` passed. Opt-in PostgreSQL/live-provider suites remained ignored; proposed analytics tables and behavior are not implemented or tested by these checks.
- Next step: discuss event contracts, playback correlation, retention and success metrics with the voice-search developer before AN-001 implementation.

## Apache-2.0 adoption, contributors recognition, and ecosystem cross-linking — 2026-10-10

- Adopted Apache License 2.0 (`LICENSE` file with `Copyright 2026 Aleksandr Morozov and contributors`) and added `CONTRIBUTORS.md` acknowledging Aleksandr Morozov and ArtVal across repositories (`rockserver`, `rockcast`, `rockmobile`, `rockcast-station-catalog`).
- Added `license = "Apache-2.0"` in `Cargo.toml` (`rockserver`, `rockcast`) and updated `README.md` License sections.
- Updated GitHub metadata (About description, topics, homepage URL) for `rockserver`, `rockcast`, `rockmobile`, `rockcast-station-catalog`, and `rocklight` to improve Googlebot crawling and GitHub topics discoverability.
- Updated `README.md` across `rockserver`, `rockcast`, `rockmobile`, `rockcast-station-catalog`, and `rock-esp32` with an interlinked `## Ecosystem` section linking all components to each other and to `https://rockplatform.win`.
- Verification: sequential `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` in `rockserver`.

## Voice search paging follows RockCast — 2026-10-02

- Root cause: `/api/v1/voice/stream` returns at most 10 candidates, and the cabinet previously treated that response as the complete list with `hasMore=false`.
- RockCast behavior confirmed in `src/app/actions/poll/voice.rs` and `src/app/actions/catalog.rs`: show candidates, strip spoken command words from the transcript, then start normal paginated station search and continue loading by offset. The cabinet now follows that sequence using its existing 20-station paging hook and infinite-scroll footer. Text typing and genre selection leave voice results explicitly; a failed first page retains the candidate preview and offers retry.
- Verification: sequential frontend typecheck, 48/48 frontend checks, frontend build, cargo fmt --check, strict Clippy, and cargo test passed. Real voice recognition and end-to-end scrolling remain for a manual user pass. Commit 64f7871 pushed to origin/master and deployed (status=succeeded, readiness=passed). Production serves assets/index-DLhxuI0t.js and /health/ready returns HTTP 200.

## Device voice search filter correction — 2026-10-25

Device `voice.main` station requests now rank using the already classified genre, mood, language and country filters. Deterministic text normalization still supplies ranking terms; the search LLM no longer reinterprets the same transcript. Anonymous and legacy voice sessions retain their existing search path and wire shape. The protocol description was updated without changing JSON fields.

Local checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings` and `cargo test` passed, including a device voice test whose classified filters deliberately differ from the transcript. PostgreSQL and live-provider tests remained ignored by their environment gates. This change is local and has not been deployed; the ESP32 firmware and hardware voice flow still require their own checks. The optional command fallback vocabulary was left unchanged as requested.

## Automatic browser voice search — 2026-10-02

- Implemented the RockCast-style PCM amplitude detector: 350 ms startup calibration, 1 s silence after speech, 4.5 s initial silence timeout, and an 8 s continuous-speech guard. Automatic commit preserves buffered pre-ready speech and the final partial PCM frame; processing status comes from the session event.
- Removed Finish and Cancel buttons. The microphone stays enabled and its second click cancels immediately during permission, capture, or recognition. Cancelled/late results cannot change the catalog; late permission grants release the microphone without opening a socket.
- Verification: sequential frontend typecheck, tests (48/48), production build, cargo fmt --check, strict Clippy, cargo test. Physical microphone, noisy-room behavior, and live SpeechKit recognition require a manual user check; the detector is an amplitude heuristic, not a speech classifier. Database/live-provider tests remain gated.
- Deployment: commit 27b2645 pushed to origin/master and deployed successfully via the standard script (status=succeeded, readiness=passed). Production serves the verified assets/index-BLi5pzay.js bundle; /health/ready returns HTTP 200. Real microphone acceptance remains a manual user check.

## DEPLOY: stages 8–9 and sliding browser sessions deployed (2026-10-02)

Release commits `b03c463` (stage 8 infinite paging + stage 9 voice search) and `ddc1fb6` (long-lived sliding browser sessions) were pushed to `origin/master` and deployed to the production VPS via `deploy/ops-001-d.ps1 -Action deploy`:
- Remote deploy status: `status=succeeded` (worker PID 1608359, `log=/home/rockserver/logs/deploy-ddc1fb6e7319448238562996d4ce371347cc816f.log`); image `rockserver:sha-ddc1fb6e7319448238562996d4ce371347cc816f` (`sha256:7df5d3124e092a1eb190e96b76e4fa0401b3996f6d199b10ba5ba2f29f0f74e5`), readiness `readiness=passed`, 4 allowlisted Yandex env keys copied.
- Post-deploy verification on `https://rockplatform.win/`: home and `/health/ready` return HTTP 200 (account migrations including `0026_add_browser_session_absolute_expiry.sql` are applied before readiness passes); the site serves `assets/index-BtS9bSRs.js` — the exact bundle hash of the locally verified stage-8/9 build; `/voice-worklet.js` is served with `text/javascript`; `GET /api/v1/voice/stream` without a WebSocket upgrade answers 400 exactly per the OpenAPI contract, and `POST /api/v1/auth/browser-session` from a direct peer is refused with 403 as before (trusted-proxy path unchanged).
- Current working state: the deployed cabinet now includes table-by-default catalog with infinite scroll, browser voice search (anonymous voice stream, QA-fixture verified; real-microphone recognition still pending a manual user pass), and sign-in sessions with a 30-day sliding idle window capped at 180 days. Pending user verification on real devices: passkey sign-in persistence across weeks, real-microphone voice search, and external radio playback.

## AUTH-001: long-lived sliding browser sessions (2026-10-02)

Browser sign-in now behaves like mainstream consumer sites instead of expiring after a fixed 30 minutes. No auth semantics beyond lifetime changed: passkey ceremonies, CSRF, the trusted-proxy proof, logout revocation, and the fresh-passkey requirement for account deletion are untouched.
- Policy (`src/auth/mod.rs` constants): a **30-day sliding idle window** renewed by authenticated traffic, capped by an **absolute 180-day lifetime** from the passkey sign-in that created the session. Reaching either bound requires a fresh passkey ceremony; the browser then shows the existing «Сессия браузера завершена» gate.
- Migration `0026_add_browser_session_absolute_expiry.sql` adds `browser_sessions.absolute_expires_at` (NOT NULL). Existing rows get `absolute_expires_at = expires_at`, so no already-active session is silently extended; only new sign-ins receive the 180-day ceiling.
- Persistence (`src/persistence/account_postgres/browser.rs`): both session resolvers (`browser_session_user`, `browser_session_user_with_csrf`) additionally check `absolute_expires_at > now()` and, on success, best-effort call the new `renew_browser_session` — one indexed UPDATE that only writes when less than half of the idle window remains and caps the new expiry with `LEAST(now() + idle, absolute_expires_at)`. Renewal failures are logged and never fail the authenticated request. Session creation (`create_browser_session_with_policy`, and the registration transaction in `passkeys.rs`) writes both lifetimes from PostgreSQL's clock.
- Cookie (`src/http/auth.rs`): `rockserver_browser` Max-Age now matches the absolute lifetime (180 days) on both issuance sites (registration and login); the database, not the cookie, enforces the idle window.
- OpenAPI: the `RockserverBrowserCookie` security-scheme description now documents the sliding/absolute lifetimes (the wire contract itself is unchanged).
- Tests: the gated PostgreSQL integration suite gained `postgres_browser_session_sliding_window_and_absolute_cap` (policy issuance resolves; a past absolute cap rejects despite an open sliding window; renewal of a below-threshold session keeps it resolvable and never resurrects a capped one); existing `NewBrowserSession` literals were updated for the new field. Unit suites are unchanged because lifetime enforcement lives entirely in SQL.
- Checks (sequential): `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test` — all passed; PostgreSQL integration tests were not run (no disposable `TEST_DATABASE_URL`).
- Known limitations: no user-facing list of active browser sessions yet (a stolen 180-day cookie can only be killed by changing the account or awaiting the cap); logout still revokes the single current session. Deploy of this change is recorded separately below.

## FRONTEND-REDESIGN-009: browser voice station search (2026-10-02)

Stage 9 of `docs/frontend-redesign-plan.md` is implemented locally (not deployed). The server and OpenAPI contract are unchanged — the existing anonymous `/api/v1/voice/stream` WebSocket route is used as-is:
- `web/src/voice.ts`: transport-agnostic voice session client for the `start → ready → binary PCM → commit|cancel` contract (PCM s16le mono 16 kHz, 16 000-byte frames ≤ 32 768, 60-second/960 000-sample audio cap with auto-commit, 80-second wall guard, `limit` capped at 10). After a terminal event or `cancel()` later messages are ignored, so an obsolete result can never change the visible catalog; the microphone and socket are released on every outcome. A rejected permission never opens a socket (the anonymous upgrade budget is 2 per 60 s server-side).
- `web/src/voicePcm.ts`: streaming anti-aliased downsampler (64-tap windowed-sinc with Blackman window, cutoff scaled to the 8 kHz output Nyquist, per-sample weight normalization for exact DC gain) converting the real microphone rate (44.1/48 kHz) to Int16 16 kHz; the sub-millisecond block tail is dropped rather than zero-padded. Audio never comes from a compressed-container recorder API.
- `web/src/voiceBrowser.ts`: same-origin anonymous WebSocket (no Authorization header; the browser cookie is not a native credential and no device secret or deployment token reaches the client) plus the getUserMedia → AudioContext → AudioWorklet tap (`web/public/voice-worklet.js`, ScriptProcessor fallback) capture graph whose `close()` stops tracks, disconnects nodes, and closes the context.
- `web/src/useVoiceSearch.ts` + `web/src/components/VoiceSearchPanel.tsx` + `Header.tsx` mic button: explicit mic click → permission request → recording (timer, «Завершить», «Отменить») → recognition → transcript «Распознано: …» and candidate list. Results never auto-play; text search stays available and displaces the voice issuance.
- `AccountCentre.tsx` integration: voice candidates are their own finite issuance (footer «Показаны все станции (N)», no infinite scroll, no re-run of the transcript through the text search); recording/permission/processing pauses the player and afterwards restores only a stream that was playing on the same station (a previously stopped stream stays stopped, manual changes during recording win); typing a query or picking a genre dismisses the voice view back to the cached stage-8 catalog pages. Failure states are distinct: unsupported browser, denied permission, missing/busy microphone, connection/upgrade failure (mentions the request-limit possibility — the WS API cannot distinguish a rejected upgrade from a lost connection), server/provider timeouts, «Речь не распознана», and the empty-result state with a text-search hint.
- Fixtures: `web/src/voiceFixture.ts` installs a synthetic 44.1 kHz microphone (real downsampler, tone/silence) plus permission/device failure injection only from the `?voice-fixture=…` URL parameter (removed from the URL immediately; no credentials); `web/tests/browser-harness.mjs` gained a minimal validating RFC 6455 server for `/api/v1/voice/stream` (`--stage9` family: normal result, `--stage9-silence`, `--stage9-empty`, `--stage9-timeout`, `--stage9-provider`, `--stage9-429`, `--stage9-drop`, `--stage9-late`) that logs protocol violations, serves `/voice-worklet.js`, and makes the first voice candidate the playable stage-4 station for pause/restore checks.
- Tests: `web/tests/voice.mjs` executes the real session state machine (start-frame shape, buffered-until-ready audio, frame bounds, commit tail, cancel during recording/recognition, denied permission, pre-ready disconnect, terminal error mapping, 60 s cap byte budget, dispose, wall guard, receiver-safe default timer) and the real downsampler (DC level, output rate at 48/44.1 kHz, >20 dB alias attenuation, clamping) — 17 tests; `ux-regression.mjs` gained a stage-9 suite (27 total scenarios, 44/44 web tests).
- Verification (local harness browser at 390/800/1440 px, fixture microphone): record → finish → transcript «рок радиостанцию» with 6 candidates and the finite footer on every width; manual station start (no autoplay); a second recording paused live playback (audio element paused, badge «Пауза») and cancel restored it («В эфире», advancing currentTime) while an already-stopped player stayed stopped; cancel returned the catalog to the untouched rock issuance; typing a text query dismissed the voice view into the paged jazz issuance; every failure family above rendered its own message; the fixture microphone closed in every outcome (opened === closed each time); the harness protocol log shows no violations and the committed byte count matches the 44.1→16 kHz conversion exactly; the 60-second cap auto-committed in-browser (1 920 000 bytes) in an abandoned session.
- Checks (sequential): `pnpm typecheck`, `pnpm test` 44/44, `pnpm build`, `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test` — all passed (no failures; environment-gated suites stay ignored).
- Limitations: fixture-verified only — the real getUserMedia path (permission prompt, AudioWorklet capture at the device rate) and real SpeechKit recognition against the live server were not exercised because the harness browser cannot be granted microphone access; they share the session/resampler code paths executed by the unit tests and fixtures. The voice result list is capped at 10 by protocol. The change is not deployed to the public site.
- Next step: deploy stages 8–9 together after the user's review, then a manual real-microphone pass on the live site.

## FRONTEND-REDESIGN-008: table as default view and infinite list paging (2026-10-02)

Stage 8 of `docs/frontend-redesign-plan.md` is implemented locally (not deployed):
- `web/src/paging.ts`: pure merge of server search pages — duplicate stations merge by ID, the next offset advances by the full server page length (not the number of unique rows), an empty page always ends paging regardless of `has_more`, and crossing the server's offset limit (10 000) sets an explicit boundary instead of silently lifting it.
- `web/src/useStationPages.ts`: catalog issuance hook — at most one page request in flight (a ref guard covers the gap before re-render), a generation counter drops late responses of a superseded query/genre, a next-page failure keeps the shown stations and offers a retry, and completed issuances are cached per query so returning to them restores the loaded pages without refetching.
- `web/src/components/ListFooter.tsx`: IntersectionObserver sentinel (600 px preloading, re-armed after each applied portion) plus footer states — «Загрузка станций…», next-page error with «Повторить», counter «Показано N из M», the manual «Загрузить ещё» button, the end line «Показаны все станции (N)», and the offset-boundary notice «Достигнут предел постраничного поиска (10 000)…».
- `web/src/components/StationsView.tsx` / `AccountCentre.tsx`: the table is now the default catalog view with the choice owned by the cabinet (survives section switches), the footer renders below both grid and table, the search effect was replaced by the paging hook, and favourites/history reveal already-synced records progressively (24 per step, «Показать ещё» via the same footer) without any catalog page requests; the section counters keep showing the full synced totals.
- `web/tests/paging.mjs` executes the real `mergeServerPage` logic (page-size offset accounting, ID dedup, empty page, offset boundary); `web/tests/ux-regression.mjs` gained a stage-8 suite (26/26 total); `web/tests/browser-harness.mjs` gained the `--stage8` fixture family — a 64-station pool served in 20-row pages with drift duplicates, a counted first next-page failure, slow pages for mid-flight query changes, and a synced favourites/history snapshot; every search request is logged.
- Verification (local harness browser at 390/800/1440 px): table default on every width; sequential auto-load at offsets 0/20/40/60 with exactly one request per page and no duplicate rows (58 unique of the 64-station pool with fixture repeats); grid↔table switch and a devices round trip keep the loaded data; end line, loading indicator, next-page error with a retry that does not clear the list; a query changed mid-flight keeps only the new issuance (the late response of the old query is dropped); scroll position preserved across page appends (831 px before/after); favourites 24→26 and history 24→31 revealed locally with zero extra search requests; playback continued on a single audio element through every check; no horizontal scroll at 390 px.
- Server boundary: web paging stops at offset 10 000 with the visible notice; full catalog traversal stays with the cursor catalog API (`GET /api/v1/catalog/stations`, used by RockCast for its catalog browse), not mixed into ranked search pages.
- Checks (sequential): `pnpm typecheck`, `pnpm test` 26/26, `pnpm build`, `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test` — all passed (0 failures; environment-gated suites stay ignored).
- Limitations: harness fixtures only (the stage-8 harness does not serve audio streams, so playback continuity was verified by the surviving single audio element/station, not by audible output); the offset-boundary footer text is covered by unit/static tests because reaching offset 10 000 needs ~500 requests; sync caps are unchanged (the server returns up to 500 favourite/history records per snapshot and the browser keeps 50 local history entries) — progressive reveal neither adds nor hides any record loss; the change is not deployed to the public site.
- Next step: superseded — stage 9 is implemented locally as well; see FRONTEND-REDESIGN-009 above.

## DEPLOY: Redesigned user cabinet (stages 2–7) with pairing session reuse deployed to staging (2026-10-02)

Release commit `2368c66` was built and deployed to the staging VPS via `deploy/ops-001-d.ps1 -Action deploy`:
- Images built: `rockserver:sha-2368c66a99a0e3fa28eead76d5d4b30ee4dff310` (`sha256:a10601982e4d48051884ae220b32857cd037dde9a6613e0a76f7b6cde47f7720`) and `rockserver-caddy:sha-2368c66a99a0e3fa28eead76d5d4b30ee4dff310`; the web bundle inside the image (`index-Dr613h5P.js`, `index-C_w9otA0.css`) matches the locally verified build.
- Remote deploy status: `status=succeeded` (worker PID 1516644, `log=/home/rockserver/logs/deploy-2368c66a99a0e3fa28eead76d5d4b30ee4dff310.log`); readiness probe `readiness=passed`; 4 allowlisted Yandex env keys copied.
- Post-deploy verification on `https://rockplatform.win/`: home and `/health/ready` return HTTP 200; the site serves `assets/index-Dr613h5P.js` (identical to the deployed commit's build); the redesigned anonymous gate renders at 1440 and 390 px with no horizontal overflow; a real lookup of a non-existent pairing link (`/?code=…#secret=…`) returns the terminal «Ссылка подключения недействительна» card and strips the secret from the URL; the public search API returns real stations (the first post-deploy call timed out on cold start and succeeded on retry).
- Current working state: the redesigned cabinet, persistent player, devices/Yandex Home section, QR pairing page, and pairing-approve with an active browser session (no second passkey) are live. Real-device scenarios remain pending user verification: external radio playback, passkey sign-in/registration, QR scanning from a phone, live Yandex Home OAuth/sensors.
- Next step: user's manual pass on real devices.

## FRONTEND-REDESIGN-007: stage 7 pre-release pass and defect fixes (2026-10-02)

Stage 7 of `docs/frontend-redesign-plan.md` (verify and release) — the pre-release browser pass is complete on the locally built bundle; deployment is recorded separately above:
- Full harness pass at 390/800/1440 px: catalog (search + clear, genre filter + reset, grid/table, empty result, search error with working retry), favorites (header count matches the saved list), history (fallback names), persistent player (start, pause/resume, slow-station buffering, stream error with «Повторить», next/previous, volume, live SSE metadata, exactly one audio element with playback continuing through all four sections), devices (honest cards, rename with busy+success, revoke cancel/confirm/removal, empty list with the QR explanation), Yandex Home (connected with sensors and per-property times, confirmed disconnect, OAuth round trip keeping the result message), and QR pairing (loading, active-session confirm without a second passkey, in-flight guard, success, cabinet handoff onto «Устройства» with «Только что подключено», cancel, expired link, server-down retry screen, no-session login/registration with the code kept in the URL). No horizontal scroll or overlaps at any width; long names wrap in cards and ellipsize in the player/device table.
- Defects fixed by this pass: the visible internal label «TUNER SELECTOR» was replaced with the mockup's Russian eyebrow «Прямой эфир» (`StationsView.tsx`), and `--text-dim` was raised from `#546676` (≈3.1–3.3:1) to `#7a92a5` (≥4.5:1 WCAG AA on every background where dim text renders — space, deck, table header, translucent chips). `web/tests/ux-regression.mjs` now asserts the Russian eyebrow, the absence of the English label, and the accessible dim color (20/20).
- Environment limitations recorded honestly: desktop browser at responsive widths, not a physical phone; the embedded browser suppresses native `window.prompt`/`window.confirm` (rename/revoke verified by stubbing — PATCH/DELETE calls, CSRF, list refresh, and messages confirmed) and does not route Tab focus (focus visibility verified via CSS `:focus-visible` and static tests). Fixtures are not real radio, passkey ceremonies, phone QR scanning, or live Yandex sensors; those stay pending user verification.
- Web checks: `pnpm typecheck`, 20/20 `pnpm test`, `pnpm build` passed; server checks passed sequentially — `cargo fmt --check`, strict Clippy (0 warnings), `cargo test` (263 passed, 0 failed; 12 PostgreSQL and 5 external-provider tests ignored by environment gates).

## FRONTEND-REDESIGN-006: devices, Yandex Home, and account screens in the cabinet style (2026-10-02)

Stage 6 of `docs/frontend-redesign-plan.md` is implemented locally (not deployed):
- `web/src/components/AccountCentre.tsx`: the devices tab opens with a proper cabinet section header («Аккаунт и подключения» → «Устройства» → «RockCast, RockMobile и Яндекс Дом»); the four account gate screens (loading, anonymous, expired, unavailable) moved into a centered `deck-panel` gate without changing any auth rules, texts, or confirmations; new `initialTab` prop.
- `web/src/app.tsx`: a cabinet opened from a successful QR pairing now starts directly on the devices tab (`initialTab={justConnected ? "devices" : "stations"}`), and the account reload that already runs on the handoff refreshes the device list.
- `web/src/components/HardwareHud.tsx`: device cards show the product tag (RockCast/RockMobile from `device_type`), a status strictly derived from `session_status` («В сети»/«Офлайн»), connection date, and activity — «нет данных» when `last_seen_at` is absent instead of a fabricated date; rename/revoke keep per-device busy states; the empty list explains the QR path (start in the app → scan the QR → confirm in the browser); the pairing guide became numbered QR steps; security copy unchanged.
- `web/src/components/YandexHomeCard.tsx`: one card per state — «Не подключён», «Загрузка» («Обновляем показания…»), connected with sensors, «Нет датчиков», «Ошибка данных» with «Повторить», «Доступ истёк» with «Подключить снова» (`yandex_home_reconnect_required`); sensors show name, room, per-property value with a unit appended only when the formatted value doesn't already contain it, and the update time of each property («Доступных показаний нет» for devices without properties, no zero placeholders); the header carries a state badge and the body is `aria-live`. The OAuth redirect, return message (`?yandex_home=connected|failed` — now kept visible after the automatic sensor load instead of being wiped), manual refresh, and confirmed disconnect are preserved.
- `web/src/style.css`: section banner, device card details, QR empty state, guide steps, Yandex state badges, sensor grid (`auto-fit` so few cards fill the row), account gate, and mobile single-column/touch-target rules.
- `web/tests/browser-harness.mjs`: `--stage6` fixture family (empty devices, Yandex off/empty/error/expired/slow, device-mutation and disconnect failures, CSRF-checked PATCH/DELETE with call counting); a successful `--stage5` approve now adds the paired device to the stage-6 account so the QR handoff is observable end-to-end.
- `web/tests/ux-regression.mjs`: stage-6 suite (19/19 total) covering honest device fields, the QR empty state, every Yandex state text/action, unit/time handling, the devices-tab handoff, and the fixture matrix.
- Verification: local harness browser pass at 390/800/1440 px — filled and empty device lists, rename (busy + success), revoke cancel/confirm (busy + removal + message), both operation failures, QR approve → cabinet opens on «Устройства» with «✓ Только что подключено» and a refreshed list, all six Yandex states, OAuth round trip with the kept result message, disconnect cancel/confirm/failure; playback continued across every section switch (audio time advanced, single audio node); no horizontal scroll and no player overlap at any width. `pnpm typecheck`, 19/19 web tests, `pnpm build`, `cargo fmt --check`, strict Clippy, and `cargo test` (195 lib + suites; environment-gated suites stayed ignored) passed sequentially.
- Limitations: harness fixtures are synthetic and are not a substitute for real Yandex OAuth or live sensors; no rename/revoke/disconnect was performed against real connected devices; not deployed to the public site.
- Next step: stage 7 (full pass + release) of the redesign plan.

## FRONTEND-REDESIGN-005: QR device-link screen with explicit pairing states (2026-10-02)

Rebuilt the post-QR pairing screen per the mobile mockup as stage 5 of `docs/frontend-redesign-plan.md`:
- `web/src/components/PairingView.tsx`: dedicated narrow pairing column; device facts card (name with product type, amber verification phrase, monospace short code, expiry) above a stage card that renders explicit states — data loading ("Загружаем данные подключения…", link never called invalid while loading), session restore ("Проверяем вашу сессию…", no login form during restore), connect offer for a live browser session without a second passkey, in-flight confirmation ("Подключаем…", button disabled), success with «Вернуться в RockMobile»/«Открыть аккаунт и устройства», local cancellation, terminal invalid/expired/used link, and server-unavailable with «Повторить попытку».
- `web/src/app.tsx`: `approveBusy` ref guard makes double confirmation impossible while a request is in flight (harness counted exactly one approve POST after repeated clicks); `cancelPairing` and `retryPairing` handlers; approve failure now keeps the request approvable on `server_unavailable`/`auth_unavailable` and only marks dead links terminal. The approval secret stays only in the in-memory handoff ref — never rendered, logged, or placed in a URL — and survives re-renders and the registration round trip (`/register?code=…` keeps the code, drops the secret).
- `web/src/style.css`: pairing fact dividers, amber phrase, monospace code, loading spinner, success accent.
- `web/tests/browser-harness.mjs`: `--stage5`, `--stage5-expired`, `--stage5-down`, `--stage5-approve-fail` fixtures slow lookup/session/approve calls and count approve hits; `web/tests/ux-regression.mjs` gained a stage-5 suite (now 18/18).
- Verification: browser run against the local harness at 390, 800, and 1440 px covered every listed state in both session modes, the registration round trip back to the same request, and the no-second-passkey rule; `pnpm typecheck`, `pnpm test`, `pnpm build`, `cargo fmt --check`, strict Clippy, and `cargo test` all passed.
- Limitations: end-to-end QR scanning with a real phone/test device was not performed — fixture checks are not a substitute; the change is not deployed to the public site. Server pairing logic (secret/phrase/expiry/CSRF checks) is unchanged.
- Next step: stage 6 (devices, Yandex Home, account cards) of the redesign plan; a dedicated safe phone pass for the QR flow.

## DEPLOY: Live track metadata synchronization in active station card deployed to staging (2026-10-02)

Release commit `84a4854` was successfully built and deployed to the staging VPS via `deploy/ops-001-d.ps1`:
- Images built:
  - `rockserver:sha-84a485455cdaed14fcb47f273c29df63ff3897dd` (`sha256:412106ec45fa8d3befa150e40eb08f0d86f9a4acea7ce00fbfec082f62fc9adf`)
  - `rockserver-caddy:sha-84a485455cdaed14fcb47f273c29df63ff3897dd`
- Remote deploy status: `status=succeeded` (`log=/home/rockserver/logs/deploy-84a485455cdaed14fcb47f273c29df63ff3897dd.log`).
- Remote readiness probe verified: `readiness=passed`.
- Current working state: live song metadata is perfectly synchronized between the bottom player deck and active station card in both grid and table views; paused state displays `⏸` and preserves song metadata instead of disappearing.
- Next step: monitor user feedback and telemetry in staging.

## WEB-UI-008: Live track metadata synchronization in active station card (2026-10-02)

Resolved active station card showing genre tags instead of song metadata and disappearing on pause:
- Track title synchronization: removed fallback that set `trackTitle` to station genre tags (`station.tags.slice(0, 2).join(" · ")`) on playback start in `AccountCentre.tsx`; set clean loading indicator `Подключение к эфиру…` until live ICY metadata is received.
- Persistent active card display: updated `.live-track-preview` in `StationsView.tsx` (grid and table views) to stay rendered whenever a station is active (`isCurrent`), showing animated VU equalizer when playing and a paused indicator (`⏸`) when playback is stopped.
- Ellipsis and styling: styled `.live-track-preview.paused` and ensured text overflow ellipsis with tooltip `title` so long song titles do not wrap or deform card layouts.
- Verification: `pnpm test` (all 15/15 tests passing), `pnpm run build` clean, `cargo fmt --check`, strict Clippy, and `cargo test` all green.
- Next step: deploy release commit to staging and verify live endpoint.

## DEPLOY: Server-side account sync for favorites and playback history deployed to staging (2026-10-02)

Release commit `b3c0d1b` was successfully built and deployed to the staging VPS via `deploy/ops-001-d.ps1`:
- Images built:
  - `rockserver:sha-b3c0d1be3ab48c27f09356a797b7c261e28c2781` (`sha256:357c45467d371a85cd1c90873bf80e3e854a1e1ec72b3f662f4d49524369f735`)
  - `rockserver-caddy:sha-b3c0d1be3ab48c27f09356a797b7c261e28c2781`
- Remote deploy status: `status=succeeded` (`log=/home/rockserver/logs/deploy-b3c0d1be3ab48c27f09356a797b7c261e28c2781.log`).
- Remote readiness probe verified: `readiness=passed`.
- Current working state: favorites and playback history synchronize seamlessly between browser sessions and native Windows RockCast clients using account-level PostgreSQL persistence (`favourite_records`, `history_records`); catalog stations are enriched automatically; favorites view decoupled from transient 20-station query limit.
- Next step: monitor user feedback and telemetry in staging.

## PERSONAL-SYNC-WEB-001: Server-side account sync for favorites and playback history across devices (2026-10-02)

Enabled bi-directional server synchronization for favorites and playback history across native devices (RockCast on Windows) and browser sessions:
- Server endpoint: added `POST /api/v1/browser/sync` (`src/http/browser_sync.rs`) authenticated via browser session cookie (`rockserver_browser`) and CSRF header (`X-CSRF-Token`) behind the trusted proxy.
- LWW conflict resolution: writes directly to PostgreSQL `favourite_records` and `history_records` via `personal_store.synchronize(user_id, request)`, sharing the same account user UUID across Windows and browser clients.
- Station metadata enrichment: the server automatically resolves and attaches `PublicStationDto` metadata for all active favorites in the response, eliminating additional round-trips for the client.
- OpenAPI contract: registered `/api/v1/browser/sync` and schemas in `api/openapi.yaml`.
- Web client: created `web/src/usePersonalSync.ts` hook implementing LWW server synchronization, initial migration of legacy local storage favorites, optimistic updates, and background playback history recording.
- Fixed favorites filtering bug: decoupled favorites view from the transient 20-station catalog query window in `AccountCentre.tsx`; favorites and history now display directly from synchronized state, matching the navigation counts.
- Verification: `cargo fmt --check`, strict Clippy, `cargo test` (including openapi_contract, search_api, personal_sync_api), `pnpm test` (15/15), and `pnpm run build` all green.
- Next step: commit changes, deploy to VPS, and verify live.

## DEPLOY: Search and device catalog rate limits increased to production parameters deployed to staging (2026-10-01)

Release commit `9ec1413` was successfully built and deployed to the staging VPS via `deploy/ops-001-d.ps1`:
- Images built:
  - `rockserver:sha-9ec1413be1f159de2274002968e7ef71b4a53f3d` (`sha256:a0ae67a8fcd2dae0a48dae160536294e6f29ffd3d397d03293d25f3fb446e571`)
  - `rockserver-caddy:sha-9ec1413be1f159de2274002968e7ef71b4a53f3d`
- Remote deploy status: `status=succeeded` (`log=/home/rockserver/logs/deploy-9ec1413be1f159de2274002968e7ef71b4a53f3d.log`).
- Remote readiness probe verified: `readiness=passed`.
- Current working state: search burst capacity increased from 10 to 60 requests (120/min) on both public search and device catalog search; in-memory preset cache handles instant filter navigation; rate-limited error message cleaned up; live endpoint verified.
- Next step: monitor staging telemetry and user feedback.

## SEARCH-RATE-LIMIT-001: Search and device catalog rate limits increased to production parameters (2026-10-01)

Increased rate limits for search and device catalog routes to production-grade thresholds:
- Public search quota (`SEARCH_LIMIT`): increased burst capacity from 10 to 60 requests and baseline rate from 30 to 120 requests/minute.
- Device catalog search quota (`DEVICE_CATALOG_SEARCH_LIMIT`): increased burst capacity from 10 to 60 requests and baseline rate from 30 to 120 requests/minute.
- Test suites: updated burst rejection tests in `tests/search_api.rs` and `tests/device_catalog_api.rs` to assert the 60-request burst ceiling.
- Web UI: updated rate limit error notice in `AccountCentre.tsx` to remove hardcoded `(лимит 10 в минуту)`.
- Verification: `cargo fmt --check`, strict Clippy, `cargo test`, `pnpm test` (15/15), and `pnpm build` all green.
- Next step: deploy release commit to staging and verify live endpoint.

## DEPLOY: Station preset cache, error preservation, and right column overflow fix deployed to staging (2026-10-01)

Release commit `cc011cb` was successfully built and deployed to the staging VPS via `deploy/ops-001-d.ps1`:
- Images built:
  - `rockserver:sha-cc011cb8e13a6c4c36f2e211ab9ac722d1b5e2cb` (`sha256:4d8341743623308d9d20788722f79c310052a53eb466b30d4eccac19cd865730`)
  - `rockserver-caddy:sha-cc011cb8e13a6c4c36f2e211ab9ac722d1b5e2cb`
- Remote deploy status: `status=succeeded` (`log=/home/rockserver/logs/deploy-cc011cb8e13a6c4c36f2e211ab9ac722d1b5e2cb.log`).
- Remote readiness probe verified: `readiness=passed`.
- Current working state: preset filter tags (`#rock`, `#classical`, `#jazz`, `#ambient`, etc.) load instantly from memory without rate limits or disappearing cards; right column hardware cards and limit pills fit cleanly within viewport borders without horizontal overflow.
- Next step: monitor staging telemetry and await user feedback.

## WEB-UI-007: station search in-memory cache, preserve stations on error, and right column horizontal overflow fix (2026-10-01)

Resolved station tiles disappearing on filter preset switching, rate limit 429 errors, and right column edge clipping:
- Station search caching: implemented an in-memory session cache (`stationCache`) in `AccountCentre.tsx` for genre presets and query searches. Switching between `#all`, `#rock`, `#classical`, `#jazz`, `#ambient`, etc., now resolves instantly from memory without repeated network round-trips or burst rate limit exhaustion.
- Non-destructive error handling: stopped clearing stations on search errors (`setStations([])` removed from catch blocks). When a network glitch or rate limit occurs, existing stations stay rendered on screen while a friendly alert banner informs the user.
- Compact date formatting: updated `formatDate` in `HardwareHud.tsx` to `day: "numeric", month: "short", hour: "2-digit", minute: "2-digit"` (e.g., "24 сент., 15:20"), removing ~60px of unnecessary characters.
- Right column & viewport overflow: added `box-sizing: border-box` and `overflow-x: hidden`, adjusted grid columns to `220px minmax(0, 1fr) 310px` with `gap: 1.25rem; padding: 1.25rem;`, and added `min-width: 0;` on `.cabinet-right-col` so cards and limit pills never push past the browser window.
- Verification: `pnpm test` (15/15 passing), `pnpm build` clean, `cargo fmt --check`, strict Clippy, and `cargo test` all green.
- Next step: monitor user interaction and telemetry in staging.

## DEPLOY: Device card formatting, official logo, search debounce/rate-limit fix, and station icons deployed to staging (2026-10-01)

Release commit `ce32f9d` was successfully built and deployed to the staging VPS via `deploy/ops-001-d.ps1`:
- Images built:
  - `rockserver:sha-ce32f9df6b8d43a4e2192a878e8965b68e6add66` (`sha256:c853c0a1b98019530c7270a8a2950debd2fb8a6206b219707ccf3fa0da4a4207`)
  - `rockserver-caddy:sha-ce32f9df6b8d43a4e2192a878e8965b68e6add66`
- Remote deploy status: `status=succeeded` (`log=/home/rockserver/logs/deploy-ce32f9df6b8d43a4e2192a878e8965b68e6add66.log`).
- Remote readiness probe verified: `readiness=passed`.
- Current working state: official RockCast logo renders in header and favicon, search input is debounced and supports explicit submit via «Найти» / Enter, station card icons render in both grid and table views, and connected hardware cards are neatly formatted vertically.
- Next step: monitor staging telemetry and await user feedback.

## WEB-UI-006: connected device cards formatting, official logo, search debounce/rate-limit fix, and station icons styling (2026-10-01)

Resolved layout formatting, branding, search rate limits, and station icon styling:
- Connected devices card formatting: restructured each device card in `HardwareHud.tsx` into clean vertical cards with an icon+title+badge header, a recessed tabular key-value metadata plate for connection/activity timestamps, and a balanced 50/50 2-column action button grid. Simplified header limit pill to `{count} / {limit}`.
- Official RockCast logo: replaced the placeholder `RC` letter badge with the official RockCast client icon (`icon_logo.png`, guitar pick with sound waves and play mark) in the header and updated the favicon.
- Search rate-limit (HTTP 429) prevention: decoupled input typing state from search query execution; added a 700ms debounce to prevent firing network requests on every keystroke; provided prominent «Найти» buttons and Enter key submission; added Russian-language error banner with retry button when rate limits occur.
- Station tile icons and card styling: wired favicon fallback to `/api/v1/stations/{id}/icon` in `StationsView.tsx` and `PlayerDeck.tsx`; added proper styling for `.station-icon-wrap` (48x48px rounded container with WebP image and letter fallback), card header, tag pills, play button, and table view thumbnails in `style.css`.
- Verification: `pnpm test` (all 15/15 tests passing), `pnpm build` (`tsc --noEmit` and Vite build clean), `cargo fmt --check`, strict Clippy, and `cargo test` all green.
- Next step: monitor user interaction and telemetry in staging.

## DEPLOY: Cyber-Tuner navigation, search deck, and limit 422 fix deployed to staging (2026-10-01)

Release commit `bf11261` (search limit 422 fix, tuner search deck, cabinet navigation wiring, and history tracking) was successfully built and deployed to the staging VPS via `deploy/ops-001-d.ps1`:
- Images built:
  - `rockserver:sha-bf112619acdefa3049f51b789b84ed50e743b3bd` (`sha256:97713455517882ea308d0635493125b7dc7b57719f3121fbac1dbffd5b9b001c`)
  - `rockserver-caddy:sha-bf112619acdefa3049f51b789b84ed50e743b3bd`
- Remote deploy status: `status=succeeded` (`log=/home/rockserver/logs/deploy-bf112619acdefa3049f51b789b84ed50e743b3bd.log`).
- Remote readiness probe verified: `readiness=passed`.
- Current working state: stations render immediately upon load, genre frequency presets `#rock`, `#jazz`, `#synthwave`, etc. update the grid, direct in-tuner search queries the catalog, and the left console navigation tabs switch views properly.

## WEB-UI-005: search limit 422 fix, tuner search deck, and cabinet navigation wiring (2026-10-01)

Resolved catalog loading failures, added in-deck tuner search input, and wired left console tab navigation:
- Search limit fix: `POST /api/v1/search` strictly enforces `limit <= 20`. `AccountCentre.tsx` was requesting `limit: 24`, which was rejected with HTTP 422 Unprocessable Entity and caught silently, resulting in an empty station list on initial load and preset clicks. Fixed to `limit: 20`.
- Tuner search deck: added a prominent search bar directly inside `StationsView.tsx` with a clear button (✕) and responsive styling, giving users an immediate, intuitive place to search right above the stations grid.
- Left console tab switching: wired `activeTab` to switch center stage in `AccountCentre.tsx` between the tuner catalog (`stations`), hardware device management and Yandex Smart Home (`devices`), and playback history (`history`).
- Local playback history: recorded played stations into `localStorage` (`rockserver_player_history`, up to 30 items) and rendered under the "История" tab.
- Preset tag switching: clicking `#rock`, `#jazz`, `#electronic`, etc., clears any active search query and automatically resets the active tab to `stations`.
- Verification: verified through Playwright headless browser against the staging API (initial 20 stations loaded, `#jazz` loaded 20 stations, search query returned 20 stations, devices tab displayed hardware cards). All 15/15 `pnpm test` UX regression tests passed, Vite build clean, `cargo fmt --check`, strict Clippy, and `cargo test` all green.
- Next step: commit, push, and deploy to staging.

## DEPLOY: Cyber-Tuner web cabinet and radio player deployed to staging (2026-10-01)

Release commit `2624b6b` (modernized Cyber-Tuner / Studio Deck web cabinet, in-browser radio stream playback, real-time SSE ICY metadata synchronization, and modular architectural decomposition) was successfully built and deployed to the staging VPS via `deploy/ops-001-d.ps1`:
- Images built:
  - `rockserver:sha-2624b6b963e81a9e80d5097f0adef0ce288f3bc8` (`sha256:685c0d6d5e49780be4eb881802d287fa92d9847cf7cd5fd6a0f429f7a8bad5fc`)
  - `rockserver-caddy:sha-2624b6b963e81a9e80d5097f0adef0ce288f3bc8`
- Remote deploy status: `status=succeeded` (`log=/home/rockserver/logs/deploy-2624b6b963e81a9e80d5097f0adef0ce288f3bc8.log`).
- Remote readiness probe verified: `readiness=passed`.
- Next step: verify live playback and ICY title updates through web browsers on staging.

## WEB-UI-004: Frontend test expansion and full-stack verification (Stage 4) (2026-10-01)

Expanded the automated UX and security test suite and verified the complete Cyber-Tuner / Studio Deck cabinet and web player:
- Test suite expansion: updated `web/tests/ux-regression.mjs` from 11 to 15 tests, adding automated assertions covering:
  - HTML5 audio streaming element with dynamic source `/api/v1/stations/{id}/stream`.
  - Real-time SSE ICY metadata listener `/api/v1/stations/{id}/events` and initial fetch fallback.
  - Player controls: master play/pause, volume slider attenuation, and volume state persistence in `localStorage`.
  - Stations view: tuner selector, WebP station icons, bitrate/codec badges, and 4-bar animated VU-meter equalizers.
  - Sidebar navigation: station search filter, `#genre` presets, and Cloud Sync LWW telemetry indicator.
  - Responsive CSS system: `@keyframes vuBounce`, fixed `.player-deck-bar`, glassmorphic backdrop-blur, tablet (`max-width: 1200px`) and mobile (`max-width: 768px`) breakpoints.
  - Architecture modularity: decomposed `AccountCentre.tsx` and `PairingView.tsx` from `app.tsx`, bringing every frontend source file comfortably under the strict 400-500 line budget.
  - Strict security invariants: zero leakage of `access_token`, `refresh_token`, `desktop_token`, `approval_secret`, or raw request IDs into DOM attributes or client logs.
- Verification results:
  - `pnpm test`: all 15/15 regression tests passed.
  - `pnpm build`: `tsc --noEmit` clean, Vite production bundle generated without errors.
  - `cargo fmt --check`: passed.
  - `cargo clippy --all-targets --all-features -- -D warnings`: 0 warnings.
  - `cargo test`: all library, OpenAPI, and unit test suites passed.
- Current working state: the web cabinet is fully decomposed into modular components, supports authenticated live stream playback, syncs live ICY track titles via SSE, presents a cyber-tuner / studio deck aesthetic across desktop/tablet/mobile, and passes all security and regression tests.
- Next step: deploy and verify on staging or await user feedback on live stream experience.

## WEB-UI-003: Cyber-Tuner / Studio Deck responsive CSS design system (Stage 3) (2026-10-01)

Deployed the modern responsive Cyber-Tuner and Studio Deck CSS styling system across the modular web application:
- Aesthetic foundation: deep space graphite surfaces (`#080b0f`, `#0f141d`), hairline borders, warm glowing amber accents (`#f59e0b`), cyber-cyan and emerald indicators, 4-bar animated VU equalizers, and pulsating live signal beacons.
- Multi-tier responsive grid: 3-column workstation layout on wide monitors (navigation dock, central tuner station cards, hardware and Yandex Smart Home telemetry HUD), adaptive 2-column tablet layout, and touch-optimized mobile column stack.
- Persistent bottom audio player deck: backdrop-blur glass styling (`backdrop-filter: blur(16px)`), master transport controls, volume attenuation slider, and station artwork preview with fallback markers.
- Backward compatibility: preserved 100% of existing pairing/registration forms, access controls, accessible status landmarks, mobile button sizing, and scoped desktop-first administrator console (`.admin-app`).
- Verification: `pnpm test` (all 11/11 UX regression tests passed), `pnpm build` (`tsc --noEmit` and Vite bundling passed), `cargo fmt --check`, strict all-targets/all-features Clippy, and `cargo test` all green.
- Next step: review user feedback on live stream playback in staging / browser.

## WEB-UI-002: online radio stream player and real-time SSE title synchronization (Stage 2) (2026-10-01)

Integrated in-browser radio stream playback and real-time live ICY metadata updates into the modular cabinet:
- `web/src/components/PlayerDeck.tsx`: added an underlying HTML5 streaming node connected to `GET /api/v1/stations/{id}/stream` (authorized via same-origin browser session cookie from RR-001). Implemented transport state tracking (buffering, error, playing, paused), volume attenuation, master transport controls, initial metadata retrieval via `api.stationNowPlaying`, and live title synchronization over SSE `GET /api/v1/stations/{id}/events` (from RR-002).
- `web/src/api.ts`: updated `StationNowPlaying` to support both camelCase and snake_case properties (`stationId`/`station_id`, `rawTitle`/`raw_title`, `updatedAt`/`updated_at`).
- `web/src/app.tsx`: added cycling through next/previous stations in the active view, persisted volume and favorites in `localStorage`, and bound playback events and observed track titles across the tuner grid and deck player.
- Verification: `pnpm test` (all 11/11 UX regression tests passed), `pnpm build` (`tsc --noEmit` and Vite bundling passed), `cargo fmt --check`, strict all-targets/all-features Clippy, and `cargo test` all green.
- Next step: Stage 3 (studio deck / cyber-tuner responsive CSS styling in `web/src/style.css`).

## WEB-UI-001: modular frontend component decomposition for user cabinet and web player (Stage 1) (2026-10-01)

Decomposed the monolithic browser cabinet (`web/src/app.tsx`) into dedicated modular components under `web/src/components/` to prepare the foundation for the cyber-tuner / studio deck responsive UI and persistent web radio player:
- `web/src/components/Header.tsx`: tuner search bar, system status indicator, passkey account pill, and logout controls.
- `web/src/components/SidebarNav.tsx`: navigation deck tabs (stations, favorites, history, devices), genre frequency presets (`#all`, `#rock`, `#electronic`, `#synthwave`, `#jazz`, `#classical`, `#ambient`), and cloud sync (LWW) status badge.
- `web/src/components/StationsView.tsx`: responsive tuner grid and table views with station WebP icon previews, codec/bitrate badges, favorite toggles, and animated VU-meter equalizers for active streams.
- `web/src/components/HardwareHud.tsx`: connected devices list (RockCast and RockMobile), session status indicators, rename/revoke operations, pairing guides, and passkey security details.
- `web/src/components/YandexHomeCard.tsx`: Yandex Alice Smart Home OAuth integration, telemetry polling, and multi-metric sensor cards (temperature, humidity, CO2, voltage, battery).
- `web/src/components/PlayerDeck.tsx`: persistent bottom studio deck player with station details, live track title display, master playback controls, and volume slider.
- `web/src/api.ts`: extended with typed station models (`StationItem`, `SearchResponse`, `StationNowPlaying`) and client helpers (`searchStations`, `stationNowPlaying`).
- `web/src/app.tsx`: streamlined to assemble the modular components while preserving all security, passkey pairing, and cabinet state boundaries.
- `web/tests/ux-regression.mjs`: updated test loader to test the unified component suite; all 11/11 UX and security regression tests pass cleanly.

Verification: `pnpm test` (11/11 passed), `pnpm build` (`tsc --noEmit` and Vite bundling passed), `cargo fmt --check`, strict all-targets/all-features Clippy, and `cargo test` all green.
Next step: Stage 2 (live audio stream playback through `/api/v1/stations/{id}/stream` and real-time SSE track updates via `/api/v1/stations/{id}/events`).

## RR-002: station now-playing API and SSE (2026-10-01)

Implemented authenticated `GET /api/v1/stations/{station_id}/now-playing` and `/events` from the RR-001 process-local ICY `rawTitle` snapshot. Both reuse relay session and catalog checks and never open an upstream. JSON and SSE snapshots expose `stationId`, nullable `rawTitle`/`updatedAt`, and `missing`/`fresh`/`stale` state (stale after 120 seconds); SSE sends the current snapshot first, title observations and stale transition afterward. Event connections reauthorize on reconnect, close after one hour, and use 64 global subscriber slots, a 64-event broadcast ring, and a two-event subscriber queue; slow subscribers disconnect and reconnect for the latest snapshot. Audio and in-stream ICY behavior are unchanged. Local fake-upstream tests cover metadata reads without upstream, auth/query denial, title changes during one audio response, reconnect, stale/missing state, disconnect, slow subscriber, and capacity. Verification: `cargo fmt --check`, strict all-target/all-feature Clippy, and `cargo test` passed; disposable-PostgreSQL and live-provider tests remain ignored without their configured environments. Limitations: each audio listener still has an independent upstream, so station metadata is best effort until RR-006; RR-003 client migration remains next.

## RR-001: authenticated radio relay (2026-10-01)

Implemented `GET /api/v1/stations/{station_id}/stream` for current browser-cookie or native-device sessions. The relay selects the active primary catalog stream, validates and pins each upstream/redirect destination, forwards bounded audio with optional ICY blocks, and keeps a bounded in-process `rawTitle` snapshot. Each listener has its own upstream. Open streams end after one hour or on upstream failure/disconnect; clients reconnect with backoff and reauthenticate. Metadata API/SSE and shared upstream remain RR-002/RR-006. Verification: `cargo fmt --check`, strict all-target/all-feature Clippy, and `cargo test` passed. Disposable-PostgreSQL and live-provider tests remain ignored without their configured environments. Next step: RR-002 metadata API/events.

## PLAN: authenticated radio stream relay (2026-10-01)

`docs/authenticated-radio-stream-relay-plan.md` records the planned RR-001—RR-006 server and client stages, preserving in-stream ICY for native clients and using snapshot/SSE for Web UI. No relay endpoint or now-playing API was implemented by this documentation task. Verification: cargo fmt --check, strict all-target/all-feature Clippy, cargo test, and git diff --check passed. Next step: RR-001 authenticated relay with ICY metadata and baseline outbound safety.

## DEPLOY: modular refactoring and agent guidelines deployed to staging (2026-09-29)

Release commit `137475f` (modular architectural decomposition across all domain, HTTP, search, and integration test suites, alongside updated agent instruction guidelines) successfully built and deployed to staging via `deploy/ops-001-d.ps1`:
- Image built: `rockserver:sha-137475fb4fd8dfefcd59165614639d2e7145c351` (`sha256:0ecefe82f7eede4161e9bb3ad36b1dfdf27676ce85a6181df6757d6a6ed3410c`).
- Caddy web image built: `rockserver-caddy:sha-137475fb4fd8dfefcd59165614639d2e7145c351`.
- Remote deploy finished with `status=succeeded` (`log=/home/rockserver/logs/deploy-137475fb4fd8dfefcd59165614639d2e7145c351.log`).
- Remote health gate verified: `readiness=passed` (`GET /health/ready` returned 200).

Next step: Follow the new modularity rules for all upcoming features and fixes.

## DOCS: agent instruction guidelines for modularity, file size limits, and test decomposition (implemented locally, 2026-09-29)

Formalized architectural and test organization guidelines across agent guidance files (`AGENTS.md`, `docs/codex-project-context.md`, `src/ARCHITECTURE.md`) to prevent monolithic files and ensure clean separation of concerns upfront:
- Mandated modularity and bounded file sizes: target under 400 lines (hard ceiling ~500 lines); prohibited accumulating domain, storage, transport, and tests in single files.
- Codified immediate layer separation: pure domain models (`domain.rs`), traits, stateful orchestration (`service.rs`/`router.rs`), transport protocols/DTOs (`protocol.rs`/`routes.rs`/`builder.rs`), persistence/fakes (`in_memory.rs`/`fake.rs`/`persistence/`), and thin re-export facades (`mod.rs` or `<name>.rs`).
- Codified test suite organization: unit tests isolated in sibling `tests.rs` submodules; integration tests decomposed thematically under `tests/<suite>/` with shared helpers in `common.rs` and single test binary targets when serialization is required.

Verification: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test` all green.
Next step: Follow the new modularity rules for all upcoming features and fixes.

## ARCH: thematic modular decomposition of integration test suites (tests/openapi_contract and tests/postgres_integration) (implemented locally, 2026-09-29)

The two large integration test monoliths, `tests/openapi_contract.rs` (1783 lines) and `tests/postgres_integration.rs` (2412 lines), were cleanly decomposed into thematic submodules under `tests/openapi_contract/` and `tests/postgres_integration/`, reducing the top-level test files to concise facades and improving navigation and compilation:
- `tests/openapi_contract/`:
  - `common.rs` (325 lines): fixture specifications, schema validation helpers, golden JSON loaders, and OpenAPI document constants.
  - `surface.rs` (302 lines): public surface validation and search endpoint registration tests.
  - `device_control.rs` (466 lines): device control v1 specification bounds, schema linking, and golden fixture validation.
  - `device_catalog.rs` (425 lines): stream-free catalog bounds, play stream constraints, and native session gating.
  - `voice_stream.rs` (143 lines): voice stream specification alignment with runtime and device flows.
  - `personal_sync.rs` (158 lines): personal data sync specification constraints and session checks.
  - `tests/openapi_contract.rs` (14 lines): minimal facade declaring thematic submodules.
- `tests/postgres_integration/`:
  - `common.rs` (98 lines): shared test database inspection pools (`repository_pool`), import mock providers (`OnePageProvider`, `imported_station`), run assertions (`assert_run`), and result helpers (`station_ids`).
  - `device_control.rs` (310 lines): device control state persistence and ownership isolation.
  - `admin.rs` (323 lines): administrator identity, Argon2id credentials, atomic bootstrap, and durable session revocation.
  - `account.rs` (477 lines): passkey registration, WebAuthn challenge handling, desktop pairing, and session rotation.
  - `account_cleanup.rs` (210 lines): preview inspection, operator cascade deletion, and audit logging.
  - `yandex_home.rs` (72 lines): OAuth state lifecycle and encrypted token persistence.
  - `migrations.rs` (416 lines): database migrations, pgvector extension verification, semantic search, and live readiness probes.
  - `shared_catalog.rs` (160 lines): transactional release activation, tombstones, and rollback safety.
  - `personal_data.rs` (267 lines): last-writer-wins synchronization, cursor delta scoping, retention sweeps, and account purge.
  - `tests/postgres_integration.rs` (31 lines): minimal facade maintaining a single test target with serial execution guarantees (`--test-threads=1`).

Verification: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` all green (all 9 OpenAPI contract tests pass; all 12 PostgreSQL integration tests discovered and compiled cleanly; 184 library tests pass).
Next step: Review remaining large modules or test files.

## ARCH: domain models, repository implementations, and search service decomposition for search (implemented locally, 2026-09-29)

The monolithic root file `src/search/mod.rs` (849 lines) was decomposed into focused architectural submodules under `src/search/`, reducing the root to a clean 37-line facade:
- `src/search/domain.rs` (211 lines): defines domain models (`SearchQuery`, `SearchConstraints`, `Station`, `StationHealth`, `RankedStation`, `SearchOutcome`), relevance thresholds (`MIN_RELEVANCE_SCORE`), the `StationRepository` abstraction trait, and `RepositoryError`.
- `src/search/in_memory.rs` (298 lines): implements in-memory catalog storage (`InMemoryStationRepository`), release preflight integration (`from_pinned_catalog`), pagination/filtering, `UnavailableStationRepository`, and deterministic test fixture constructors.
- `src/search/service.rs` (343 lines): orchestrates the multi-stage search pipeline (`SearchService`), concurrent parsing and local embedding generation, fallback intent preservation, confidence-gated language filtering, progressive genre hierarchy broadening (`broaden_tags`), and catalog readiness checks.
- `src/search/mod.rs` (37 lines): clean facade re-exporting domain types, in-memory repositories, and search orchestration with zero breaking changes for internal or external callers.

Verification: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` all green (all 49 search unit tests and 184 library tests pass).
Next step: Review remaining large modules (e.g. `src/search/query.rs` or `src/http/auth.rs`).

## ARCH: catalog resolution, target validation, and command router decomposition for device_control_command (implemented locally, 2026-09-29)

The monolithic `src/device_control_command.rs` (817 lines) was decomposed into focused architectural submodules under `src/device_control_command/`, leaving a 13-line facade:
- `src/device_control_command/catalog.rs` (91 lines): defines `StationCatalog`, `ResolvedStation`, `ResolutionFailure`, `resolve_station`, and the default catalog integration for `crate::search::SearchService`.
- `src/device_control_command/target_validation.rs` (136 lines): defines target manifest, capability, and role preconditions (`validate_target`, `require_role_capability`, `display_supported`).
- `src/device_control_command/router.rs` (592 lines): stateful in-flight command router (`CommandRouter`), command admission, reservation, duplicate/stale detection, timeout expiry, delivery over connection registry, and terminal result recording.
- `src/device_control_command/tests.rs` (933 lines): focused regression and lifecycle unit tests covering target capabilities, catalog resolution, error codes, and idempotent delivery.
- `src/device_control_command.rs` (13 lines): clean, minimal facade re-exporting all catalog, validation, and router types without breaking changes for external callers.

Verification: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` all green (all 6 device_control_command unit tests and 184 library tests pass).
Next step: Address remaining modules from the codebase refactoring plan (e.g., `src/search/mod.rs` or `src/http/handlers.rs`).

## ARCH: transport and test isolation for http/control (implemented locally, 2026-09-29)

The monolithic `src/http/control.rs` (1088 lines) was reduced to 442 lines by isolating unit/transport tests, wire error framing, and state admission decisions:
- `src/http/control/tests.rs` (601 lines): extracted isolated unit and transport tests covering controller-only snapshot exemptions, stale reconnect handshakes, fake resolver lookup, heartbeat and TTL disconnect lifecycle, forward revision overwrite, malformed binary/oversized frames, and graceful server shutdown.
- `src/http/control/protocol.rs` (355 lines): added wire scope naming (`scope_name`) and command rejection envelope formatting (`send_command_error`).
- `src/http/control/state.rs` (148 lines): added controller role observation checks (`requires_full_state`) and full snapshot persistence outcome acceptance (`accepted_full_snapshot`).
- `src/http/control.rs` (442 lines): focused WebSocket upgrade ingress (`connect`) and main message loop (`run`).

Verification: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` all green (14/14 control unit tests and all integration suites pass).
Next step: Review remaining candidates from roadmap.

## ARCH: domain store and test isolation for personal_data and admin (implemented locally, 2026-09-29)

The monolithic domain modules `src/personal_data.rs` (1281 lines) and `src/admin.rs` (885 lines) were refactored by isolating domain models, persistence traits, in-memory/fake store implementations, and unit test suites:
- `src/personal_data/domain.rs` (414 lines): defines pure sync records (`PersonalSyncBatch`, `FavouriteRecord`, `HistoryRecord`, `TombstoneRecord`), validation limits (`CollectionLimits`), timestamp handling, error types (`PersonalDataError`), and the storage trait (`PersonalDataStore`).
- `src/personal_data/in_memory.rs` (352 lines): deterministic in-memory store (`InMemoryPersonalDataStore`), revision allocation, last-writer-wins resolution (`delta_and_echo`), and retention window rules.
- `src/personal_data/tests.rs` (535 lines): isolated unit tests covering validation, account isolation, delta cursor advancement, loser echoes, retention expiry, and resurrection semantics.
- `src/personal_data.rs` (26 lines): clean facade re-exporting domain and in-memory types with zero breaking changes for callers.
- `src/admin/domain.rs` (394 lines): administrator lifecycle status (`AdminPrincipalStatus`), principal (`AdminPrincipal`), Argon2id password hash (`AdminPasswordHash`), session models (`AdminSession`), login/audit records, and persistence contract (`AdminStore`).
- `src/admin/fake.rs` (273 lines): deterministic in-memory test store (`FakeAdminStore`), security event and login attempt logs, and session rotation logic.
- `src/admin/tests.rs` (152 lines): isolated unit tests for password hash redaction, Argon2id validation, and fake store session lifecycle.
- `src/admin.rs` (14 lines): clean facade re-exporting domain and fake store contracts.

Verification: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` all green (all personal_data, admin, and admin_bootstrap tests pass cleanly).
Next step: Step 5 of the refactoring roadmap (`src/http/control.rs` WebSocket framing and admission split).

## ARCH: modular layering refactoring for http/endpoints (implemented locally, 2026-09-29)

The monolithic `src/http/endpoints.rs` (1083 lines) was refactored by introducing a fluent `RouterBuilder`, isolating the Axum routing tree, and extracting unit tests:
- `src/http/endpoints/builder.rs` (298 lines): implements fluent `RouterBuilder` providing default offline test fixtures and chainable dependency injectors (`with_repository`, `with_search_service`, `with_speech_recognizer`, `with_speech_recognizers`, `with_voice_command_interpreter`, `with_voice_command_timeout`, `with_api_bearer_token`, `with_postgres_account_stores`, `with_admin_store`, `with_postgres_admin_store`, `with_trusted_proxy_token`, `with_local_admin_origin`, `with_control_registry`, `with_control_commands`, `with_control_state_hub`, `with_control_store`, `with_control_session_resolver`, `with_personal_store`, `with_icon_import`, `with_yandex_home`).
- `src/http/endpoints/routes.rs` (189 lines): declarative Axum route assembly (`build_router`) mapping public and administrative route handlers and attaching tracing layers.
- `src/http/endpoints/tests.rs` (374 lines): isolated unit tests covering health endpoints, route security headers, admin session authorization, login, refresh, pairing fail-closed behavior, and proxy verification.
- `src/http/endpoints.rs` (358 lines): clean facade orchestrating module declarations and convenience constructors (`router()`, `router_with_*`), each simplified to a 1–5 line builder chain.
- Re-exported `RouterBuilder` from `rockserver::http` for ergonomic caller configuration, and updated `control.rs` tests to use the builder.

Verification: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` all green (184 unit/doc tests and 9 integration test suites passed).
Next step: Step 4 of the refactoring roadmap (`src/device_control.rs` models and domain decomposition).

## ARCH: modular layering refactoring for http/voice (implemented locally, 2026-09-29)

The monolithic `src/http/voice.rs` (1353 lines) was decomposed into focused transport and device orchestration submodules under `src/http/voice/`:
- `src/http/voice/protocol.rs` (357 lines): wire DTOs (`VoiceStreamStartDto`, `VoiceCommandRequestDto`, etc.), JSON server events (`VoiceStreamServerEvent`), 24 typed error codes (`VoiceStreamErrorCode`), streaming timeouts, rate limits, `VoiceSlot`, and WebSocket frame serialization helpers.
- `src/http/voice/device.rs` (421 lines): device voice capability checks (`validate_device_voice_start`), intent planning via `device_control_intent`, voice-to-device intent translation (`device_user_intent`), command submission via `CommandRouter`, and command lifecycle polling over `control_store`.
- `src/http/voice.rs` (556 lines): focused transport handlers (`voice_stream`, `voice_command`), WebSocket audio ingestion loop (`run_voice_stream`), speech recognizer session lifecycle, and catalog search completion (`finish_stream_search`).

Verification: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` all green (including all `voice_stream_api` and `voice_command_api` tests).
Next step: Step 3 of the refactoring roadmap (`src/http/endpoints.rs` builder pattern and test extraction).

## ARCH: modular layering refactoring for station_icons (implemented locally, 2026-09-29)

The monolithic `src/station_icons.rs` (1310 lines) was refactored into focused, single-responsibility architectural layers under `src/station_icons/`:
- `src/station_icons/domain.rs` (211 lines): domain models (`PreparedIcon`, `ReadyIcon`, `IconJobProgress`), value types (`IconStorageKey`), error types, WebP raster preparation algorithm (`prepare_icon`), and abstract traits (`IconStorage`, `IconSourceFetcher`).
- `src/station_icons/storage.rs` (70 lines): atomic filesystem storage implementation (`FilesystemIconStorage`) using atomic tempfile write-and-rename mechanics.
- `src/station_icons/fetcher.rs` (310 lines): bounded external HTTP icon fetching (`SafeIconFetcher`) with SSRF protection (`validate_public_url`), redirect destination validation, and HTML `<link rel="...icon...">` / `/favicon.ico` discovery.
- `src/station_icons/coordinator.rs` (325 lines): PostgreSQL import job coordination (`IconImportCoordinator`), item plan resolution (`resolve_item_plan`), SQL queries, and manual admin icon override workflows.
- `src/station_icons/tests.rs` (326 lines): isolated unit tests covering filesystem storage, key validation, WebP normalization, HTML favicon candidate discovery, and item planning.
- `src/station_icons.rs` (27 lines): clean root facade preserving 100% backward compatibility for existing callers (`http/endpoints.rs`, `http/state.rs`, `http/station_icons.rs`, `lib.rs`).

Verification: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` all green (15/15 station_icons unit tests passed).
Next step: Step 2 of the refactoring roadmap (cleaning up `src/http/voice.rs` transport and device intent orchestration).

## RM-012-A: server-side personal-data sync (implemented locally, 2026-09-28)

RockServer now stores account-owned favourites and playback history and exposes one
authenticated push+pull round trip, `POST /api/v1/sync` (OpenAPI 0.6.0), behind the native
device-session Bearer. Changes merge last-writer-wins per client `record_id` on `updated_at`
(equal instants keep the stored row); a shared monotonic revision sequence gives each device a
per-account delta cursor, and tombstones carry deletions to devices that were offline when the
deletion happened. `since_revision` 0/absent returns the full account snapshot; responses echo
pushed losers, so a stale push converges instead of looping. Server bounds mirror the RM-007-A
client contract: 500 live favourites, 500 live history entries, 300 batch items per collection,
4 KiB metadata, 256 KiB body budget, 90-day history retention (enforced at push time and by an
hourly per-process fleet sweep), 90-day tombstone GC, and personal-row purge for accounts
deleted more than 30 days ago. Station IDs stay opaque; unresolved references are preserved,
never rejected. Cursors are per device. Known v1 limitations: two devices recording the same
listening session produce two history rows (five-minute coalescing remains a client rule), and
the browser console has no personal-data view.
New code: `src/personal_data.rs` (domain + in-memory store fake), 
`src/persistence/personal_data_postgres.rs` (migration `0025_add_personal_data_sync.sql`),
`src/http/sync.rs`; the native-endpoint auth/throttle helper was extracted into
`src/http/control_auth.rs` and is now shared with the device catalog routes.
Verification: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`,
and `cargo test` all green. The opt-in
`postgres_personal_data_sync_is_last_writer_wins_and_cursor_scoped` test passed against a
disposable PostgreSQL 16 (pgvector) container covering LWW, per-device cursors, tombstone
propagation, push-time and sweep retention, and deleted-account purge. Five other opt-in
PostgreSQL tests (device-control manifest, admin bootstrap/identity, account cleanup, session
rotation) had been failing since before this change on clean `master`; they are repaired in
the follow-up test commit and the full opt-in suite now passes 12/12 when run serially
(`--test-threads=1`, documented in the test file header — the tests share one database and
truncate its admin tables, so parallel runs race by construction).
Deployed as commit `2d8e27f` on 2026-09-28 (the release also carries the integration-test
repair and the Windows tar deploy fix); remote readiness passed, live `GET /health/ready`
returned 200, and `POST /api/v1/sync` answered the contract 401 `authentication_required`
without a credential, confirming the route is served and auth-gated. Migration 0025 applied
at container startup. Next step: client integration in the RockCast and RockMobile repositories
(RM-012-B).

## Opt-in PostgreSQL integration test rot repaired (2026-09-28)

Five opt-in tests had drifted from deliberate production behavior or were never runnable
in isolation; all fixes are test-side, no production code changed:

- Device-control full state snapshots with a forward revision gap now overwrite the
  projection (`Accepted`) instead of answering `Resync` — the integration test still expected
  the pre-RS semantics that the `full_state_outcome` unit test already documents.
- Admin bootstrap relied on a refresh audit record another test happened to leave behind;
  it now records its own request through the store and asserts the audit projection,
  removing the cross-test coupling.
- Admin identity foundation created a principal without truncating first and died on the
  migration-0019 singleton (`admin_principals ((true))`); it now establishes the same clean
  slate as its sibling admin tests.
- Account session rotation asserted the caller's `created_at: "unused"` placeholder came
  back from the store; `create_device` stamps creation server-side, so the test now checks
  the projection fields and that `created_at` is the server-stamped RFC 3339 instant.
- Account cleanup bound `[45; 32]` (an `integer[]`) to a `bytea` column — `[45u8; 32]` — and
  expected deactivation counters to include a device and session the test itself had already
  revoked mid-flight; the counters report rows flipped by the deactivation transaction, and
  the raw state check below still proves the cascade leaves nothing active.

Verification: fresh disposable pgvector container, `cargo test --test postgres_integration --
--ignored --test-threads=1` → 12 passed, 0 failed; the standard offline ritual
(fmt/clippy/test) also green. Parallel execution of this suite remains unsupported by design.

## Device playback track metadata (2026-09-26)

`PlaybackRuntimeState` accepts an optional bounded `track_title` from a player and
preserves it in the owner-scoped directory `runtime_state` projection. The
station ID remains the playback identity; the title is display metadata only.
RockCast publishes its observed stream title when available, and RockMobile
reads the field for its remote player. Verified with `cargo fmt --check`, strict
Clippy and `cargo test` (database and live service integration tests remain
ignored without their external prerequisites). Deployed as commit `a3f2a13` on 2026-09-26; readiness passed. A connected RockMobile switched the running RockCast between two stations and displayed their distinct titles. Spoken microphone input and the full physical control matrix remain unverified after this release.

## RS-ICON-012 follow-up: homepage prefix inspection (deployed 2026-09-25)

Production sampling of the remaining permanent errors showed ~17% were
homepages heavier than the 1 MiB bound whose declared icon links sit in the
document head; the bounded fetch discarded collected bytes on oversize. The
homepage inspection now truncates to the prefix and parses it instead of
failing. The operator also requested a from-scratch import on the new host,
so the station_icons metadata and job items are cleared before the fresh
run, and 3 GiB of swap was added to the memory-tight VPS. Verification:
`cargo fmt --check`, strict Clippy, `cargo test` (227 passed).
## DOCS-002: README and active backlog refresh (2026-09-24)

Updated the repository front page to describe the implemented service, production deployment path, API areas, repository boundaries, and current search limitation. Replaced the original early-stage checklist in TODO.md with the open search P0s, the RockMobile/RockCast playback-state handoff, voice reliability work, and dependent device-control milestones. The backlog distinguishes the implemented Yandex Smart Home sensor cabinet from the planned Home Assistant adapter and records that ESP32 sensor-display acceptance is paused pending hardware.

Verification: cargo fmt --check; cargo clippy --all-targets --all-features -- -D warnings; cargo test; git diff --check. All passed. PostgreSQL, Yandex LLM, SpeechKit, and local-asset/database-gated integration cases remained ignored by their explicit guards.

## SRCH-001: non-blocking ONNX inference and session pool (implemented locally, 2026-09-24)

Made local ONNX Runtime inference non-blocking for the Tokio async runtime and added concurrent multi-session inference support:
1. `src/providers/onnx_e5.rs`: added `session_pool_size` (defaulting to CPU parallelism clamped between 1 and 4, configurable via `ROCKSERVER_ONNX_SESSION_POOL_SIZE`). Implemented `SessionPool` with semaphore backpressure (`tokio::sync::Semaphore`) and an RAII `PooledItem` guard that returns the session to the pool before releasing the semaphore permit (even on error or thread panic).
2. Offloaded CPU-heavy tokenization, tensor construction, `Session::run(...)`, and mean-pooling to `tokio::task::spawn_blocking`, leaving Tokio worker threads completely unblocked for WebSocket audio streaming and HTTP request handling.
3. Hardened inference error handling by mapping task panics and task cancellation to safe `EmbeddingProviderError` summaries without exposing sensitive query text in error logs.
4. Added unit test suite in `src/providers/onnx_e5.rs` covering bounded pool defaults, environment parsing/lookups, config validation, high-concurrency bounded execution, panic recovery/session recycling, input prefixing, and mean pooling L2 normalization. Extended `tests/onnx_e5_live.rs` with concurrent session pool smoke coverage.
Verification passed: `cargo fmt --check`, strict all-targets/all-features Clippy (`cargo clippy --all-targets --all-features -- -D warnings`), `cargo test` (172 tests passed), and `cargo test --all-features` (179 tests passed, 0 failed).

## SEARCH-ROADMAP-001: voice search and vector retrieval roadmap (recorded, 2026-09-24)

Audited search architecture and voice pipeline following the comprehensive technical review from 2026-08-29. Decomposed 14 findings into an actionable multi-phase task matrix for autonomous agents and published [`docs/roadmap/voice-search-improvements.md`](roadmap/voice-search-improvements.md):
1. Phase 1 (P0): Runtime unblocking and ANN retriever correctness (`SRCH-001` non-blocking ONNX inference via `spawn_blocking`/pool, `SRCH-002` HNSW ANN retriever CTE in PostgreSQL, `SRCH-003` prefilter ordering fix, and `SRCH-004` lexical gate for language classifier).
2. Phase 2 (P1): Ranking fusion and intent resilience (`SRCH-005` Reciprocal Rank Fusion (RRF), `SRCH-006` conversational noise query stripping, `SRCH-007` dynamic taxonomy synchronization from DB, and `SRCH-008` LLM circuit breaker / LRU intent cache).
3. Phase 3 (P1, RockCast repository boundary): `RC-VOICE-001` Polyphase/windowed anti-aliasing resampling (48->16 kHz) and client-side VAD.
4. Phase 4 (P2): Operations and evaluation (`SRCH-009` incremental hashed embedding backfill, `SRCH-010` model version migration, `SRCH-011` golden evaluation dataset with Recall@K/MRR, and `SRCH-012` log privacy and telemetry).
Documentation-only planning task; no runtime or schema behavior changed.

## SEARCH-PERF-001: voice search timeout latency optimization (deployed, 2026-09-24)

Resolved voice search timeout failures (504 `search_timeout`) in RockCast and RockMobile:
1. `src/providers/yandex_llm.rs`: switched default LLM model from `"yandexgpt"` to `"yandexgpt-lite"` to reduce generation round-trip latency, set `DEFAULT_TIMEOUT_MS` to 4,500 ms (4.5s), and hardened environment parsing against empty string overrides.
2. `src/search/mod.rs`: parallelized query parsing (`self.query_parser.parse`) and local text embedding (`self.query_embedding`) via `tokio::join!`, completely hiding the ~150ms ONNX embedding computation behind the external network round-trip.
3. `src/persistence/postgres.rs`: marked `candidates` and `scored` CTEs in `SEARCH_SQL` as `MATERIALIZED`, preventing PostgreSQL 17 from re-evaluating correlated subqueries (`regexp_split_to_table`, `similarity()`, FTS matching) across candidate rows during ranking and filtering. Cuts catalog search query time from ~850–1060ms down to ~147ms (~7x speedup).
4. `deploy/compose.yaml`, `deploy/ops-001-d.psm1`, `deploy/remote-ops-001-d.sh`: allowlisted `YANDEX_LLM_MODEL` and `YANDEX_LLM_TIMEOUT_MS` for optional operator overrides through `release.env`.
Verification passed: `cargo fmt --check`, strict all-targets/all-features Clippy, `cargo test` (172 tests passed), and `deploy/tests/ops-001-d-tests.ps1`.
Production release `db3066d` succeeded on `rockplatform.win` (`readiness=passed`). Live production latency dropped from >5,000ms (timeout) down to 800–850ms per search request.

## YANDEX-HOME-005: all-property sensor extraction and multi-metric device cards (deployed, 2026-09-24)

Broadened Yandex Smart Home sensor extraction from single-metric temperature filters to all devices and sensor properties with available readings:
1. `src/providers/yandex_home.rs`: removed the `retrievable: true` restriction (which discarded battery-powered Zigbee sensors like Climate and Temperature sensors that report `retrievable: false` but hold valid cached measurements in `state.value`), and removed the `instance == "temperature"` filter. Implemented `parse_home_devices` and `home_devices`, extracting temperature, humidity, battery level, voltage, power, amperage, CO₂, pressure, and formatting units and localized property names.
2. `src/http/yandex_home.rs`: extended `/api/v1/browser/yandex-home/sensors` to return structured `devices` with their full property lists alongside a backward-compatible flat `sensors` array.
3. `api/openapi.yaml`: updated contract schemas (`YandexHomeSensors`, `YandexHomeDevice`, `YandexHomeDeviceProperty`, `YandexHomeSensor`).
4. `web/src/api.ts` & `web/src/app.tsx`: updated web client types and user cabinet rendering to display device cards with room labels, all sensor metrics (temperature, humidity, battery, etc.), and latest update timestamps.
Verification passed: `cargo fmt --check`, strict Clippy, `cargo test` (including openapi contract checks), `pnpm typecheck`, `vite build`, and `ux-regression.mjs` (11 passed). Production release `489c2a0` succeeded and public `https://rockplatform.win/health/ready` returned `{"status":"ok"}`.

## YANDEX-HOME-004: cross-site OAuth callback cookie relaxation and web status notifications (deployed, 2026-09-24)

Fixed the Yandex Smart Home OAuth callback failure (`/?yandex_home=failed`):
1. `src/http/auth.rs`: updated browser session cookie `rockserver_browser` from `SameSite=Strict` to `SameSite=Lax`, enabling browsers to send session cookies on top-level cross-site navigation redirects back from `oauth.yandex.ru`.
2. `src/http/yandex_home.rs`: relaxed callback cookie requirement; the single-use, unguessable cryptographic OAuth state consumed from the database authoritatively binds the callback to the owner account. If a cookie is present, it verifies that it matches the owner. Added structured logging for callback failures.
3. `web/src/app.tsx`: added handling of `yandex_home` query parameter (`connected` / `failed`), cleaned up the URL via `history.replaceState`, and displayed a clear Russian-language status message in the Yandex Home section of the account cabinet.
Verification passed: `cargo fmt --check`, strict Clippy, `cargo test`, `pnpm typecheck`, `vite build`, and `ux-regression.mjs` (11 passed). Production release `d977ded` succeeded and public `https://rockplatform.win/health/ready` returned `{"status":"ok"}`.

## YANDEX-HOME-003: fix PostgreSQL string concatenation syntax error in yandex_home store (deployed, 2026-09-24)

All 6 SQL statements in `src/persistence/account_postgres/yandex_home.rs` previously contained literal `+` string-concatenation characters, causing PostgreSQL syntax errors (`syntax error at or near "WHERE"`) during `GET /api/v1/browser/account` when evaluating `store.has_yandex_home_connection(user_id)`. Replaced the stray `+` symbols with standard Rust string line continuations (`\`) and added an opt-in integration test in `tests/postgres_integration.rs` covering all 6 methods of the Yandex Home connection store. Verification passed: `cargo fmt --check`, strict all-target/all-feature Clippy, and `cargo test`. Production release `bc15226` succeeded and public `https://rockplatform.win/health/ready` returned `{"status":"ok"}`.

## YANDEX-HOME-002: deployment configuration (deployed, 2026-09-24)

The protected OPS-001-D release path now carries `YANDEX_HOME_CLIENTID` and
`YANDEX_HOME_SECRET` from the ignored root `.env` into the root-only VPS
`release.env`, and Compose passes them only to the RockServer service. Values
remain allowlisted, absent when unset, replaced on a later deploy, and omitted
from summaries. Verified by the deployment-script regression suite, `cargo fmt
--check`, strict all-target/all-feature Clippy, and `cargo test` (172 library
tests; PostgreSQL and live-provider tests remain explicitly ignored).
Production release `a6e029b` succeeded and public
`https://rockplatform.win/health/ready` returned `{"status":"ok"}`.

## YANDEX-HOME-001: user-linked temperature sensors (deployed, 2026-09-24)

Signed-in browser accounts can now connect Yandex Smart Home through OAuth and
read only retrievable `devices.properties.float` temperature properties. The
link uses a one-time, account-bound state, and the user is returned to the
account cabinet after consent. OAuth access tokens are AES-256-GCM ciphertext
at rest, never returned by the API or rendered in the browser; a rejected or
invalid provider token is revoked and requires a new connection. The cabinet
shows only device/room labels, current temperature, unit, and source update
time. The implementation requires `YANDEX_HOME_CLIENTID` and
`YANDEX_HOME_SECRET`, plus the exact registered callback
`https://rockplatform.win/api/v1/browser/yandex-home/callback`.

Verified: `cargo fmt --check`, strict all-target/all-feature Clippy, `cargo
test` (172 library tests; PostgreSQL and live-provider tests remain explicitly
ignored), `pnpm build`, and `pnpm test` (11 passed).

## RS-ICON-012: false icon-import failure reduction (implemented locally, 2026-09-24)

Production sampling of the first import job (3,919 processed: 44% ready,
23% retryable, 27% permanent) showed that about two thirds of the errors
were artifacts of the fetcher: homepages heavier than the 256 KiB
inspection bound and sites that block requests without a User-Agent. The
fetcher now sends a browser-like User-Agent, the homepage limit is 1 MiB,
and oversized sources classify as permanent rather than infinitely
retryable; transport failures remain the only retryable class. Dead domains
(~17% of the sample) stay permanent by design. Verification passed:
`cargo fmt --check`, strict all-target/all-feature Clippy, and full
`cargo test` (225 passed). Deployment and a rerun job are pending.

## WEB-ADMIN-UI-001: desktop-first administrator console (implemented, 2026-09-24)

The `/admin` console now uses an isolated desktop-first layout with a persistent
sidebar, top-level session controls, wide table views, clearer station import
controls, and a dedicated administrator login card. The user account cabinet,
pairing screens, API calls, and interaction behavior were left unchanged.
The implementation intentionally uses scoped CSS instead of adding Tailwind or
another runtime dependency. Verification passed: `pnpm build` and
`pnpm test` (11 UX regression tests).

## RS-DOMAIN-001: production move to rockplatform.win (deployed, 2026-09-24)

The production deployment relocated from `alex.vault57.ru` to `rockplatform.win`
on a new host with fresh credentials and a fresh database; the old host and its
data remain untouched. The domain-bound constants are updated: the WebAuthn RP
id/origin, the first-party origin accepted for browser state changes, and the
OpenAPI server URL. Origin-dependent tests reference the constants.
`rockplatform.win` resolves through a Cloudflare proxy; the Let's Encrypt
certificate was issued through it without changes. Verification passed:
`cargo fmt --check`, strict all-target/all-feature Clippy, and full
`cargo test` (225 passed). **Production deploy:** host `217.60.60.57` was
bootstrapped and released with commit `a8f21aa`, then `84cb4eb` (adds the
previously missing `bootstrap_admin` binary to the deployment image), both
`status=succeeded` with `readiness=passed`. The fresh database seeded 16,825
stations with 0 failures. Public checks on `https://rockplatform.win`:
`/health/ready` 200, search 200, unknown-station icon `404`, `/admin` 200.
The administrator was bootstrapped and login verified (200 Bearer). The first
station-icon import was started through the protected admin API and homepage
favicon discovery is producing ready artifacts: after the first ~150 processed
items the persisted counters showed `ready=52` with `missing=30`,
`retryable_error=32`, `permanent_error=37`; a ready icon is served as
`200 image/webp` with a strong ETag and `304` on `If-None-Match`. The import
job continues in the background over all 16,825 stations; its saved progress
is visible on the Stations tab.

## Station-icon direction (replanned, 2026-09-22)

The approved icon plan has no CLI, cron, startup, or deployment sync path. A
protected administrator at `https://rockplatform.win/admin` starts a durable
background import job, polls its persisted counters, and sees server-hosted
thumbnails or placeholders in the station list. Manual upload, replace, and
confirmed removal preserve manual precedence over future catalog refreshes.
Production mounts persistent storage but never starts an import.

## RS-ICON-011: homepage favicon discovery (implemented locally, 2026-09-22)

The first production import correctly reported 16,825 missing and 0 ready:
the pinned production catalog release carries no explicit favicon URLs
(`full_release` imports set no icon source), and the worker previously used
only an already-stored `station_icons.source_url`, which was empty. The
import now also applies the roadmap's second-priority source for stations
with a homepage (15,810 of 16,825 in production): a bounded SSRF-checked
homepage fetch, the first `<link rel="icon">`/`apple-touch-icon` target, or
the `/favicon.ico` fallback, recorded as priority 1 below explicit catalog
sources. Ready metadata is published through an upsert so stations without a
metadata row become ready atomically; unsuccessful HTTP statuses classify as
permanent and transport failures as retryable. Verified by `cargo fmt
--check`, strict all-target/all-feature Clippy, and full `cargo test` (225
passed; 15 PostgreSQL/live tests ignored as designed).

## RS-ICON-007: admin import and server delivery (implemented locally, 2026-09-22)

`POST /api/v1/admin/icons/import` now requires an active administrator Bearer
session and the trusted first-party Origin before it creates and detaches one
durable import worker. `GET /api/v1/admin/icons/import` restores the latest
safe persisted counters after a page reload, and `GET` with a job UUID polls
one job. The first-party station list can start the job, shows its live counts,
and renders a server URL thumbnail with a local placeholder on 404.

`GET /api/v1/stations/{station_id}/icon` reads only ready prepared WebP files:
it does not fetch a source, redirects nowhere, uses a content-hash ETag, and
returns non-cacheable 404 for absent/corrupt storage. The importer is available
only when production config supplies `ROCKSERVER_STATION_ICON_DIR`. Process
startup makes an unfinished persisted worker `interrupted` through a metadata
update only; startup and deployment never initiate network import. Required
local checks passed: `cargo fmt --check`, strict all-target/all-feature Clippy,
and full `cargo test` (all regular tests; 10 PostgreSQL and 5 live-provider
tests remain ignored because no disposable `TEST_DATABASE_URL` or live
credentials were provided). `pnpm typecheck` and `pnpm test` also passed.

## RS-ICON-008: manual administrator override (implemented locally, 2026-09-22)

The Stations tab now offers a native file picker for a specific station and a
confirmed removal action. `PUT /api/v1/admin/stations/{station_id}/icon` accepts
only a bounded raw raster body, applies the existing signature/decode/WebP
normalizer, and sets a manual override without discarding the automatic source.
`DELETE` requires JSON confirmation `DELETE`, detaches only a manual override,
and deliberately retains its content-addressed artifact for a later safe orphan
cleanup. Both endpoints require the active administrator session and trusted
first-party Origin. Required local checks passed: `cargo fmt --check`, strict
all-target/all-feature Clippy, full `cargo test`, `pnpm typecheck`, and `pnpm
test`. PostgreSQL integration tests remain ignored because no disposable
`TEST_DATABASE_URL` was supplied.

## RS-ICON-009: catalog and search favicon URL (implemented locally, 2026-09-22)

The station domain and public/search/voice DTOs now always serialize nullable
`favicon_url`. PostgreSQL adds a `LEFT JOIN station_icons` and supplies the
same-origin `/api/v1/stations/{id}/icon` path only for `status = 'ready'`; it
does not alter ranking, ordering, streams, source URLs or offline catalogs.
The prepared endpoint remains the authority that verifies artifact presence at
delivery time. `cargo fmt` and `cargo check` passed; full verification is
complete: `cargo fmt --check`, strict all-target/all-feature Clippy and full
`cargo test` passed. The 10 PostgreSQL integration tests remain ignored because
no disposable `TEST_DATABASE_URL` was supplied.

## RS-ICON-010: persistent production icon storage (deployed, 2026-09-22)

The standard deployment creates `/home/rockserver/station-icons` with UID
`10001` ownership, mounts it to `/var/lib/rockserver/station-icons`, and sets
`ROCKSERVER_STATION_ICON_DIR` only for the RockServer service. Thus prepared
artifacts survive a container replacement while the catalog seed does not need
the volume. The deployment process does not create or run an import job.

Final whole-change verification passed 2026-09-22: `cargo fmt --check`,
strict all-target/all-feature Clippy, full `cargo test` (216 passed; 15
PostgreSQL/live-provider tests ignored as designed), `pnpm typecheck`,
`pnpm test` (11 passed), the OPS-001-D local regression suite, and
`ops-001-d.ps1 -Action deploy -DryRun`. This closes the per-stage deferred
verification of RS-ICON-002 through RS-ICON-010.

**Production deploy:** commit `179c9a8` was released with
`deploy/ops-001-d.ps1 -Action deploy` on 2026-09-22; the VPS deploy worker
returned `status=succeeded` with `readiness=passed`. Independently
confirmed: public `/health/ready` returned `HTTP 200 {"status":"ok"}`,
unknown-station `GET /api/v1/stations/{id}/icon` returns the contract `404`
with `Cache-Control: no-store`, and public search serializes
`favicon_url: null` for all stations because no import job has run. The next
step is the operator's explicit first icon import from the Stations tab at
`https://alex.vault57.ru/admin`; deployment itself never starts it.

## RS-ICON-002: metadata schema (implemented locally, 2026-09-22)

Migration `0022` adds only the `station_icons` metadata table and a due-import
index. It keeps file bytes outside PostgreSQL, enforces the ready-WebP metadata
invariant, and performs no network I/O. No icon endpoint, importer, job or UI
behavior is enabled by this schema-only step.

## RS-ICON-003: catalog icon sources (implemented locally, 2026-09-22)

The shared-catalog `faviconUrl` and Radio Browser `favicon` fields now enter
the internal `favicon_source_url` import path after HTTP(S) normalization.
PostgreSQL records the source and marks changed automatic sources for refresh
without overwriting a manual override or removing a ready artifact.

## RS-ICON-004: persistent artifact storage (implemented locally, 2026-09-22)

`station_icons` now provides a content-addressed WebP storage boundary and a
filesystem implementation rooted outside PostgreSQL. It accepts only canonical
hash keys, publishes through same-directory rename, and has no downloader or
HTTP route attached yet.

## RS-ICON-005: source validation and normalization (implemented locally, 2026-09-22)

The new boundary accepts only bounded PNG/JPEG/WebP/ICO source bytes, decodes
them within fixed pixel limits and stores only a square WebP result. External
fetching uses bounded redirects and rejects localhost/private/link-local DNS
results before each request. It is not exposed through HTTP and no job starts
it yet.

## RS-ICON-006: durable import coordinator (implemented locally, 2026-09-22)

Migration `0023` snapshots eligible stations into one active durable icon job.
The coordinator claims items, records terminal counters and starts no work by
itself. The admin route/UI integration is recorded separately as RS-ICON-007.

## Administrator station-list page size (implemented locally, 2026-09-22)

`GET /api/v1/admin/stations` and the first-party administrator console now
default to 50 stations per page, which is also the existing maximum. The
station pager advances by 50; administrator device and audit pages retain
their independent default of 25.

## RS-9: bounded station presentation in server-to-target playback (implemented locally, 2026-09-17)

The `station.play_stream` delivery created only after RockServer resolves a
controller's `station.play_station` now includes
`station: { name, icon_url }`. The exact `station_id` remains the authoritative
playback identity and is the only station fact that RockCast publishes in its
runtime state. `name` repairs a target-local fallback entry so `Now playing`
shows the selected station rather than an opaque catalog UUID.

This is deliberately target-only presentation, not a catalog transfer or a
new controller response: the server resolves the current catalog record,
attaches its bounded name, and sends the existing resolved stream only to the
target. The original controller command remains the only persisted/fingerprinted
input; no stream URL or presentation object appears in controller lifecycle
frames, directory state, logs, or error text. The current catalog has no icon
field, therefore the truthful server value is `icon_url: null`. The OpenAPI
schema and validation reserve a bounded public HTTP(S) `icon_url` for the
future catalog field without another wire change.

Rollout is target first, then server: the updated RockCast accepts an older
delivery with no `station` object, while its older strict parser would reject a
new field. Server checks passed: `cargo fmt --check`, strict
`cargo clippy --all-targets --all-features -- -D warnings`, full `cargo test`
(all regular tests passed), and `git diff --check`. **Production deploy:**
commit `509ea0c` was released with `deploy/ops-001-d.ps1 -Action deploy` on
2026-09-17; the VPS deploy worker returned `status=succeeded` and public
`/health/ready` independently returned `HTTP 200 {"status":"ok"}`. The
explicit server-only rollout occurred before RC-4b is installed on the Windows
target, so do not send a catalog selection to the old strict RockCast parser;
update/restart RockCast first, then perform the physical USB acceptance.

## RS-8: owner-scoped `runtime_state` projection in the directory (2026-09-17)

`DeviceControlDirectoryEntry` now carries an optional, owner-scoped
`runtime_state` field holding the revisioned `DeviceStateSnapshot`
(`state_revision`, `observed_at`, `received_at`, playback/volume/output/display).
It is served by the two existing transports only — REST
`GET /api/v1/device-control/directory` and the control WSS
`directory.snapshot`/`directory.upsert` fan-out, which share one DTO builder —
with no new endpoint, transport, pairing, or polling. The value comes from the
persisted latest-snapshot projection (`DeviceControlStore::load_device_state`),
never from the command lifecycle, and `state_revision` stays the device's own
monotonic revision.

Scope gating matches entity states: the field is serialized only for callers
holding `entity.state.read` (controller-role manifests via `granted_scopes`).
A target that never published state keeps the field absent from the JSON — not
`null`, not a fabricated `stopped`/`0%` — and `state_freshness` remains a
separate always-present fact. Cross-account isolation is unchanged: a foreign
account still does not see the entry at all.

Contract and fixtures: `api/openapi.yaml` 0.5.0 declares `runtime_state` as an
optional `$ref` to the existing `DeviceStateSnapshot`; the golden
`directory-snapshot-server.json` now shows two entries with `runtime_state`
(RockCast playing `station-rock-001` at 62%, ESP32 at revision 8 consistent with
the state-full/delta fixtures) plus a legacy offline entry demonstrating absence,
and the new golden `directory-upsert-server.json` demonstrates a local volume
change propagating with a strictly higher `state_revision`.

Verification: 156 library unit tests and 8 OpenAPI contract tests pass,
including the new directory projection tests, the strengthened stale-revision
guard test, and the hub latest-snapshot test. `cargo fmt --check`, strict
all-target/all-feature Clippy, full `cargo test` (211 passed overall), and
`git diff --check` pass. PostgreSQL-gated and live tests remain ignored as
usual. **Production deploy:** commit `511dd7b` (RS-8) was released through
`deploy/ops-001-d.ps1 -Action deploy` on 2026-09-17; the VPS applied embedded
migrations and the release gate returned `readiness=passed`, independently
confirmed as `HTTP 200 {"status":"ok"}` on the public `/health/ready`.
Physical acceptance (Phase 4, USB RockCast + RockMobile) is not claimed;
RockCast publishing (RC-4/Phase 1) and the RockMobile state-driven UI
(RM-4/Phase 3) are implemented in their repositories — see
[`roadmap/rockmobile-rockcast-live-control.md`](roadmap/rockmobile-rockcast-live-control.md).

## RC-4 / RM-4: authoritative live playback UI — implemented locally, physical handoff pending (2026-09-17)

The deployed RC-3 path has live acceptance: RockMobile can explicitly send
`station.play_station` and standard playback commands to a paired online
RockCast. RockServer already resolves that station command to a catalog-validated
`station.play_stream`; no client needs or may receive a raw stream URL.

The user-facing model is now present locally: RS-8 projects revisioned playback
and volume state through the existing owner-scoped directory, RC-4 publishes
truthful target facts, and RM-4 uses them rather than optimistic command success.
RS-9/RC-4b add the bounded display name needed for a station absent from the
local RockCast cache; its future nullable icon URL remains target-only. The
implementation record, UI states, API amendment, acceptance criteria, and
cross-repository deployment order are recorded in
[`roadmap/rockmobile-rockcast-live-control.md`](roadmap/rockmobile-rockcast-live-control.md),
with interactive mockups and embedded Hi-Res artwork consolidated in
[`live-control-mockups.html`](live-control-mockups.html).
`media.chromecast` and `media.relay` remain explicitly out of this scope until
RS-7 supplies server routing.

## RS-5: canonical terminal command errors (2026-09-09)

Server-generated terminal `command.result` failures now use the canonical v1
`DeviceControlError` shape: `code`, `message`, the original `device.command`
envelope `message_id` as `request_id`, and an empty object for `details`.
The ID is retained through asynchronous timeout and disconnect completion, so a
replayed stored result retains the originating request correlation. No fixture
or other wire shape changed.

Rockmobile's device-control JSON codec is forward-compatible
(`DirectoryDtos.kt:9` sets `ignoreUnknownKeys = true`), so it safely accepts
the added `details` field. Focused command-router and OpenAPI fixture checks,
formatting, strict Clippy, and the full Rust test suite passed.

## RS-4: device voice sessions route typed radio intents through device control (2026-09-09)

`/api/v1/voice/stream` now authenticates native device sessions with the same server-derived
principal boundary as control ingress. A device session must announce its declared `voice.main`
surface; `ready` echoes that surface and the server-derived `source_device_id`. Missing or invalid
device credentials fail before upgrade, while the anonymous and legacy station-search behavior and
result shape remain unchanged.

After final recognition, the device branch classifies only the bounded radio operations, converts
them to the existing `UserIntent` model, resolves an explicit current target equal to the source
device, and submits the resulting command through `CommandRouter.submit`. Play selects a unique
top-ranked station and submits `station.play_station`; RS-3 alone performs the
`play_station -> play_stream` resolution. Stop submits `playback.stop`; absolute volume submits
`volume.set_volume`. Other intents fail as `unsupported_intent`, tied top stations as
`clarification_required`, and target/capability/lifecycle failures retain deterministic frozen
codes. Terminal command status returns through the device-only voice result.

Cancel is implemented from start until commit and emits exactly one terminal `cancelled` error
after releasing recognition state. The frozen transport limits remain unchanged. The authorized
minimal RS-1 amendment adds the closed `VoiceDeviceCommandResult` and a complete
`VoiceStreamErrorCode`; only the cancel planned marker and planned wording for RS-4 fields were
removed. No session tail is persisted, and raw media or recognized text is absent from logs.

Verification: `tests/voice_stream_api.rs` 9/9 and `tests/openapi_contract.rs` 8/8 pass. The voice
suite covers routed play/stop/volume commands on the authenticated source target, router-only
play-stream resolution, succeeded/failed terminal status, cancel/resource release, invalid native
401 plus anonymous compatibility, ambiguity, unsupported intent, unchanged bounds, silence,
recognition failure, offline target, search timeout, and captured-log privacy.
`cargo fmt --check` and strict all-target/all-feature clippy pass; full `cargo test` reports 206
passed and 15 ignored external integration/live tests.

## RS-3: station.play_station resolves to server-validated play_stream (2026-09-09)

Task RS-3 of the rockcast-device-plan (coordinated from `rock-esp32/docs/plan-control.md`)
implemented the Step-3 command-router resolution frozen by RS-1 in `api/openapi.yaml` 0.5.0:

- `CommandBody` now carries the typed `station.play_stream` body with the two frozen variants:
  server-resolved `source=rockserver_catalog` (echoing the resolved `station_id`) and
  controller-supplied `source=direct_stream` (no station claim). Wire parsing enforces the
  strict variant shapes of the `StationCommand` schema.
- On `station.play_station` the router validates the target (player role plus `media.station`
  advertising `rockserver_catalog`), reserves the lifecycle, then resolves the station through
  the new `StationCatalog` boundary (`SearchService::public_station`, the same catalog as the
  public/device routes, 5 s budget), validates the resolved `stream_url` with the new literal
  SSRF gate, and dispatches `station.play_stream` to the target **under the same command_id**.
  The idempotency fingerprint and the persisted reservation keep the ORIGINAL controller
  command, so duplicate submissions replay the stored lifecycle without re-resolution, and the
  stream URI never enters persistence, controller frames, logs, or error texts.
- Deterministic failures terminate the lifecycle with `invalid_payload` and fixed messages
  (unknown station; station without a playable stream; invalid or non-public stream address);
  transient catalog errors/timeouts terminate with retryable `persistence_unavailable`; a
  controller sending the server-only variant, or a direct stream to a target that does not
  advertise `direct_stream`, is rejected with `invalid_payload`/`capability_not_supported`.
- The SSRF gate validates URI form only (scheme, host, no userinfo/fragment, port 1..=65535
  or scheme default, ≤2048 chars) plus literal IPv4/IPv6 and always-local names (loopback,
  private, shared, link-local, unique-local, multicast, benchmarking, documentation and
  reserved ranges; `localhost`; purely numeric hosts). DNS resolution and per-redirect checks
  are a documented limitation: the repository has no shared egress layer, and the frozen
  contract assigns redirect checking to the target's bounded stream client (RE-5).
- `x-rockserver-status: planned` was removed from the `StationStreamUri` schema (now
  `implemented`) and the info description was updated; the voice planned markers (RS-4) are
  untouched. All production router builders (including PostgreSQL) now wire the catalog into
  the command router.

Verification: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`
and `cargo test` pass. Router tests (6) cover the happy path (same command_id, resolved body
delivered only to the target, echo of station_id), five deterministic failures with
idempotent replay and URI-leak assertions on serialized controller frames, transient catalog
failure, controller-supplied play_stream gating, and capability/wiring rejections. Command
unit tests cover both wire variants and a 40+-case `validate_stream_uri` battery. Contract
tests stay green (`tests/openapi_contract.rs` 8/8 now asserts the implemented stream-URI
schema and that the voice cancel frame stays planned; `tests/device_catalog_api.rs` 12/12
unchanged).

Known limitations: DNS-level SSRF (a hostname that only resolves to a private address passes
the literal gate) and server-side redirect checking are deferred to a future egress layer;
terminal `command.result` errors serialize as `{code, message}` without the
`request_id`/`details` fields shown in the golden failed-result fixture — a pre-existing
divergence since DC-003, unchanged by RS-3 and reported to the control center. Direct
`playback.*`/`volume.*` behavior is unchanged. RS-4 (voice device-session/cancel) is pending.

## RS-2: device-facing catalog runtime implemented (2026-09-09)

Task RS-2 of the rockcast-device-plan (coordinated from `rock-esp32/docs/plan-control.md`)
implemented the two Step-3 device-catalog routes frozen by RS-1 in `api/openapi.yaml` 0.5.0:

- `GET /api/v1/device-control/catalog/stations` (browse): cursor = stable station ID of the
  last page item (`^[A-Za-z0-9-]+$`, ≤512), limit 1..=20 (default 20), `next_cursor` null
  exactly when no further page may exist. Reuses `SearchService::public_catalog`.
- `GET /api/v1/device-control/catalog/search`: GET query parameters — `q` (1..=128 chars,
  non-whitespace-only), `locale` (BCP 47-like, default `en-US`), `limit` 1..=20 — one ranked
  page with no cursor. Reuses `SearchService::interpret_and_search` under the same 5 s budget
  as the public search route; a timeout maps to the contract's 503 (the device contract has
  no 504).
- Authentication reuses the existing device-session mechanism: the short-lived native
  RockserverBearer from `POST /api/v1/auth/device-session` is resolved through
  `authenticate_control_ingress`/`NativeSessionResolver` (same path as
  `/device-control/directory`). Missing, unknown, expired, revoked, or non-native
  credentials return 401; an unavailable session store returns a retryable 503. No new token
  format and no extra scope: v1 needs only a valid non-revoked session (RS-1 decision).
- Responses are `DeviceCatalogPage`/`DeviceSearchPage` of `DeviceStationDto`: the mapping
  from domain stations drops `stream_url`, ranking fields, and provider/persistence
  identifiers by construction; `Cache-Control: no-store` on 200s.
- Rate limits mirror the public routes numerically (browse 60/20, search 30/10) but buckets
  are per authenticated device, so one device cannot exhaust the fleet quota; 429 carries
  `Retry-After` and `details.limit_scope = "device"`.
- Unknown or oversized parameters (including unknown query keys) are rejected
  deterministically with 400.
- Side fix surfaced by the cursor-walk test: `InMemoryStationRepository::list_public` and
  `list_admin` now sort by stable station ID like the PostgreSQL `ORDER BY s.id`; previously
  the unsorted pinned catalog could repeat stations across cursor pages.
- `x-rockserver-status: planned` was removed from exactly these two operations (now
  `implemented`); the play_stream (RS-3) and voice (RS-4) planned markers are untouched.
- New public builder `router_with_search_service_and_native_session_resolver` allows tests
  and firmware-facing harnesses to run the router with a deterministic session resolver.

Verification: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`
and `cargo test` pass. New `tests/device_catalog_api.rs` (12 tests) covers happy paths,
cursor pagination across all 41 builtin stations, parameter bounds (limit/cursor/q/locale,
unknown keys), 401 without/expired session, retryable 503s, search timeout mapping,
stream-URL-free responses (including stations with invalid stream URLs), and per-device
rate isolation. `tests/openapi_contract.rs` (8/8) now asserts the implemented status and
that both routes are registered and require a native device session.

Known limitations: the catalog is account-independent and requires no device-control scope;
the contract's 403 remains reserved (revocation is observed as 401 today). RS-4
(voice device-session/cancel) is pending; the RS-3 resolution this section awaited is
implemented above.

## RS-1: RockCast-radio contracts frozen before implementation (2026-09-09)

Task RS-1 of the rockcast-device-plan (coordinated from `rock-esp32/docs/plan-control.md`)
froze the Step-2 contracts in `api/openapi.yaml` 0.5.0 without any runtime change:

- Two `x-rockserver-status: planned` device-facing catalog paths behind the RockserverBearer
  device session — cursor-paginated browse (`GET /api/v1/device-control/catalog/stations`,
  explicit stable-ID cursor, at most 20 per page) and one-page ranked search
  (`GET /api/v1/device-control/catalog/search`, query at most 128 characters, at most 20
  results, no cursor by the F10 two-path decision). Both return the new `DeviceStationDto`
  without `stream_url`; the public anonymous catalog and search routes are unchanged.
- `station.play_stream` is now structurally enforceable: a server-only
  `source=rockserver_catalog` variant (requires the resolved `station_id`) and a controller
  `source=direct_stream` variant; SSRF bounds live in the shared `StationStreamUri` schema.
- The voice stream contract matches the enforced runtime exactly (16 kHz mono pcm_s16le,
  32 KiB chunks, 2 MiB/60 s session, 10 s idle, 75 s wall, 15 s provider, result limit 10)
  and documents the planned RS-4 device-session extension (`voice.main` surface,
  server-derived `source_device_id`, explicit `VoiceStreamCancel`).
- Decision recorded: `station_list`, `search`, `loading`, `offline` and `playback_error` are
  local device UI states; remote presentation views stay exactly `text`, `now_playing`,
  `sensor_grid`.
- Canonical fixtures updated: the ESP32 register fixture is the truthful radio shape
  (player/controller/display_surface/voice_endpoint, `media.station` = rockserver_catalog
  only, volume 0/100/1, `display.main` + `voice.main`, no sensors), manifest revision 2 and
  the directory snapshot stay coherent, and `device-catalog-response.json` demonstrates a
  stream-URL-free catalog page. The fixture README freezes the "accepted immediately, result
  async within 30 s" command semantics and the Rockmobile volume-compatibility rule.

Verification: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`
and `cargo test` pass; `tests/openapi_contract.rs` grew to 8 tests covering positive and
negative schema validation and proving the planned catalog routes are not yet registered by
the runtime router. RS-2/RS-3/RS-4 (implementation) remain pending.

## DC-019/DC-020 deferred; DC-039 selected (2026-09-09)

The owner has deferred DC-019 (ESP32 sensor modules) and DC-020 (sensor-to-display end to
end) because no physical sensors are currently available. They are not cancelled: their scope,
dependencies and acceptance criteria remain recorded, but no firmware or RockServer work should
begin until the hardware is available. The owner has instead selected DC-039 for execution,
authorizing the product decision required for its on-device interactive station browse GUI.
This does not change the protocol-v1 sensor scope or claim any sensor behavior as implemented.

## DC-018 GUI stack confirmed: LVGL v9 via esp_lvgl_port (2026-09-08)

The owner confirmed the DC-018 display-stack decision: LVGL v9 through the C `esp_lvgl_port`
component. MIT licensing, ESP32-P4 PPA hardware acceleration, built-in kinetic lists/scrolling
and ESP-IDF 6.1 Component Registry availability outweigh Slint's Rust-first developer
experience; Slint remains a documented fallback only if the cost of the owned thin binding
layer exceeds the paid embedded license. Rust owns protocol, state and presentation mapping;
the binding layer is owned firmware code, with the immature third-party v9 binding crates used
as references only. embedded-graphics stays limited to the DC-017 provisioning screen. The
decision is recorded in the roadmap task list (DC-018), the architecture roadmap Phase 5, and
the rock-esp32 `docs/rust-direction.md`. Documentation-only change; no runtime, OpenAPI,
migration or client behavior changed.

## External delegation via Antigravity CLI and first GUI-stack comparison (2026-09-08)

`docs/codex-project-context.md` now records a standing convention for delegating bounded
subtasks to Google Antigravity through the local headless CLI (`agy`, `%LOCALAPPDATA%\agy\bin`),
including allowed/forbidden task classes, secret-exclusion rules, model selection per call,
and the requirement that every load-bearing fact from an external answer is re-verified against
an independent source before any decision uses it.

The first delegated run compared LVGL v9 (esp_lvgl_port + Rust bindings), Slint, and
embedded-graphics as the DC-018 GUI stack for the JC4880P443C_I_W display, executed on
Gemini 3.1 Pro with a JSON-schema-bounded response. The external answer ranked Slint 8.5,
LVGL 7, embedded-graphics 4, and flagged Slint's embedded licensing as the deciding risk.
Independent verification confirmed and sharpened the three load-bearing claims: Slint's
royalty-free license excludes embedded devices, so a proprietary ESP32 product needs the paid
commercial plan (about $72 per developer seat per year) or GPLv3; LVGL v9 Rust bindings exist
but are new and API-unstable (`oxivgl`, `lightvgl-sys`), while the classic `lvgl` crate tracks
v8; Slint is officially distributed in the Espressif Component Registry with working ESP32-P4
demos but renders in software. The synthesized recommendation for DC-018: LVGL v9 through the
C `esp_lvgl_port` component with the Rust side owning protocol/state and a thin owned binding
layer, with Slint as the fallback if FFI friction proves costlier than the license; the final
stack decision stays with the owner as DC-018 requires. No runtime, OpenAPI, migration or
client behavior changed.

## Roadmap audit — Milestone D realigned with the connected ESP32 hardware (2026-09-08)

The device-control roadmap was audited from Milestone D onward against the live rock-esp32
checkout (JC4880P443C_I_W: ESP32-P4 v1.3 with no radio, ESP32-C6 Wi-Fi over ESP-Hosted/SDIO,
4.3-inch display, 16 MB flash; Rust hosted by ESP-IDF 6.1). The task list now matches verified
state: DC-010 and DC-012–DC-016 are marked complete with pointers to the client-side logs
(RockMobile → RockServer → RockCast physical command E2E accepted 2026-09-07; the Chromecast
hardware smoke remains unperformed). DC-017 records the board bring-up preconditions
(ESP-Hosted/SDIO Wi-Fi, SNTP, one HTTPS request), the minimal pairing screen (short code,
verification phrase, QR), the WSS transport decision under ESP-IDF 6.1, the RockCast code-reuse
strategy (transport-agnostic protocol layer and pairing state machine as future shared-crate
candidates in a separate repository; the egui GUI is not portable), and board-specific
acceptance (ESP32-C6 reset via GPIO54, SDIO power-cycle recovery, secret-free logs). DC-018 now
requires an explicit GUI-stack decision (LVGL, Slint or embedded-graphics) and bounds the v1 GUI
scope to `text`/`now_playing`/`sensor_grid` in a RockCast-like theme. A new product-gated
Milestone D2 records the deferred decisions: DC-039 interactive on-device station browse and
DC-040 local audio output; neither blocks Milestones E–G. The architecture roadmap's Phase 5,
repository-boundary and ordering sections were aligned with this order. This is a Markdown-only
planning change: no runtime, OpenAPI schema, migration or client behavior changed, so no build
or test run was needed.

## DC-016 forward full-state revision resync (2026-09-07)

Staging evidence showed RockCast trapped in a non-converging reconnect loop (one
`devices/connect` upgrade every ~51 s): the player's monotonic state counter had run ahead
of the server projection (client 19, stored 4) because facts may be published while the
socket is down, and both admission layers classified the reconnecting full snapshot as a
revision gap. A complete snapshot is the protocol's resync primitive, so a forward revision
now overwrites the stored projection in the in-memory state hub and in the PostgreSQL
latest-snapshot upsert instead of requesting another resync the client cannot satisfy.
Stale/replay/conflict handling, strictly ordered deltas, entity telemetry, manifests,
authentication, scopes and commands are unchanged; `api/openapi.yaml` documents the rule.
Verification passed: `cargo fmt --check`, strict all-target/all-feature Clippy, `cargo test`
(146 library tests, 22 suites; PostgreSQL integration remains opt-in). Staging deployment
and the physical RockCast/RockMobile retest are recorded below after they complete.

## DC-016 stale full-state reconnect gate (2026-09-07)

A player reconnect may submit a syntactically valid but stale full snapshot after an earlier
connection has already advanced the server projection. The snapshot still cannot replace that
projection, but it now satisfies the reconnect state gate; both the in-memory and PostgreSQL
`Stale` outcomes are valid acknowledgements. Otherwise the first heartbeat closes a healthy
player roughly 20 seconds later. Revision gaps and conflicts still request a resync, and no
authentication, scope, command, directory or wire-schema behavior changed.

Focused control-plane tests passed locally. Staging deployment and physical retest are recorded
only after they complete.

## DC-016 E2E controller-state gate (deployed, 2026-09-07)

The control WebSocket now distinguishes a controller-only manifest from a device that publishes
runtime facts. A role set containing only `controller` can heartbeat immediately after registration;
it has no playback/volume/output state to fabricate. Player and hybrid manifests still require the
existing complete state snapshot and retain the resync gate. This is a lifecycle-only correction:
no public schema, authentication, pairing, scope, directory, command or persistence contract
changed. Verification passed with formatter, strict all-target/all-feature Clippy and `cargo test`;
PostgreSQL/live-provider suites remain opt-in. Staging commit `5c4698b` deployed successfully and
its external HTTPS readiness returned 200. Server WebSocket lifecycle tests, RockCast device-control
tests and RockMobile unit tests passed. Physical paired-device E2E remains pending.

## DOCS-001 — source navigation map (complete, 2026-09-04)

`src/ARCHITECTURE.md` now provides a compact, code-adjacent map of every root module, dependency
direction, focused control/persistence submodules, test locations, and safe reading order. The
crate root points to it and the persistent Codex context lists it among the reference documents.
It intentionally describes responsibilities and boundaries rather than duplicating implementation
or HTTP schemas, keeping code-navigation context small. No runtime, public API, persistence,
provider, authorization, or service-diagram behavior changed.

## REFACTOR-003 — layered domain and persistence boundaries (complete, 2026-09-04)

The largest remaining source modules were reduced to focused private units while preserving their
public Rust APIs. `src/device_control.rs` is now a compatibility facade over identities and
validation, manifest metadata, runtime state, commands, lifecycle values and store contracts.
`src/persistence/account_postgres.rs` is an account-store facade over account, browser, passkey,
pairing, rate-limit, cleanup and native-session implementations, with private row mappings kept in
one location. The existing unit tests for device control, command routing, intent resolution and
search orchestration now live beside their respective domain modules rather than among production
logic.

No endpoint, WebSocket/OpenAPI message, JSON serialization, authentication, scope, owner-scoping,
presence, state, command, idempotency, persistence, migration, configuration, logging or audit
behavior changed. The service diagram was reviewed and needs no update because the change only
introduces internal source boundaries. Verification passed: `cargo fmt --check`, strict
all-target/all-feature Clippy, `cargo test` (141 library tests plus regular suites), the four
OpenAPI contract tests, and `git diff --check`. PostgreSQL integration remains skipped because no
safe disposable `TEST_DATABASE_URL` was supplied.

## REFACTOR-002 — cohesive control and intent module boundaries (complete, 2026-09-04)

The device-control WebSocket lifecycle remains in `src/http/control.rs`, while its private v1
wire DTOs, frame bounds, serialization, parsing and protocol-close helpers now live in
`src/http/control/protocol.rs`; revision admission and state merge helpers live in
`src/http/control/state.rs`. `src/device_control_intent.rs` remains the transport-free resolver
facade, and its public schema, validation, contextual inputs and result types now live in the
private `src/device_control_intent/model.rs` module and are re-exported unchanged.

No endpoint, WebSocket/OpenAPI message, JSON serialization, authentication, scope, owner-scoping,
presence, state, command, idempotency, persistence, migration, configuration, logging or audit
behavior changed. The service diagram was reviewed and needs no update because this is an internal
code-boundary refactor only. Verification passed: `cargo fmt --check`, strict all-target/all-feature
Clippy, `cargo test` (141 library tests plus regular suites), OpenAPI contract fixtures, and
`git diff --check`. PostgreSQL integration remains skipped because no safe disposable
`TEST_DATABASE_URL` was supplied.

## DC-011 — typed intents and presentation builder (complete, 2026-09-03)

`device_control_intent` is a transport-free, versioned typed boundary for future text/voice
parsers. It accepts only bounded `UserIntent` variants (`play_radio`, sensor reads, media/volume,
now-playing, and narrow actuator proposals); it contains no raw command, provider call, SQL, URL,
or direct execution path. A caller supplies a server-derived actor, account-owned DC-010 directory
projection, server command ID/time, and request-local context. The resolver first validates the
intent, owner namespace and explicit scopes; it then checks live presence, role, capability,
manifest allowlist, target/entity/surface existence and state freshness before returning a typed
plan, clarification, confirmation or error. Roles/capabilities never substitute for scopes.

Resolution ordering is explicit IDs, then request-local current target/surface, then one compatible
candidate. No persistent preference was added. Directory v1 has no canonical home/area model, so
an area is rejected unless a caller supplied one explicit canonical mapping for that one request;
names and IDs are never guessed. There is no broadcast or offline fallback. `show_sensors` builds
only canonical `sensor_grid` cards and a specific display command. Fresh values remain current;
stale values preserve their value and `stale` freshness, while unavailable and missing values are
rendered as explicit `null` with unavailable/unknown state, never zero. `query_sensor` has no
display command and returns a bounded text presentation only for exactly one readable state.
`now_playing` requires known active observed playback and shows the truthful station ID because v1
state has no catalog-title field. Allowed actuator requests require explicit device/entity,
`actuator.control`, live allowlisted actuator capability and return confirmation only; lock/climate-
like or non-allowlisted entities are denied. Commands produced for media/display use the existing
DC-009-compatible typed model, including its declared volume/mute commands, but DC-009 remains the
sole dispatch/lifecycle router. No voice endpoint, LLM integration, persistent target preference,
Home Assistant adapter, client work, or public endpoint was added; CommandInterpreter integration
remains DC-025 and sensor-display delivery remains DC-020.

## DC-010 — controller directory (complete, 2026-09-03)

`GET /api/v1/device-control/directory` is now a runtime native-control projection, not a
replacement for the existing inventory/list/revoke route. It resolves only the existing native
`RockserverBearer` to server-derived account/device identity, returns 401 for invalid native
credentials and retryable 503 for unavailable control storage, then requires the server-computed
`device.directory.read` scope before reading any account-owned projection. The bounded v1
projection joins existing active account devices with their DC-005 manifest/latest state and DC-007
presence; entity values are omitted unless `entity.state.read` is granted. It exposes no pairing
or credential material, provider IDs, or user IDs. Only canonical `domain` and `device_class`
filters exist; `home` and `area` are not modelled and are rejected rather than treated as wildcards.

Registered controllers subscribe to the existing account-local bounded hub before their directory
snapshot is built. The returned `directory_revision` is the server watermark; every later owned
presence, manifest, device-state, or entity-state transition rebuilds only the affected permitted
entry and emits `directory.upsert`. A lagging receiver is closed with
`directory_resync_required`, so it reloads the HTTP snapshot rather than continuing from an
unknown gap. Reconnect replaces the old DC-007 socket generation, which also ends its subscription.
DC-011 intents/presentation and DC-015 client UI remain out of scope.

## DC-009 — live command routing (complete, 2026-09-03)

The authenticated control WebSocket now admits commands only from the active server-derived
principal whose registered manifest carries the controller role and an explicitly server-granted
command scope. Before durable reservation it checks same-owner namespace, exact active target
generation, target role/capability and the required entity/surface plus bounded typed payload.
The registry has a bounded per-connection server delivery channel, so only the one active target
generation receives a command; it never builds an offline queue or blocks a producer.

The lifecycle is `command.received`, target-only `command.accepted`, then exactly one terminal
`command.result`. Target timestamps are replaced with server observation time; a result is accepted
only from the matching owner/device/connection generation. Target loss/replacement and timeout
persist a terminal failure; duplicate or late result cannot alter it. The existing DC-005 command
store remains the single idempotency/audit mechanism: SHA-256 fingerprints cover the client-visible
canonical request for 24-hour replay, while a server-selected default deadline does not make an
otherwise identical retry conflict. Reused IDs with another owner, target, or fingerprint conflict.
The v1 contract has no explicit cancel message, therefore deadline/loss are the implemented
cancellation policy. DC-010's public directory/subscriptions and DC-011's user-intent/presentation
routing remain out of scope.

Verification passed: `cargo fmt --check`, strict all-target/all-feature Clippy, full `cargo test`
(132 library tests plus regular suites), OpenAPI contract fixtures, and `git diff --check`.
PostgreSQL integration remains skipped because no safe disposable `TEST_DATABASE_URL` was supplied.

## Graphify agent policy removed (2026-09-02)

The Cursor rule `.cursor/rules/graphify-usage.mdc` was deleted, and the matching Graphify
section was removed from `AGENTS.md`. The global Graphify agent skill under
`~/.claude/skills/graphify` was also removed earlier in the same cleanup. Historical mentions
in older status/task entries are unchanged archival text.

## DC-004 — device-control domain model (complete, planned runtime, 2026-09-02)

`src/device_control.rs` now exposes the transport-independent protocol-v1 domain layer: separate
device/command/message/connection/event/operation/delivery IDs; devices, entities, surfaces,
roles/scopes, capabilities/manifests, runtime/entity state, freshness/quality, presentations,
commands and command lifecycle values. It uses checked RFC3339 instants through the lightweight
`time` crate, with no wall-clock tests. Unknown valid namespaced capabilities round-trip with their
extra fields; unknown namespaced commands are preserved but explicitly return `unsupported_command`.
Known variants remain validated, as do manifest bounds/uniqueness, numeric/unit consistency,
deadline bounds, revision ordering and terminal results. No route, WebSocket, persistence,
migration, credential, provider, client or voice-contract behavior was added or changed. The next
device-control step is DC-005.

## API namespace consolidation (deployed to staging, 2026-09-02)

All first-party product, account, browser, device, administrator, search, and voice routes now use
`/api/v1/*` exclusively. The former non-namespaced compatibility registrations were removed rather
than redirected. Voice remains a single endpoint per transport: requests without `Authorization` use
anonymous limits, while a supplied Bearer is validated as a legacy deployment token or a paired
native-session token. RockCast, the administrator web client, OpenAPI, Caddy matchers, and active
documentation use the same namespace. External SpeechKit provider URLs are unchanged.

OPS-001-D deployed commit `75f0fc5` to `alex.vault57.ru` with `status=succeeded` and public
readiness `200`. `POST /api/v1/search` returned `200`; the removed `POST /v1/search` alias returned
`405` as expected.

## Codex workflow policy (2026-09-02)

RockServer Codex tasks must use only the primary checkout `C:\repos\rockserver` on
branch `master`. Separate Git worktrees for this repository are no longer allowed by
policy. The rule is recorded in `.cursor/rules/master-workflow.mdc` and
`docs/codex-project-context.md`.

## DC-000 — Windows-first readiness decision (GO, 2026-09-02)

The device-control protocol may start at DC-001.  A read-only audit of the current
`C:\repos\rockserver` and `C:\repos\rockcast` checkouts confirms that RockCast's
text-search path is operationally coherent: releases call anonymous `POST /api/v1/search`
at `https://alex.vault57.ru`, and a failed or empty service result preserves the embedded
catalog plus Radio Browser fallback and existing playback.  The account binding needed by
a future registered player is also present (`device_id`/device secret protected by DPAPI
and `POST /api/v1/auth/device-session`), but it is not a device-control connection.

Voice route selection is now stable: an anonymous RockCast session uses
`wss://.../api/v1/voice/stream`, while a paired PC renews its native access token through
`POST /api/v1/auth/device-session` and uses the same WebSocket path with Bearer authentication.
The voice routes accept either the legacy deployment Bearer or an active paired native-session
Bearer, resolving the prior token rejection. A transient token-renewal failure preserves the
durable binding and uses the anonymous mode. RockServer
provides bounded buffered SpeechKit v1 and selectable v3 recognizers when `YANDEX_AI_API_KEY` is
configured; absent configuration deliberately returns `speech_provider_unavailable`, leaving
text search and local playback usable.  A second STT provider and retry/circuit-breaker policy
remain future hardening, not a protocol blocker.

Current RockCast control entry points are documented for the later protocol adapter:
`app/actions/playback.rs` calls `PlaybackController::play`, `stop`, and `set_volume`;
`playback/mod.rs` owns generation/state events and delegates local output to `LocalPlayer`
and receiver output to `CastService`; `cast/client/mod.rs` owns discovery, CASTV2
play/stop/current-volume; and `relay/mod.rs` owns the LAN HTTP relay lifecycle selected by
the persisted `cast_relay` toggle.  No device-control client, capability manifest, or
remote command adapter exists in RockCast.

The removed `docs/windows-production-roadmap.md` and unperformed Windows E2E/failure
coverage are explicitly out of this decision.  The voice/authentication route and degraded
STT behaviour are now defined sufficiently for DC-001; no ESP32 firmware was started by
DC-000.

RockCast changed only at the existing voice/session client boundary.  RockServer now documents
and enforces native-session Bearer acceptance on the canonical voice command and stream routes;
no database schema or deployment changed.  RockCast verification passed: `cargo fmt --check`,
strict all-target/all-feature Clippy, and `cargo test` (97 unit tests plus non-live integration
coverage).  RockServer `cargo fmt --check`, strict all-target/all-feature Clippy, and `cargo test`
passed; external provider and database cases are opt-in by design.

## DC-003 — device-control v1 golden fixtures (complete, planned runtime, 2026-09-02)

`tests/fixtures/device-control/v1/` is now the single canonical raw-JSON fixture set for
RockServer, RockCast, RockMobile and future firmware contract tests. It includes negotiation,
truthful RockCast and ESP32 registration/manifests, full/delta state, sensor telemetry,
controller directory projection, `sensor_grid`, command lifecycle success/failure and semantic
rejection flows. Home Assistant is represented only as source-neutral, allowlisted normalized
entity directory/state projections: it is neither registered as a paired device nor given a
provider-native ID, credential, WebSocket or service-call contract.

`tests/openapi_contract.rs` registers every JSON fixture, rejects unregistered/missing fixtures,
and validates each against its named OpenAPI component with dev-only `jsonschema` 0.30 (JSON Schema
2020-12 plus the OpenAPI component `$ref` graph). The test also checks message/command correlation,
one terminal lifecycle result, revision progression, explicit target, registration identity
exclusion and semantic error replies. The fixture review exposed a compatibility gap: an unknown
namespaced command was prohibited by the command union despite the v1 rule requiring a structured
`unsupported_command`. `UnknownCommandBody` now accepts only unknown namespaced command envelopes;
known command branches retain their strict payload schemas.

Focused fixture validation (4 tests), `cargo fmt --check`, strict all-target/all-feature Clippy,
and full `cargo test --jobs 1` pass. External PostgreSQL/provider tests remain ignored behind
their explicit gates; no database query changed. Runtime WebSocket/HTTP routes, persistence,
clients, firmware and a Home Assistant adapter remain unimplemented, and `/api/v1/voice/stream`
is unchanged. The next device-control step is DC-004.

## DC-002 — device-control protocol v1 contract (complete, planned runtime, 2026-09-02)

`api/openapi.yaml` now defines the contract-first, machine-marked planned operations
`GET /api/v1/devices/connect` and `GET /api/v1/device-control/directory`. Both accept only the
short-lived native-session `RockserverBearer`; the server derives `user_id`/`device_id`, and the
registration payload cannot assert identity or carry pairing/device secrets. Existing
`GET /api/v1/devices` remains the implemented account inventory/list-revoke contract, and the
existing voice WebSocket is unchanged.

Protocol major 1 defines a shared JSON envelope, negotiation/registration, truthful roles and
capabilities, bounded entity/surface manifests, heartbeat/presence, full/delta device state,
entity telemetry/freshness, directory snapshot/upsert/removal events, explicit-target typed
commands, received/accepted/one-terminal-result lifecycle and structured errors. Exact limits are
65,536-byte frames, 61,440-byte payloads, 32 capabilities, 256 entities, 16 surfaces, 50 directory
devices, 20-second heartbeat, 60-second offline TTL, 10-second registration, 16/8 in-flight
commands per connection/target, 10-second default and 30-second maximum command deadlines, and a
24-hour command-id idempotency window; stream URIs allow at most five fully revalidated redirects.
Reconnect requires full manifest/state resync and never
re-executes a retained duplicate command.

The focused OpenAPI contract test and full required verification pass: `cargo fmt --check`, strict
all-target/all-feature Clippy and `cargo test --jobs 1`. Contract checks cover parsing, planned
markers, native-only security, bounded constants, identity/secret exclusions, local references,
discriminator mappings and unique operation IDs. External PostgreSQL/provider tests remain ignored
behind their explicit gates; no database query changed. No WebSocket route, directory handler,
persistence, router, client, firmware or DC-003 fixture was implemented. The next device-control
step is DC-003.

## DC-001 — device-control identity and authorization model (complete, 2026-09-02)

The future device-control plane is now constrained to the existing account-owned model:
an active native session resolves to the existing `(user_id, devices.id)` boundary, while the
durable device secret only renews that short-lived session. Device roles are functional
capabilities, not permissions; a separate minimum policy vocabulary covers directory/presence
read, entity-state read, media, display and actuator control. Every future dispatch must verify
actor identity, same-owner target, scope, role/capability/schema, availability/freshness and
confirmation policy. Cross-user access, hidden broadcast and device-control access through admin
principals are denied by default.

The roadmap records the permission matrix for RockMobile, RockCast, ESP32, a future automation
principal and the Home Assistant adapter. Automation identity, shared homes/delegation and
fine-grained policy remain explicitly deferred; Home Assistant uses a separate least-privilege
integration credential rather than account-device pairing. Intent safety distinguishes fresh,
unambiguous reads; ordinary media/display control; clarification for ambiguous resolution; and
explicit confirmation for side-effecting/risky actuator operations. No Rust, migration, OpenAPI
or runtime behavior changed. This is the historical DC-001 decision; the current next
device-control step is DC-004.

Verification: targeted migration, auth, HTTP, persistence and OpenAPI inspection; documentation
consistency review; `git diff --check`; and searches for stale non-canonical device-control
non-canonical endpoint references and prohibited duplicate pairing terminology. As a Markdown-only
decision record, no build or test run was needed.

## RS-ADMIN-006 SPA administrator console (implemented locally, 2026-09-01)

The former Axum server-rendered `/admin` shell is superseded: Caddy now serves the existing
first-party Preact/Vite bundle at `/admin` in the same local and production topology, while
`/api/v1/admin/*` remains reverse-proxied to RockServer before the SPA fallback. The administrator
Bearer exists only in Preact state and is cleared on logout or `401`; reload requires login.
The read-only tabs are Devices (safe paired-device projection), Audit (request records plus security
events) and Stations (repository-side name/tag filtering, stable bounded pagination). No mutation,
credential lifecycle, token persistence, or new frontend dependency was added. Local Compose now
binds Caddy to loopback port 80 so the intended entry point is `http://localhost/admin`.

Verified serially: web typecheck/lint/test/build, `cargo fmt --check`, strict Clippy and `cargo test`
passed. A loopback-only disposable Docker Desktop PostgreSQL run passed the admin durable-query
integration test, including the unified audit query; the container was removed. `docker compose
config --quiet` accepted the merged local Caddy/RockServer topology. No Caddy image was locally
available, so Caddyfile validation and a browser `http://localhost/admin` smoke were not run.

## Local administrator launcher (2026-09-01)

`run-rockserver-admin-local.ps1` starts host `cargo run` for RockServer and a disposable Caddy
container that serves `web/dist` at `http://127.0.0.1:3080/admin` while proxying `/api/v1/*`,
`/api/v1/*`, and `/health/*` to the host listener. It sets `ROCKSERVER_LOCAL_ADMIN_ORIGIN` to the
Caddy loopback origin (default port `3080`, overridable with `-AdminUiPort`). It builds `web/dist`
when missing. `run-rockserver-local.ps1` remains the API-only launcher without SPA hosting.

## Local launcher alignment (2026-09-01)

`run-rockserver-local.ps1` now creates a non-logged process-local trusted-proxy credential when
the ignored local `.env` omits it, matching the production router's startup requirement. It enables
admin login only from its exact `http://127.0.0.1:<port>` loopback origin; arbitrary LAN origins
remain rejected and production keeps the approved HTTPS first-party proxy origin. Administrator
bootstrap remains an explicit protected command.

## RS-ADMIN-005 operational hardening (implemented locally, 2026-09-01)

Administrator Bearer refresh is now an atomic PostgreSQL replacement: the new opaque-token hash is
inserted and the prior session is revoked in one transaction, so an error leaves the existing
session usable and never creates a second active session. Authenticated admin routes now write a
bounded operational record containing only request ID, principal/session UUIDs, static endpoint,
safe outcome, duration and timestamp. Request bodies, query/search text, transcripts, headers,
passwords and Bearers are excluded. The write path removes records older than 30 days. The new
operator runbook documents backup/restore, incident revocation and deployment acceptance; a restore
must revoke admin sessions before reuse. RockCast product routes remain public and user identity
uses pairing; no RockCast machine-credential lifecycle was added. Request-log UI/read models and a
bulk revocation operator remain later explicitly scoped work.

Verified locally: `cargo fmt --check`, strict all-target/all-feature Clippy, and `cargo test`
(113 library tests plus all non-ignored target/contract suites) passed serially, as did the
OpenAPI contract suite and `git diff --check`. A disposable local Docker Desktop
`pgvector/pgvector:pg17` database then passed
`postgres_admin_auth_queries_are_durable_and_revocable`; it covered every new or changed
administrator persistence query, including atomic rotation and request-record retention. The
loopback-only disposable container was removed after the test.

## RS-ADMIN-004 administrator console (implemented locally, 2026-09-01)

`GET /admin` is now a first-party Axum server-rendered login shell with locally served CSS and
JavaScript. Successful RS-ADMIN-003 login hands its opaque administrator Bearer token only to a
JavaScript variable in the current page; the shell never serializes it and the helper does not use
cookies, storage, URL state, DOM insertion, logs, or third-party code. Logout and any `401` clear
the authenticated view and token. The protected, read-only `GET /api/v1/admin/stations` presentation
model is bounded to 50 records and reuses the current catalog read service without new SQL.
All `/admin` assets and `/api/v1/admin/*` responses carry `Cache-Control: no-store`, restrictive
same-origin CSP, nosniff/referrer/permissions protections; existing login/refresh/logout Origin
validation remains the state-change boundary. No import, credentials, logs, password changes, or
other operator controls were added. Verification results are recorded in the current task log;
the next scope is RS-ADMIN-005.

## RS-ADMIN-003 administrator sessions (implemented locally, 2026-09-01)

`/api/v1/admin/auth/login`, `/refresh`, `/logout`, and the deliberately minimal protected
`GET /api/v1/admin/session` now form a separate administrator boundary. Login validates the existing
Argon2id PHC password, issues a 15-minute opaque Bearer value whose SHA-256 hash alone is stored,
and records safe durable attempt/audit classes. Refresh replaces and revokes the prior session;
logout revokes it immediately. Login uses the durable username+trusted-source-IP correlation key
and locks after five failed attempts in fifteen minutes. State-changing admin requests require the
existing trusted first-party Origin/proxy boundary; forwarded identity is ignored without that proof.
Public `/api/v1/*`, legacy `/api/v1/*`, passkey/browser-session, and local `/admin` preview behavior
are unchanged. The disposable `pgvector/pg17` run passed the RS-ADMIN-003 durable-query test and
the RS-ADMIN-002 bootstrap concurrency test when each used the disposable database serially.
The pre-existing all-ignored suite is not safe to run concurrently against one database: four
unrelated tests collide on shared cleanup/fixtures. The next scope is RS-ADMIN-004.

## RS-ADMIN-002 protected administrator bootstrap (implemented locally, 2026-09-01)

The new `bootstrap_admin` one-shot binary accepts `ROCKSERVER_ADMIN_BOOTSTRAP_USERNAME` and
`ROCKSERVER_ADMIN_BOOTSTRAP_PASSWORD` only from its process environment. It does not load `.env`
files and accepts no secret command-line arguments or HTTP input. The password is validated,
hashed with Argon2id, and only its PHC representation reaches PostgreSQL. Migration `0019` adds
the bootstrap username metadata and a singleton index. One CTE creates the principal, credential,
and `admin_created` audit event atomically; an existing principal, including a concurrent winner,
returns a no-op and never replaces its credential. Config, hash and store errors use safe messages,
and secret-bearing config/hash debug output is redacted.

Verified locally: `cargo fmt --check`, strict all-target/all-feature Clippy, `cargo test` (109
library tests plus regular integration suites), `git diff --check`, and `.env` ignore verification
passed. A temporary local loopback `pgvector/pgvector:pg17` PostgreSQL database was available for
the required disposable test; `postgres_admin_bootstrap_is_atomic_and_idempotent` passed and proved
that concurrent attempts produce exactly one principal, password credential, and creation event.
The temporary container was removed. No HTTP login/session middleware, UI, deployment, staging, or
external provider test was added. The next scope is RS-ADMIN-003: administrator login/session
authentication and abuse resistance.

## RS-ADMIN-001 durable administrator identity foundation (implemented locally, 2026-09-01)

Migration `0018` adds administrator-only principals, Argon2id password-hash credentials, opaque
token-hash sessions, hashed account/source-IP login attempts, and safe security events. The tables
are separate from `users`, passkeys, devices, browser/native sessions, and future RockCast
machine-client credentials. The new domain/persistence boundary accepts no raw password or token
material; it includes an in-memory deterministic fake and a PostgreSQL implementation. No routes,
middleware, bootstrap command, UI, OpenAPI behavior, staging data, or deployment were changed.
Verified locally: `cargo fmt --check`, strict all-target/all-feature Clippy, and `cargo test`
passed. The full ordinary suite includes 106 library tests. A disposable PostgreSQL 17 database was
available through local Docker; `postgres_admin_identity_foundation_rejects_invalid_hash_state`
passed against it, exercising every new administrator persistence query and its password/token hash
constraints. No staging, deployment, or external-network test ran. The next implementation task is
RS-ADMIN-002.
## Codex cross-project context (documentation, 2026-09-01)

`docs/codex-project-context.md` is the canonical persistent starting context for
future bounded Codex work across RockServer, RockCast and RockMobile. It records
the actual current boundaries, the approved admin Bearer-session decision, and
the station-icon delivery order. It explicitly distinguishes implemented
behaviour from the icon roadmap: the icon endpoint and public `faviconUrl` are
not yet live. Future Codex tasks use the current master checkout by default,
without creating a worktree. No Rust, API, migration, deployment, staging data
or client behaviour changed.

The RS-ADMIN-005 backlog does not include obsolete RockCast machine credentials:
current RockCast product routes are public and user identity is handled through
pairing.

## Station icons (deferred, 2026-09-01)

The approved future design remains in `docs/roadmap/station-icons.md` and the
ordered `RS-ICON-*` backlog in `docs/codex-project-context.md`. The owner has
deferred implementation; no icon task may begin until a new explicit request.
No icon endpoint, server-owned `faviconUrl`, storage, downloader or sync job is
implemented by this decision.

## Documentation cleanup (2026-09-01)

The active `docs/` root now contains only current context, architecture, active
roadmaps/runbooks, release documentation and the historical status/task logs.
Superseded MVP/RM-004/shared-roadmap proposal artifacts were removed; historical
reports, diagnostics and explanatory diagrams were moved to
`docs/archive/2026-08/` with an archive README. Remaining links were updated.
No code, API, migration, deployment, staging data or client behaviour changed.

## RM-011 durable device-secret sessions (implemented locally, 2026-08-30)

Native pairing is now a durable device binding rather than a refresh-token family. Pairing returns
one 256-bit opaque `device_secret`; PostgreSQL stores only its hash. `POST /api/v1/auth/device-session`
accepts the device UUID and secret, retires the previous short-lived access session, and returns a
new 15-minute access token. Only a revoked, unknown, or deleted-account credential returns
`401 device_credential_invalid`; transient store failures return `503` and never revoke a device.
The old refresh and native-logout routes are absent. Migration `0017` drops refresh-token state and
resets existing native device/session rows, so staging clients pair once under the new model.
Verified locally: `cargo fmt --check`, strict all-target/all-feature Clippy, and `cargo test`
passed (103 unit tests; PostgreSQL and live-credential suites remain opt-in/ignored).
Staging deployment completed through OPS-001-D as commit `7916cee`; the remote worker reported
`status=succeeded` and public readiness passed. The first rollout of `74589c7` exposed a migration
ordering error before readiness; `7916cee` corrects it by dropping the dependent refresh table
before removing sessions.

## RM-011 — fresh-passkey pairing approval repair (verified locally, 2026-08-30)

The account-centre availability regression reported during the physical flow is traced to literal
backslashes emitted in six multiline PostgreSQL browser-session/device queries. PostgreSQL rejected
them with SQLSTATE `42601`, while the HTTP boundary correctly exposed only the safe
`auth_unavailable` response. The query continuations now emit whitespace instead; the existing
disposable PostgreSQL browser-account ownership regression passes after the fix. Staging deployment
completed through OPS-001-D as commit `c36e652`; the remote worker reported `status=succeeded`
and public readiness returned `200`. Renewed physical pairing remains pending.

The live browser evidence identified a second Web state defect: a restored browser cookie was shown
as ready to approve a pairing even though the server correctly requires a passkey assertion no
older than two minutes. The server returned `409 pairing_not_approvable`, which the UI rendered as
an expired/used request. The Web client now treats a restored cookie as account context only and
requires an explicit fresh passkey before it renders the approval action. It retains terminal,
explicitly authenticated, and in-flight approval states against late session restoration.

Verified locally: Web regression tests 11/11, typecheck/lint/build, `cargo fmt --check`, strict
all-target/all-feature Clippy, and `cargo test` (103 tests; the existing disposable PostgreSQL and
credential/live tests remain intentionally ignored) passed. Commit `82382b1` was deployed through
OPS-001-D; the detached worker reported `status=succeeded`, public readiness returned `200`, and
the published bundle contains the fresh-passkey guard and reauthentication control. Renewed
physical completion remains pending; no new E2E success is claimed by this entry.

The pairing page also now explains the distinct recovery boundary when a browser cookie names an
account but its passkey was deleted: the cookie cannot approve a new device, the deleted key cannot
be restored, and the user may create a separate Rock account for the current pairing. It neither
alters nor merges the original account.

Commit `a247ffc` was verified with the same 11/11 Web regressions, typecheck/lint/build, Rust
formatting, strict Clippy, and 103 Rust tests. OPS-001-D deployed it with `status=succeeded`;
public readiness returned `200` and the published bundle contains the distinct-account recovery
control. A user-held passkey ceremony is still required for a new account, so no completion E2E is
claimed by this verification.

## RM-011 — live E2E regression found; web race fixed locally (2026-08-30)

The first permitted disposable staging attempt exposed a real regression: an initial browser-session
request could complete after pairing approval and overwrite the `approved` screen with the pending
confirmation screen. `web/src/app.tsx` now preserves `approved` against that late response, with a
new regression assertion. Commit `82521f7` was deployed through OPS-001-D; the detached worker
reported `status=succeeded`, and public readiness returned `200`. Web `pnpm test` passes 11/11 and
`pnpm build` passes locally.

The live E2E is **not passed**: the browser account centre also showed its recoverable unavailable
state, and neither native client has yet produced verified persisted-session and device-list
evidence. The investigation is continuing without collecting account, session, credential, proof,
QR, or device identifiers. The correct public release certificate SHA-256 is
`92:E7:BE:49:13:A9:4A:4B:50:E3:75:87:BA:BA:13:F3:60:D4:94:7C:48:30:CD:FD:E1:04:02:13:E6:34:25:39`.

On 2026-08-30, staging containers, PostgreSQL readiness and all account migrations were verified
healthy, and anonymous probes through Caddy returned the expected `401 authentication_required`
for both browser account endpoints. A clean disposable Android emulator running the official
RockMobile release created a pairing request and reached its confirmation state without an
availability error. RockMobile `0.1.3`/`versionCode=4` now removes stale endpoint overrides and
reports its actual build version; its signed APK was verified against the public App Link
fingerprint. RockCast release started locally and its 93 tests passed. A passkey-approved native
completion and device list still need an available authenticator; no E2E pass is claimed.

## RM-011 — final integration (staging deploy complete; E2E blocked, 2026-08-29)

RockServer commit `e171096e55ce1b5912fb76615c584775313a8fb9` now publishes the Android
Digital Asset Links statement at `/.well-known/assetlinks.json`. The asset has one target only:
`com.rockmobile`, relation `delegate_permission/common.handle_all_urls`, and the SHA-256
fingerprint `92:E7:BE:49:13:A9:4A:4B:50:E3:75:87:BA:BA:13:F3:60:D4:94:7C:48:30:CD:FD:E1:04:02:13:E6:34:25:39`.
It was obtained by verifying the authorized local signed release APK with `apksigner`; no private
signing material was read or recorded. Vite copies this checked-in public asset into `web/dist`,
and the existing Caddy file server owns its deployment.

The documented `deploy/ops-001-d.ps1` workflow completed for that immutable commit. Its detached
remote worker reported `status=succeeded`; unauthenticated public checks then returned `200` for
`/health/ready` and `200 application/json` for the exact assetlinks target above. No destructive DB
operation, push, account/device/session mutation, QR payload, credential or proof inspection was
performed. The source contract remains `?code=<code>#secret=<proof>`; the web client immediately
scrubs a fragment or permitted legacy query secret, and legacy query support ends
2026-09-29T00:00:00Z. RockMobile accepts only the no-query/no-fragment HTTPS App Link
`/return/rockmobile`.

Current source identities are RockServer `e171096`, RockMobile `3b0c47e` (version `0.1.1`,
`versionCode=2`) and RockCast `00f6d1e` (crate `0.1.0`). Completion compatibility is the current
unversioned `202 pairing_pending` contract; no `pairing_protocol_version` was found. Static source
and regression evidence cover secret scrubbing/no browser console output, exact client handoff
shape, one-prefix presentation and narrow Android return handling. The fresh server checks passed:
web `pnpm test` (10/10) and `pnpm build`; `cargo fmt --check`; strict all-target/all-feature
Clippy; and `cargo test` (103 library tests; disposable PostgreSQL and credential/live tests remain
intentionally ignored).

Disposable staging E2E was not run: this host has neither `adb`/a connected Android device nor a
running RockCast process. Passkey, physical-device, QR-camera, installed-build and browser-return
outcomes therefore remain unverified; no security boundary was bypassed. The integration audit also
found one user-owned dirty detached RockMobile worktree (its `AndroidManifest.xml` and
`build.gradle.kts`) and a stale Wave 2 RESULT implementation hash (`a1d7acb` is not an ancestor of
RockMobile master; the current equivalent master change is `98b7e09`). Those items were preserved,
not changed. Full evidence and all RM-011 commit/report references are in `RM-011-FINAL-RESULT.md`.

## RM-011-09 — Wave 9 A4 secure pairing handoff (local, 2026-08-29)

The web pairing handoff now takes the approval secret from `#secret` while retaining the short
code in `?code`. It parses that fragment only in memory and replaces the current history entry
immediately with a URL that has no fragment or `secret` query parameter, before pairing lookup or
other effects run. The parsed handoff is retained only in the first render's memory, so later
rerenders cannot recover it from the cleaned URL. The former query-secret shape is accepted only
until 2026-09-29T00:00:00Z and
is removed from the address bar in the same way. The secret is not rendered, logged, persisted or
sent in a navigation/referrer; approval continues to submit it only in the existing same-origin
request body.

No API/OpenAPI, server lifecycle, deployment, staging data or account/device state changed. The
repository has no `assetlinks.json`/`.well-known` asset: production Caddy serves only the web build
from `/srv`. Therefore production Android App Link verification remains an external release
blocker: the operator must publish the domain-owned `/.well-known/assetlinks.json` with package
`com.rockmobile` and the SHA-256 certificate fingerprint of the private release signer. No such
signer fingerprint was read; `keystore.properties` is deliberately untracked.

Verified locally: web `pnpm test` (10/10) and `pnpm build`; `cargo fmt --check`; strict
`cargo clippy --all-targets --all-features -- -D warnings`; and `cargo test` (103 library tests,
with six disposable PostgreSQL and six credential/live tests intentionally ignored). No push,
deploy, staging mutation, browser ceremony, account/device operation or production App Link claim
was made.

## RM-011-08 — authenticated web cabinet UX (local, 2026-08-29)

RM-011 web A8–A12 is complete locally. The existing Preact cabinet now has exclusive loading,
anonymous, authenticated, browser-session-expired, and service-unavailable views, so it does not
flash anonymous content while session recovery is pending and removes stale device data after a
confirmed authentication failure. A retry remains available for service failures.

The authenticated cabinet identifies the browser session separately from native RockMobile and
RockCast devices; shows the current `N из 10` count, distinct empty and limit guidance, human
readable activity, rename/revoke confirmations, account-data refresh and inline success. Device
and logout operations have independent busy states. Device display names receive at most one
product prefix, and the UI renders no device/user/session identifiers, tokens, or proofs.

Pairing success can open this cabinet in the same Preact instance and marks the matching card
`Только что подключено` only in memory. It neither persists the marker nor re-enables approval.
The layout retains the existing dependency-free Preact/CSS approach, adds visible keyboard focus,
semantic alert/status messaging, labelled phrase/code text, and mobile full-width actions.

Local verification passed: `cd web && pnpm test` (9/9), `cd web && pnpm build`, `cargo fmt
--check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` (103
library tests plus all available target suites). Six disposable PostgreSQL, four billable Yandex
LLM, one SpeechKit, and one ONNX live test remain intentionally ignored. No staging, deploy,
push, account/device operation, API/OpenAPI, A4 URL-contract, RockMobile, or RockCast change was
performed.

## RM-011-07 — anonymous landing and separate registration (local, 2026-08-29)

RM-011 web A6+A7 is complete locally. Anonymous `/` now makes the existing-account passkey
sign-in primary and separate Rock-account registration secondary, with a short explanation of the
difference and no manual pairing input. The existing Preact root uses `location.pathname` and
`location.search` for `/register` and pairing-context return; no router, UI, or state-machine
dependency was added.

Registration has a dedicated labelled form, explicit default-name selection, click-only WebAuthn
ceremony, disabled busy controls, and a ref guard against double submit. Cancelling a passkey
keeps the typed name and shows recovery text without creating an account. Verified pairing-context
registration returns only to that pairing confirmation; standalone `/register` shows signed-in
success and leads to the account centre. Pairing URL/proof handling and the A4 contract were not
changed.

Local verification passed: web regression tests (11/11), typecheck/lint and Vite production build;
`cargo fmt --check`; strict `cargo clippy --all-targets --all-features -- -D warnings`; `cargo test`
(103 library tests and all available target suites). Six disposable PostgreSQL and six live external
tests remained intentionally ignored. `git diff --check` passed. No staging access, deployment,
push, account/device data operation, OpenAPI/server change, RockMobile, or RockCast change was
performed. Implementation commit: `d26fde0c170fd1db5524d3fcf8929d8de4441d40`.

## RM-011-G7 — cross-repository account/pairing E2E verification (2026-08-28)

The current RockServer, RockCast, and RockMobile checkouts were reviewed at their recorded
`master` revisions. Server G1/G2, browser pairing context, RockCast G4, and RockMobile G5 expose
the intended passkey-only, named-device flow without normal UUID or manual bearer-token entry.
RockServer now distinguishes pending pairing (`202`) from invalid (`401`), device-limit (`409`),
and expired/consumed/revoked (`410`) completion states. New-account registration creates no user
until a successful passkey assertion and commits challenge, account, passkey, and browser session
atomically. Both native clients cancel pending pairing on UI dismissal and no longer retry terminal
responses.

Local verification passes for RockServer formatting, strict Clippy, all-target/all-feature tests,
OpenAPI contract tests, web typecheck/regression/build, RockCast formatting/check/unit tests/strict
Clippy, and RockMobile unit tests/lint/debug assemble. Six disposable PostgreSQL account/pairing
tests remain ignored without `TEST_DATABASE_URL`.

RM-011-G7 is not accepted yet: real passkey/WebAuthn, Windows GUI, physical Android, staging, and
live account/device-centre checks were intentionally not run. The remaining work is the separately
authorized disposable-DB and physical-device smoke checklist in
`docs/rm-011-g7-e2e-verification.md`.

The deploy hardening follow-up preserves the requested on-VPS backup retention behavior: after a
new dump is copied and checksummed, older `rockserver-*.dump` files are removed while the new dump
is retained; any earlier failure leaves the previous dump untouched. The launcher also records the
portable image config ID from the exact saved archive, and the remote wrapper retains compatibility
with the former deploy argument shape. The deploy-script suite passes locally. Commits `392d8b4`
and `26906ef` reached `origin/master`; OPS-001-D reported `status=succeeded` and readiness passed
for image `sha256:bf80ed529b0a7c1ffc14c2333730851fdaddfadf401a90a1c03a6052e190cd3f`.

Follow-up verification found that the previous rollout did not activate the uploaded root-side
operator script, so staging retained older backup files. Commit `27beb6c` now validates and installs
the bundle operator script after acquiring the deploy lock and before starting the detached worker.
OPS-001-D local tests pass; the fix was deployed successfully and staging now has exactly one
`rockserver-*.dump` rollback backup.

## RM-011-G6 — preview-first staging account cleanup (local, 2026-08-28)

The staging-only `account_cleanup` operator binary and the root-scoped remote wrapper are
implemented. Preview is the default and enumerates account, passkey, identity, device, native
session, refresh-token, browser-session, pairing, WebAuthn-challenge, and safe audit dependencies
without names, credential material, hashes, tokens, or arbitrary audit details. Apply accepts one
exact UUID and action-specific confirmation phrase; account deactivation retains the tombstone and
revokes every account-owned access dependency, device revoke cascades native sessions and refresh
tokens, credential revoke retains the last active passkey, and active admin identities protect an
account. No account ownership is inferred from display names or age, and browser/Google Password
Manager passkeys remain a manual owner action. The account center and read-only admin preview now
state this boundary explicitly.

Local verification passed: `cargo fmt --check`, strict all-target/all-feature Clippy, and
`cargo test --all-targets --all-features --jobs 1` (103 library tests, 4 cleanup CLI tests, 6
deployment/security tests, 2 OpenAPI tests, 9 search API tests, 5 voice-command tests, and 1
voice-stream test passed; 6 disposable PostgreSQL, 1 ONNX, 4 billable Yandex LLM, and 1
SpeechKit integration tests remain ignored). Web `typecheck`, `lint`, `test` (5 tests), and
`build` also passed, as did `git diff --check`. This historical local verification preceded the
later deploy commits; it did not perform staging cleanup or production operation.

## SECURITY-001 — Rust TLS dependency remediation (deployed, 2026-08-28)

GitHub Dependabot reported one high and two low advisories for `rustls-webpki 0.101.7`,
reachable through `yandex-cloud 2025.4.14 → tonic 0.9`. The published Yandex crate has no
compatible release that removes this chain, so the unused parts of its generated SpeechKit API
were not vendored. RockServer now owns a small, checked-in SpeechKit v3 protocol boundary for
the existing bidirectional `Recognizer/RecognizeStreaming` RPC and uses `tonic 0.14.6`,
`tonic-prost 0.14.6`, and `rustls 0.23.43` with native roots and ring TLS support.

The streaming endpoint, API-key metadata, PCM16 mono configuration, explicit EOU event, partial
and final transcript handling, endpoint validation, and all HTTP/security behavior are unchanged.
Wire-tag regression tests cover the SpeechKit audio request and partial response. `cargo tree`
contains no `rustls-webpki 0.101.7`, `tonic 0.9`, or `yandex-cloud`; the remaining
`rustls-webpki` is `0.103.14` through the maintained `rustls 0.23` graph. Local `cargo fmt
--check`, strict all-target/all-feature Clippy, locked compilation, full all-target/all-feature
tests (102 passed; five disposable PostgreSQL, four billable Yandex LLM, one SpeechKit, and one
ONNX test remain explicitly ignored) and `git diff --check` passed. Commit
`266b9740ae2f0489952f46a15e80a18791d09a7e` was pushed to `origin/master` and deployed through
the OPS-001-D rollout. The remote worker reported `status=succeeded`; the immutable server image
`sha256:a3a9fcad59fd6ef464261d29dd5409aa411f3ee7e9add5c65689078d8adddd5b` passed the public
readiness gate.

## REFACTOR-001 — HTTP transport module extraction (deployed, 2026-08-28)

The behavior-preserving HTTP extraction is complete for the first slice. The former 3,704-line
`src/http/endpoints.rs` is now a 392-line composition root. Route handlers and their local
transport types live in `auth.rs`, `account.rs`, `pairing.rs`, `catalog.rs`, `search.rs`, and
`voice.rs`; shared request/response and trust-boundary helpers live in `transport.rs`, admission
state remains in `state.rs`, and liveness/admin behavior lives in `health.rs`.

All existing routes, OpenAPI files, migrations, serialization, authentication, CSRF, proxy trust,
pairing ownership, audit classifications, rate limits, and voice limits are unchanged. Security
and DTO regressions now sit beside their transport boundaries. Verified locally with formatting,
strict Clippy, full Rust tests (100 passed; five disposable PostgreSQL tests remain opt-in without
`TEST_DATABASE_URL`), OpenAPI contract tests, and `git diff --check`. No web files were changed.

Commit `2afcae0` was pushed to `origin/master` and deployed through the OPS-001-D staging
rollout. The immutable server image was accepted by the remote worker and the public readiness
gate passed.

The next reasonable extractions are `src/persistence/account_postgres.rs` (1,150 lines),
`src/search/mod.rs` (1,103 lines), and the PostgreSQL integration test module (1,184 lines); they
are intentionally left for separate, independently verifiable tasks.

## HTTP transport maintainability (2026-08-28)

Added the always-applied project rule `.cursor/rules/http-module-boundaries.mdc`: new HTTP work
must enter a domain transport module, keep router composition thin, and include a post-change
review for misplaced responsibilities and dead code. The existing `src/http/endpoints.rs` remains
a legacy mixed transport module and needs a dedicated, behavior-preserving extraction of account,
pairing, catalog, and voice domains before further broad endpoint work.

## RM-011-G3 — browser account and device centre (local, 2026-08-28)

The authenticated first-party browser view now presents one named Rock account and its active
RockCast/RockMobile devices without rendering UUIDs, credentials, tokens, or audit data. It shows
the human device name/type, connection time, most recent activity when available, an aggregate
active/inactive native-session status, and the 10-device limit with an explanation for freeing a
slot. Anonymous landing remains a sign-in/pairing entry point rather than an account centre.

`GET /api/v1/browser/account` is cookie/proxy-bound and returns only the safe browser projection.
Rename, revoke, and browser logout use separate first-party trusted-proxy, Origin and CSRF checks;
the server derives ownership from the cookie, writes only safe audit classifications, and owner
checks every target device. Browser logout revokes only its cookie session. Device revoke revokes
the target's native sessions/refresh tokens and explicitly cannot terminate the current browser
session. Existing native refresh and revoke semantics are unchanged.

Verified locally: `cargo fmt --check`, strict all-target/all-feature Clippy, and `cargo test`
(100 tests passed; five disposable PostgreSQL tests stayed opt-in without `TEST_DATABASE_URL`).
The checked-in web dependencies also passed TypeScript typecheck/lint, Vite production build, and
five deterministic UX regressions. Remaining acceptance is the requested staging/physical-phone
smoke test; no staging deployment, account creation, credential ceremony, commit, or push was run.

## RM-011-G2 — browser account and pairing UX (deployed to staging, 2026-08-28)

The ordinary page is now a safe account landing page: it states whether the browser is signed in,
offers username-less passkey sign-in when anonymous, and has no general pairing-code or device
flow. A secure link carrying the existing opaque code and approval secret opens only that pending
request. It displays the human device name/product, verification phrase, short code and expiry;
it never renders request IDs, account UUIDs, credential IDs or native tokens.

Anonymous pairing makes the two choices explicit: sign in with an existing passkey, or create a
new Rock account with an unambiguous warning. The current URL remains unchanged through both
ceremonies, so the original request survives login/registration and reloads. An authenticated
browser sees the exact confirmation question for its account, with connect and cancel actions.
`POST /api/v1/auth/browser-session` rotates a tab-local CSRF value for a live cookie session; it is
first-party/proxy-bound, no-store, returns only the display name and CSRF value, and lets the
specific pairing screen recover safely after reload without browser token storage.

User-facing statuses cover missing key, cancelled prompt, expired/already-completed request,
already-connected device, and server unavailability without HTTP details. Existing approval owner
derivation, CSRF/cookie, RP/origin, trusted Caddy proxy, and native-token boundaries are unchanged.
Local checks passed: Rust format, strict all-target/all-feature Clippy, `cargo test` (99 regular
tests; four disposable PostgreSQL tests remain ignored without `TEST_DATABASE_URL`), web source
regressions, typecheck/lint and production build. A clean browser automation session confirmed no
UUID/code field on the landing page, then used a local deterministic API harness (no account,
credential or staging request) to verify both the anonymous target-device screen and the signed-in
named account confirmation. Staging deploy of `efc405a` completed through the standard detached
worker with readiness passed; a fresh read-only browser session shows the new anonymous landing
without a UUID or general pairing-code field.

## RM-011-F P0 blocker fix — username-less discoverable passkey login (deployed, 2026-08-27)

The browser login flow now starts WebAuthn authentication without an account UUID and sends an
empty `allowCredentials` list, so the browser/OS can offer a saved discoverable passkey for the
fixed `alex.vault57.ru` RP ID. The server requires the assertion's `userHandle`, decodes it as the
16-byte account UUID used during registration, checks any legacy challenge owner binding, and
loads the credential only within that derived owner. The client-supplied `user_id` field is no
longer accepted by authentication verify, and no account identifier is rendered by the UI.

The existing registration, Secure/HttpOnly/SameSite browser cookie, CSRF, trusted-Caddy proxy,
WebAuthn origin/RP checks, rate limits, audit/device policy, and pairing completion contract are
unchanged. Native tokens remain outside the browser flow. Missing/invalid handles, unknown or
cross-account credentials, and invalid assertions receive the same neutral rejection; the UI
reports a missing-or-cancelled passkey, user cancellation where the browser distinguishes it, or
a generic server error without exposing internal details.

Local verification passed: `cargo fmt --check`, strict all-target/all-feature Clippy, `cargo test`
(97 regular tests; four disposable-PostgreSQL tests remain ignored), and web `typecheck`, `lint`,
and production `build`. The standard deploy completed successfully for commit
`7b4f306635e95297ac3cd8b2d99063500d90bc0f`; the deploy worker reported image
`sha256:531f1d5051260a3e008f36c96c2dfd3ce84bcc8158d8ccc5c7d09fa7f7f63de8`, two Yandex keys,
and `readiness=passed`. A read-only staging browser inspection shows no UUID field and the
discoverable-login buttons; no staging account was created and no passkey assertion was made.
The remaining acceptance item is a manual physical-device passkey smoke test.

## RM-011-F — staging security acceptance (in progress, 2026-08-27)

Local acceptance has verified the RockServer, RockCast, and RockMobile security boundaries and
their relevant test/build checks. During review, the QR approval URI was found to be protected by
the weaker Caddy `Referrer-Policy: same-origin` header. Both Caddy configurations now use
`no-referrer`, preventing the short-lived approval secret in the QR URI from being sent as a
same-origin request referrer; `tests/deploy_security.rs` locks this down and both configurations
validate in Caddy 2.10 with placeholder-only environment values.

The approved staging deploy script refuses to build from this intentionally uncommitted fix, so
deployment of the secure configuration is pending an approved immutable commit. Safe staging
checks on 2026-08-27 returned HTTPS readiness `200` and refused direct TCP port `3000`, but `/`
and the two negative RM-011 route probes returned `404`; the live site therefore predates the
RM-011 auth router and could not be accepted as this release before the corrected immutable
commit was deployed.

The first immutable RM-011-F deploy attempt uploaded its verified server image and Caddyfile but
stopped before backup/migration because the protected VPS `release.env` was missing the required
Caddy-to-server proof variable. Bootstrap now creates that root-only random value just as it
already does for the database password and legacy API credential; it is neither printed nor copied
through the desktop environment. A second bootstrap is required to install that operator-script
fix and provision the value before retrying deploy.

The next deploy diagnosis found that the existing VPS Caddy container was the upstream base image,
while the script neither transferred the built web bundle nor supplied the required immutable
`ROCKSERVER_CADDY_IMAGE`. The rollout now builds, labels, checksums, transfers, and verifies a
Caddy image tagged with the same source commit as RockServer. Bootstrap must install this updated
root-side deploy script before the final retry.

The first clean Caddy image build also exposed an unfinished pnpm allowlist value for `esbuild`.
It is now explicitly `true`, allowing only that already locked build dependency in the container;
the lockfile and dependency set are unchanged.

The Caddy Docker build also now sets `CI=true` only for its pnpm build command, so its clean,
non-interactive image build cannot wait for a modules-directory prompt after source copy.

Post-deploy probing found that Caddy's SPA `try_files` rewrite was taking precedence over the
API matcher, returning the static page for `/health/*` and `/api/v1/*`. Both Caddyfiles now use an
exclusive API `handle` before the static fallback; the regression test requires that order.

Final staging deployment `f960e323a2b9e06e0281bf144bb368dc244e54c9` succeeded through its
catalog and readiness gates. HTTPS `/health/ready` returns JSON `200`; the public Caddy response
sets CSP, `Referrer-Policy: no-referrer`, `nosniff`, `DENY`, and Permissions-Policy headers; and
direct public TCP port `3000` is unreachable. Browser passkey options without first-party Origin
return `403`; malformed native completion returns `422`. One disposable staging pairing request
returned `201` with the expected in-memory-only proof shape, while completion carrying a forged
`user_id` was rejected with `422`. RM-011-F is now blocked only on physical phone passkey/Keystore
evidence; no secret, pairing proof, code, URI, ID, or protected log was printed.

## RM-011-B2 — browser/pairing persistence implementation (2026-08-26)

Владелец разблокировал проектирование и реализацию `RM-011-B2`, приняв рекомендуемые значения:
WebAuthn RP ID и first-party origin — `alex.vault57.ru`; синхронизированные passkey разрешены;
автоматического восстановления после потери всех passkey нет; максимум 10 устройств на аккаунт;
audit retention — 90 дней. Также приняты рекомендованные сроки access/refresh/browser/pairing
сессий, лимиты короткого кода, несколько passkey на аккаунт и clone/sign-count policy.
Единственный trusted proxy — Caddy; прямые подключения fail-closed; состояние rate limits — в
PostgreSQL.

Реализованы migration `0013`, browser sessions, pairing requests, одноразовые WebAuthn challenges,
атомарные PostgreSQL rate-limit buckets, passkey sign-count advancement и транзакционное
approve/complete pairing с лимитом 10 устройств. Добавлены нейтральные WebAuthn context/sign-count
проверки и детерминированные unit/integration tests. Полный cryptographic WebAuthn verifier и HTTP
routes остаются частью RM-011-C; B2 не меняет публичный runtime API.

Проверка: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`,
`cargo test` (88 unit/library tests и обычные integration suites) и отдельный disposable
PostgreSQL B2 integration test прошли. Исходный compose PostgreSQL был остановлен после проверки;
его persistent volume не изменялся.

## RM-011-B — approved persistence subset (2026-08-26)

На момент выполнения B1 были реализованы только persistence boundaries, не выбирающие policy: a
passkey-only user schema, reserved but unused account-identity boundary, owner-scoped devices,
hashed native access/refresh-token records, atomic refresh rotation/replay family revocation, and
safe-classification audit events. Raw credentials, passwords, email/phone identities,
cryptographic WebAuthn verification, HTTP routes и client UI оставались вне B1; browser/pairing
и rate-limit persistence добавлены последующей B2. Migration `0012_add_account_session_persistence.sql` contains no plaintext
secret columns; the Rust store accepts only opaque fixed-size secret hashes.

Deterministic unit coverage verifies hash-debug redaction and the audit vocabulary. An opt-in
PostgreSQL integration test covers duplicate users, ownership isolation, refresh rotate/replay,
and account deletion revocation when `TEST_DATABASE_URL` names a disposable database. Its live run
remains pending that explicitly provided database; B2 has its own disposable PostgreSQL verification.

## RM-011-A — account/device contract and threat model (2026-08-26)

The approval-only design record is archived at
`docs/archive/2026-08/rm-011-a-auth-device-contract.md`. It defined passkey/WebAuthn mobile-browser approval of a
desktop QR/short-code pairing request, opaque short-lived access bearer and rotating refresh-token
families, account deletion, and owner-scoped device list/revoke. Email, password, SMS and required
RockMobile installation are deliberately absent.
MVP-001 anonymous `/v1` endpoints remain separate: no shared token, credential or changed behavior
is proposed for them. The current runtime `api/openapi.yaml`, Rust code, database migrations,
clients, deployment, secrets and external services were not changed.

The entry records owner confirmation of MVP-001 and RM-007-D as supplied task context, and records
that OPS-001 staging exists; it does not overwrite the historical RM-007-D technical evidence.
RM-011-A contract/threat model was **approved by the owner on 2026-08-26**. The owner subsequently
selected the RM-011-B2 values recorded above. Trusted-proxy CIDRs, deployment wiring and the live
PostgreSQL test environment remain operational prerequisites and must be configured fail-closed;
RM-011-C must wait for B2 review and runtime OpenAPI reconciliation.

The proposal separately records phone-first browser registration: a passkey may create an account
before any desktop/device exists. It reserves an additive `AccountIdentity` boundary so a later
explicit login page or optional verified email/phone/password method can attach to the same user
without changing user/device/session ownership; none of those methods is currently proposed.

## MVP-001-A — public API contract and abuse model (2026-08-26)

The original approval-only MVP-001 proposal documents were removed from active documentation
during the 2026-09-01 cleanup. They specified the exact five-endpoint anonymous `/v1` allowlist for bounded catalog,
search and voice flows; account, device, sync, admin, operations, health and legacy routes remain
protected or infrastructure-only. The proposal explicitly bans shared Bearer tokens and client
secrets for public users, and fixes draft rate/audio/session/concurrency limits, error semantics,
aggregate metrics and redacted logging. Existing `api/openapi.yaml`, router/runtime behavior,
RockCast and RockMobile were not changed; current protected routes remain protected until the
separately reviewed MVP-001-B implementation.

Владелец одобрил proposal 2026-08-26: в MVP входят paged public catalog, text и streaming voice;
draft quotas являются стартовыми и требуют отдельного review для увеличения. До публичного rollout
proxy CIDRs, rate-limit store и retention keyed-IP hashes должны быть заданы в deployment
configuration; в implementation до этого действует fail-closed direct-peer policy. Existing
`/api/v1` aliases остаются protected. MVP-001-B разрешена к реализации в утверждённых границах.
Local checks are recorded in `docs/tasks.md`.

## Station icons — шаг 0: контракт (2026-08-26)

Документационный шаг 0 завершён в `docs/roadmap/station-icons.md`. В нём явно как
**планируемое**, а не текущее поведение, зафиксированы RockServer-first URL
`GET /api/v1/stations/{id}/icon`, nullable `faviconUrl`, внутренний `source_url`, приоритет
источников, формат/лимиты, `200`/`304`/`404`, cache policy и rollout/rollback. Проверка текущего
`api/openapi.yaml` подтвердила, что endpoint и поле ещё не входят в действующий HTTP-контракт.
Маршруты, Rust-код, SQL migrations, OpenAPI и service diagram не менялись; текущий сервис не
получил выдачу или загрузку station icons.
Проверки документации и `git diff --check` (включая no-index check нового roadmap-файла) прошли.

## OPS-001-D automated VPS bootstrap and staging rollout (2026-08-25)

`deploy/ops-001-d.ps1` now provides a registry-free owner-facing bootstrap and staging launcher.
The ignored inventory contains only SSH user/host/domain; no password field exists. First access is
an explicit OpenSSH password prompt used only to install an ignored generated key, and bootstrap
allocates a TTY for a possible one-time interactive `sudo` prompt. It installs a command-scoped
non-interactive deploy rule; normal updates use `sudo -n` and fail with a repair instruction when
that privilege is unavailable.

One subsequent `-Action deploy` command requires a clean worktree, resolves current `HEAD`, builds
`rockserver:sha-<full SHA>` locally, verifies its OCI revision label and immutable image ID, transfers
a checksummed `docker save` artifact, and revalidates ID/label after remote `docker load`. Staging
does not require GitHub, GHCR, another registry, remote Git pull, or mutable `latest`. Protected
runtime env updates are newline-correct and preserve generated DB/API secrets; only the four
documented Yandex names can transfer from ignored root `.env`. Backup precedes the importer, whose
embedded migrations and checksum-pinned idempotent full-catalog activation precede HTTPS readiness.
ONNX staging assets are fetched automatically from the committed checksum-pinned lock; focused local tests
and dry-run, production Compose rendering, PowerShell parsing, Rust fmt/strict Clippy/full tests,
and diff checks passed. The final all-features Docker build downloaded dependencies and reached Rust
compilation but was stopped at the owner's request before completion; it is not recorded as passed.
No VPS, DNS, registry, credential, ONNX download, or public readiness operation was run.

## RM-007 local personal-data contract

### RM-007-A common model and station-ID migration (2026-08-25)

The proposed cross-client contract is archived in
[`archive/2026-08/rm-007-a-local-personal-data-contract.md`](archive/2026-08/rm-007-a-local-personal-data-contract.md). It defines
versioned local `LocalProfile`, `Favourite`, and `PlaybackHistoryEntry` shapes; local-only privacy,
dedupe/order/retention, safe rollback, and RM-004-compatible identity lifecycle rules. It specifies
automatic resolution only for verified canonical IDs, reviewed legacy mappings, and `merged`
tombstones; `split`, removed, and unknown references remain local unresolved records. The document
does not claim existing favourites/history: verified sources show only RockMobile unavailable-voice
ID migration and RockCast's catalog/legacy adapters. No code, database, API/OpenAPI, catalog, sync,
or authentication behavior changed. Human approval remains required for the explicitly listed
ordering/limits, split UX, RockCast legacy mapping, lifecycle artifact, and future-sync decisions.

## RM-004 shared catalog

### RM-004-I cutover and legacy cleanup (2026-08-25)

RM-004-I designates RockCatalog `2026.08.2` as the approved immutable curated baseline:
SHA-256 `3fa20dca94fc059bd433a47b9fba9bb6d5e5e1aa2957a5ffb58b2a7b20b1d74d`. RockServer, RockCast,
and RockMobile pin the same JSON release; RockMobile additionally pins the separate extended
SQLite `2026.08.2-mobile.1` (schema 1, 16,825 stations, SHA-256
`ad469d405f177d7e476cf9b3d9985497d0e2c6132ac0f3ce14485f4eab402073`). RockCatalog is the only
baseline authoring source. `release_sync.py` is the only supported consumer-update route; ordinary
builds/startup neither copy nor fetch catalog data. Rollback selects retained immutable artifacts
through the same offline sync/verify workflow.

RockCast's TXT adapter remains the sole cutover legacy exception: owner RockCast maintainers,
reason existing offline user overrides, removal date 2026-10-31. RockMobile has no TXT path. The
service diagram reflects the verified authoring/release/baseline/extended flow. Offline release
tool tests (12/12), `release_sync.py verify` for all consumers, RockServer fmt/Clippy/full tests,
RockCast fmt/Clippy/full tests, and a loopback RockServer readiness smoke passed on 2026-08-25.
RockMobile Gradle checks remain unrun because this environment cannot read the configured Android
API-36 SDK package metadata and its SDK licenses are unaccepted; no SDK download or license change
was performed. Device, stream-playback, live provider, and live PostgreSQL checks remain outside
this offline cutover verification. The RM-004-I acceptance gate is therefore not fully passed:
Android offline-client execution remains an environment handoff item.

### RM-004-H High-issue remediation (2026-08-25)

RockServer now preserves canonical `tombstones` through preflight, activation, PostgreSQL
persistence, and internal lifecycle lookup. `removed` records have no successor, `merged` records
may resolve automatically to their sole replacement, and `split` records remain explicitly
ambiguous so no caller can silently move user state. Migration `0011_add_catalog_tombstones.sql`
stores the active `rockcatalog` lifecycle view separately from soft-retired station rows. Shared
catalog activation replaces that view, provider-scoped retires missing RockCatalog records, and
commits both changes with the import run; reimporting a release is idempotent and reactivating a
previous release removes its newer lifecycle view. Radio Browser rows remain outside these writes.
The existing public HTTP/OpenAPI response remains unchanged.

Pinned catalog failure is now fail-closed. The production in-memory path returns a preflight error
for missing, malformed, checksum-invalid, schema-invalid, or semantically invalid pins; startup
does not select the old six-station fixture. PostgreSQL preflights the immutable catalog before
activation, so such a failure leaves the prior successfully activated database snapshot untouched
and causes startup/readiness to fail when no active snapshot exists. The compact fixture is compiled
only for isolated Rust unit tests and has no production selection path. This behavior is offline and
does not fetch a replacement catalog.

RM-004-G is complete at its release-and-synchronization acceptance gate. The local immutable
baseline release layout is `C:\repos\rockcast-station-catalog\release\2026.08.2`, containing
canonical JSON, schema, SHA-256 manifest, release metadata, and changelog. The explicit offline
sync/verify tool now updates RockServer, RockMobile, and RockCast only after checksum and
schema/version validation; ordinary builds and startup remain download-free. All three consumer
snapshots verified against baseline `2026.08.2` SHA-256
`3fa20dca94fc059bd433a47b9fba9bb6d5e5e1aa2957a5ffb58b2a7b20b1d74d`. RockMobile additionally
validated its independent SQLite package `2026.08.2-mobile.1`, schema 1, count 16,825, SHA-256
`ad469d405f177d7e476cf9b3d9985497d0e2c6132ac0f3ce14485f4eab402073`. RM-004-H/I have not started.

RM-004-B and RM-004-C have passed their acceptance gates in the separate local repository
`C:\repos\rockcast-station-catalog`. The approved 41-station release candidate is version
`2026.08.2`, with SHA-256 `3fa20dca94fc059bd433a47b9fba9bb6d5e5e1aa2957a5ffb58b2a7b20b1d74d`.
RockServer now vendors that immutable artifact and schema, validates it before use, selects it as
the in-memory fallback, and activates it transactionally under provider source `rockcatalog` when
the PostgreSQL repository initializes. Records use canonical station IDs and `<station-id>:<stream-id>`
stream identities; missing baseline rows are provider-scoped soft-retired. Public HTTP/OpenAPI
result fields and single selected primary stream semantics are unchanged. RM-004-E onward remain
out of scope. RM-004-D also includes a deterministic PostgreSQL-to-SQLite exporter for a future
RockMobile/Room bundle, documented in `docs/rockmobile-extended-catalog.md`. Its release gate
requires at least 16,000 active/playable stations with exactly one active primary HTTP(S) stream.
The verified local `rockserver` database contained 16,825 eligible stations on 2026-08-21 and
produced the complete `2026.08.2-mobile.1` release SQLite, manifest, and eligibility report under
`release/mobile-catalog/`. Its exact-file SHA-256 is
`ad469d405f177d7e476cf9b3d9985497d0e2c6132ac0f3ce14485f4eab402073`. The report records
provider-safe dedupe, primary selection, and server-only exclusions.

Verification on 2026-08-21 passed `cargo fmt --check`, strict all-target/all-feature Clippy, the
regular `cargo test` suite, the opt-in PostgreSQL integration test against a disposable local
PostgreSQL/pgvector container, and the catalog repository's offline validator, formatting check,
and nine-tool-test suite. The mobile SQLite unit fixture additionally passed `PRAGMA integrity_check`,
schema/version, metadata/count, FTS count, search-index, and exact-byte SHA-256 checks.

## Architecture refactor review

The package layout was reviewed and the first safe refactor was completed. Catalog import code now
lives under `src/catalog/`, and voice-command plus streaming speech boundaries live under
`src/voice/`. Compatibility facades preserve the former `rockserver::speech` and
`rockserver::voice_command` paths for existing clients and tests. HTTP and search remain the next
large seams for incremental extraction: `src/http/mod.rs` still owns several transport concerns,
and `src/search/mod.rs` still combines domain models, the in-memory repository, and orchestration.

Verification for this refactor: `cargo fmt --check`, strict all-target/all-feature Clippy, and
`cargo test` passed. Tests used an isolated `target-codex` directory because an existing local
RockServer process held the normal debug executable open. No public route or OpenAPI behavior was
changed.

## Local ONNX semantic search

`onnx-local` provides CPU-only `intfloat/multilingual-e5-small` inference (384 dimensions) using local ONNX Runtime and tokenizer assets. Migration 0005 persists normalized station text and adds an E5-provenance cosine HNSW index. On 2026-08-17 the local PostgreSQL database contained 1,005 stations (999 imported from Radio Browser), all 1,005 searchable documents were backfilled with matching E5 embeddings, and live Russian queries completed through `POST /api/v1/search`.

## Semantic language and country intent filters

When the local E5 semantic embedding provider is configured, startup now prepares 28 compact,
multilingual E5 language-label vectors. The query vector is reused for both the language decision
and station ranking, so a request performs no duplicate query inference. A language becomes a hard
filter only when its cosine score is at least 0.72 and exceeds the next candidate by at least 0.04;
otherwise the search remains broad. `ROCKSERVER_SEMANTIC_LANGUAGE_FILTERS=off` disables only this
hard-filter layer while preserving semantic station ranking.

The parser distinguishes language wording from an explicit country request. For example,
`Включи английский рок` can yield `language=en`, while `Включи рок из Англии` yields
`country_code=GB`. The deterministic parser recognizes `англии`, and a validated LLM country is
preserved only after an explicit `из` or `from` country phrase. This prevents the UI/STT locale or
a cultural adjective from becoming a country hard filter. The E5 label set currently covers Arabic,
Chinese, Czech, Danish, Dutch, English, Finnish, French, German, Greek, Hebrew, Hindi, Hungarian,
Indonesian, Italian, Japanese, Korean, Norwegian, Polish, Portuguese, Romanian, Russian, Spanish,
Swedish, Thai, Turkish, Ukrainian, and Vietnamese; additional labels require a deliberate quality
evaluation before they are added.

Latest verification for this change: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` passed. The regular suite ran 67 library tests plus HTTP/contract tests; database and credential-dependent live tests remained explicitly ignored.

## Current state

The first API-access security slice is implemented. Startup requires the configured application
Bearer credential; `POST /api/v1/search`, both voice-command
routes, and both WebSocket voice-stream handshakes reject malformed or invalid
`Authorization: Bearer` credentials with structured `401 authentication_required` responses.
`/health/live` and `/health/ready` remain unauthenticated for process supervision. The initial
token is deployment configuration only, compared without prefix-based early exit, and is not
logged. Durable, per-RockCast client credentials, administrator sessions, and the HTMX console
remain the next deliveries described in `docs/admin-security-plan.md`.
`GET /admin` now provides a local, read-only administration-console preview: a browser operator
enters the existing application Bearer token, which stays only in the current tab's memory, then
can inspect readiness and search catalog stations. It is not an administrator-account, session,
audit, or catalog-management implementation.
`run-rockserver-local.ps1` loads `ROCKSERVER_API_BEARER_TOKEN` and `DATABASE_URL` from the ignored
local `.env`, rejects missing/short credentials, and never prints the token. Its startup output
reports the configured bind address and derives localhost plus active LAN admin-preview URLs from
the actual port and network interfaces instead of printing a fixed `127.0.0.1` address.
`docs/service-diagrams.html` now distinguishes this deployed single deployment credential from
the planned persisted RockCast clients and Bearer-based administrator sessions, and records the
current RockCast Bearer voice-handshake integration.

The active product direction is Windows-first: RockCast text search, Windows microphone capture, the RockServer voice/STT path, and production hardening will be completed and validated before any ESP32 work. The ordered plan is recorded in `docs/windows-production-roadmap.md`. ESP32 is future backlog, not a current delivery stage.

RS-007 was re-verified on 2026-08-14 against the disposable local `rockserver` database on PostgreSQL 18.1 with pgvector 0.8.6. A clean `public` schema accepted migrations 1–4, the ignored real integration test passed, and two deterministic development backfills produced seven unique 32-dimensional station embeddings with no duplicate provenance keys. A live HTTP smoke check reported both health endpoints ready and returned hybrid-ranked `jazz` results. Credentials remain environment-only.

Stages 0–10 are complete in the current working tree: repository bootstrap, Axum HTTP skeleton, OpenAPI search contract, deterministic in-memory search, PostgreSQL persistence, controlled Radio Browser import, RS-007 semantic ranking foundation, RS-008 voice-command JSON contract, the provider-neutral streaming voice API, and Yandex AI Studio intent parsing.

`POST /api/v1/search` keeps the existing request and response schemas. `SearchService` now owns request-only query interpretation and optional query embedding before calling `StationRepository`. The in-memory repository remains metadata-only. PostgreSQL uses exact pgvector cosine similarity when the query and station embedding provenance match, and otherwise preserves metadata fallback.

RS-008 stabilizes the Windows voice-command transport contract without introducing audio upload or an STT provider. The canonical route is `POST /api/v1/voice/command`; `POST /api/v1/voice/command` is a deprecated compatibility alias with identical behavior. Both accept only an already-recognized `transcript` plus the established locale, limit, and station-exclusion controls, then delegate to the existing `SearchService`. A successful response returns the trimmed transcript, normalized query, full deterministic result list, and `selected_station` equal to the first result or `null` when there is no match. Existing `POST /api/v1/search` remains unchanged.

The JSON voice route retains its existing limits and error behavior. Canonical WebSocket `GET /api/v1/voice/stream` (deprecated alias `/api/v1/voice/stream`) now accepts a validated start event and bounded PCM16 mono binary chunks, emits partial/final transcript events, and resolves the final transcript through `SearchService`. Chunks are limited to 65,536 bytes, sessions to 10 MiB, provider operations to ten seconds, and search to five seconds. Terminal WebSocket errors retain `code`, `message`, `request_id`, and `details`.

The `StreamingSpeechRecognizer`/`SpeechStreamSession` traits keep recognizers replaceable without exposing credentials or upstream protocol details to clients. With `YANDEX_AI_API_KEY`, startup exposes both `YandexSpeechKitRecognizer` (buffered v1) and `YandexSpeechKitStreamingRecognizer` (v3 gRPC); otherwise both modes use `UnavailableSpeechRecognizer`. A client selects `recognizer_mode` in its start event: omitted or `buffered_v1` preserves commit-time recognition, while `streaming_v3` forwards chunks upstream and emits partial/final updates.

An ignored `yandex_speechkit_live` integration test covers a real, pre-recorded mono Ogg/Opus command against SpeechKit's synchronous endpoint. Its committed fixture and expected phrase are generated explicitly by `generate_speechkit_fixture` through Yandex TTS; both network operations are billable and only run when selected. The recognition test is gated by explicit credentials, while optional variables can override the committed audio and phrase. Service-account API-key requests intentionally omit `folderId`, because SpeechKit derives the folder from the service account. The generator's opt-in `YANDEX_SPEECHKIT_DEBUG=1` mode prints non-secret request metadata, response status and headers, plus a 16 KiB bounded redacted error body; it also removes key-like fragments echoed by the provider. For explicit mismatch diagnosis, `TEST_YANDEX_STT_DEBUG=1` logs the non-secret STT request metadata and actual/expected transcript; its authorization is always redacted. It does not make the streaming `SpeechStreamSession` production-ready. After correcting local authentication, the 2026-08-14 live TTS generation and STT recognition succeeded: the committed 18,341-byte Ogg fixture produced HTTP 200 and matched the expected transcript. Earlier 401 attempts were retained only as safe diagnostic history.

`diagnose_speechkit_pcm` is an opt-in local diagnostic binary. It synthesizes a short Russian command as 48 kHz PCM16 and sends that same in-memory audio directly to SpeechKit v1, printing only text, byte count, duration, timings, and transcript. It writes no audio and helps separate provider behaviour from RockCast microphone capture and WebSocket transport.

The query parser, LLM provider, and embedding provider are traits. `LlmQueryParser` turns a bounded provider JSON response into the existing `QueryIntent`; it receives no catalog. The deterministic metadata parser is the default and the parser failure fallback. `YandexLlmProvider` is enabled only when both `YANDEX_AI_API_KEY` and `YANDEX_FOLDER_ID` are present; absent configuration preserves deterministic startup, while partial configuration fails safely without revealing values. It uses the documented synchronous AI Studio completion API, `Api-Key` authorization, `gpt://<folder>/yandexgpt-lite/latest` by default or an explicit `YANDEX_LLM_MODEL_VERSION`, JSON Schema output, a 4.5-second default timeout, and response/token bounds. Repeated transient search-provider failures open the SRCH-008 breaker; malformed/oversized/non-2xx/timeout responses and invalid hard filters all degrade through the existing deterministic path. Optional local `.env` loading is provided by `dotenvy`; `.env` and `.env.*` stay ignored. This is intent parsing for text and already-recognized voice transcripts, not SpeechKit STT. Ordinary tests use loopback mocks and never contact Yandex or another external provider.

RS-015 adds a provider-neutral `CommandInterpreter` above the same replaceable `LlmProvider`. `LlmCommandInterpreter` sends bounded STT text and locale with a strict Yandex-compatible JSON Schema, deserializes directly into serde-backed `VoiceCommand`, `Intent`, and `RadioQuery`, and then performs only semantic validation and normalization. It supports radio play/search, stop, next/previous station, relative volume change, and unknown intent without an heuristic command parser. The separate ignored `yandex_llm_live` target has four exact tests; its primary calm-jazz case passed live on 2026-08-14 and safely logged the POST endpoint, redacted authorization/folder, request body, HTTP 200 response body, and final typed command.

Station embedding generation is a separate `backfill_embeddings` command. It is never called by HTTP startup or `POST /api/v1/search`. Radio Browser import ownership and update semantics remain unchanged.

## Configuration and behavior

- HTTP listener: `ROCKSERVER_BIND_ADDR`, default `0.0.0.0:3000`.
- Verification on 2026-08-20: `cargo fmt --check`, strict all-target/all-feature Clippy, and `cargo test` passed; `graphify update .` refreshed the local code graph.
- Application access gate: clients send `Authorization: Bearer <token>`; the process requires
  `ROCKSERVER_API_BEARER_TOKEN` and rejects missing/blank values at startup. Persisted users and
  revocable client tokens remain future work.
- Logging filter: `RUST_LOG`, default `info` when unset or invalid.
- HTTP catalog backend: `DATABASE_URL` is required and selects PostgreSQL; the in-memory repository
  is limited to deterministic tests and is not selected by the service process.
- Optional query embeddings: `ROCKSERVER_SEMANTIC_PROVIDER=deterministic-dev` for tests/development or `onnx-e5-local` with the `onnx-local` Cargo feature and local model/tokenizer/runtime paths; absence means metadata-only search.
- Optional LLM parser: `YANDEX_AI_API_KEY` and `YANDEX_FOLDER_ID` together enable Yandex AI Studio; absence of both selects deterministic parsing, and a partial configuration is a safe startup error.
- Yandex parser tuning: `YANDEX_LLM_MODEL=yandexgpt` by default and `YANDEX_LLM_TIMEOUT_MS=3000`, bounded to 100–10,000 ms.
- Development embedding dimension: `ROCKSERVER_EMBEDDING_DIMENSION`, default 32, valid range 1–16,000.
- Development embedding provenance: model `rockserver-deterministic-dev`, version `1`, plus configured dimension.
- Embedding command: `cargo run --features onnx-local --bin backfill_embeddings`; it requires `DATABASE_URL`, explicit provider selection, and local assets for the E5 provider.
- Radio Browser import command and configuration remain as documented in `README.md`; no import provider is called by search.
- Local database: `compose.yaml` uses `pgvector/pgvector:pg17` with development-only credentials and a PostgreSQL healthcheck.
- Migrations: embedded versioned files run for PostgreSQL search, import, and embedding store connections.
- Public HTTP/OpenAPI schemas: unchanged by RS-007; the description now records optional semantic ranking and metadata fallback.

## Query, ranking, and failure semantics

`QueryParser` receives only validated query text and locale. It returns terms, tags, language, and country intent and has no catalog parameter. Provider intent is normalized and hard filters are validated before repository use. A parser error or invalid intent uses the deterministic metadata parser.

`EmbeddingProvider` receives one query string during search or one station document during the controlled backfill. It never receives the full catalog. Invalid embeddings are rejected before persistence/search: model and version must be non-empty, dimension must be 1–16,000 and equal to the vector length, values must be finite, and the vector must be non-zero. Embedding provider failure omits semantic input and continues with metadata search.

PostgreSQL applies language/country hard filters and station exclusions before score ordering and final limit. Metadata score retains the RS-003/RS-004 exact-token formula. Compatible cosine similarity is normalized and clamped with `1 - cosine_distance / 2`. For compatible embeddings, final hybrid score is `0.70 * clamp(metadata_score, 0, 1) + 0.30 * semantic_score`. A station without compatible model/version/dimension provenance retains its full metadata score. Results order by final score descending and station ID ascending; station ID is the last tie-break.

Liveness remains process-only. Readiness calls only the selected repository, so optional parser/embedding failure does not report false unready. PostgreSQL loss still returns 503/`not_ready`; in-memory readiness remains 200/`ok`.

## Persistence and backfill

Migration `0004_add_station_embeddings.sql` enables pgvector and adds `station_embeddings` with station ownership, model, version, dimension, unbounded `vector`, and created/updated timestamps. CHECK constraints enforce declared dimension and non-zero norm. The table key is `(station_id, model, version)`; changing dimension for the same development model/version replaces that station embedding.

The unbounded vector column remains dimension-neutral for tests and future providers. Exact search filters compatible provenance before the cosine operator; migration 0005 adds a partial 384-dimensional HNSW cosine index only for `intfloat/multilingual-e5-small:onnx-v1`.

`backfill_embeddings` reads missing or stale active station documents in stable station-ID pages and upserts one embedding at a time after verifying the source hash is still current. Repeating an unchanged workflow makes zero inferences. It does not change Radio Browser ownership, delete catalog rows, probe streams, or make network requests.

## Known limitations

- `deterministic-dev` remains a repeatable hash fixture; production-like semantic behavior requires explicitly provisioned local E5/ONNX assets.
- Yandex AI Studio is the only production LLM query parser; search has bounded per-request fallback and the SRCH-008 circuit breaker, but no retry policy or intent cache.
- The station-language hard filter requires an unambiguous explicit marker in the request text; locale alone does not restrict candidates. Earlier live checks using `en-US` predate this SRCH-004 behavior.
- The first controlled backfill after migration `0027` must revisit legacy vectors with a null source hash once. There is no separate durable progress record; completed per-station rows and stable keyset selection make a restarted run resume without repeating those rows.
- A model/version is expected to imply one dimension, but RS-007 records/enforces compatibility per row rather than introducing a separate model registry.
- Existing Radio Browser pagination, stale-run, language-code, and upstream-health limitations from RS-006 remain.
- RockCast calls the protected canonical voice WebSocket route, records from the default microphone, maps server results into playback, and distinguishes missing/invalid token and unavailable-server outcomes. Input-device selection/testing, deterministic end-to-end coverage, and clearer upload/recognition/cancellation states remain.
- Yandex SpeechKit supports selectable buffered v1 and streaming v3 modes when its API key is present. Provider retries/circuit breaking, a second provider, and live end-to-end streaming coverage remain.
- Per-client credential persistence/revocation, administrator authentication, login throttling,
  request audit storage, admin console state-changing operations, rate limiting, metrics, scheduler,
  stream probing, and deployment hardening remain future work.

## Verification

The regular suite passes with 67 deterministic unit, HTTP, contract, and WebSocket tests; the real PostgreSQL, SpeechKit, and four Yandex LLM integration cases remain opt-in and ignored by default. Coverage includes typed command serde/schema/semantic validation, loopback Yandex LLM mocks for header/model/schema, non-2xx, timeout, malformed/oversized response, and secret-safe errors; a real loopback WebSocket upgrade with fake recognition; application Bearer rejection while health stays public; the unauthenticated admin-preview shell; and existing query, provider-fallback, embedding, ranking, and persistence boundaries.

Docker Engine 29.7.2 and Compose 5.3.1 ran isolated project `rockserver-rs007-test` on host port 55438 with `pgvector/pgvector:pg17`. The real integration test passed for extension/migrations, embedding insert and repeat update, provenance/dimension storage, exact cosine similarity, hard filters, exclusions, final limit, semantic tie-break, metadata fallback, HTTP search, and repository-only readiness. The real deterministic backfill command also completed twice; inspection showed seven unique development rows for `rockserver-deterministic-dev:1:8`. Only that project's container, network, and volume were removed afterward.

For RS-015, `cargo fmt --check`, strict all-target/all-feature Clippy, and `cargo test` passed. The exact ignored live command test also passed against Yandex with a typed calm-jazz result. `graphify update .` then rebuilt the local graph to 774 nodes, 1,692 edges, and 37 communities; it reported the pre-existing zero-node `hooks.json` warning and stale community labels.

For RS-016, `cargo fmt --check`, strict all-target/all-feature Clippy, and `cargo test --all-features` passed with 50 regular tests; six credential/asset/database-dependent tests remained ignored. The real local import produced 999 Radio Browser stations alongside six built-ins, and E5 backfill produced 1,005 `intfloat/multilingual-e5-small:onnx-v1:384` rows. Live search ranked `Midnight Jazz Lounge` first for `спокойный джаз` and `# RdMix Classic Rock 70s 80s 90s` first for `рок 80-х`. `классическая музыка без слов` returned weaker ambient/jazz results, documenting a current catalog/locale-filter quality limitation. `graphify update .` rebuilt 809 nodes, 1,774 edges, and 42 communities with the known zero-node `hooks.json` and stale-label warnings.

## Genre hierarchy and search fallback

RS-019 introduces a genre taxonomy hierarchy and progressive search fallback. `CANONICAL_TAGS` now includes subgenres present in the real Radio Browser catalog (`black metal`, `death metal`, `alternative rock`, `classic rock`, `pop rock`, `smooth jazz`, etc.). A `genre_parent` function maps each subgenre to its nearest parent (`black metal` → `metal` → `rock`, `smooth jazz` → `jazz`). `station_matches_requested_genre` accepts stations whose tags match any ancestor of the requested genre, so a `"heavy metal"` query matches stations tagged `"rock"`.

`SearchService::search` applies progressive fallback when the exact genre filter yields no results: first broadening to parent genres, then dropping the genre constraint entirely while keeping the `MIN_RELEVANCE_SCORE` gate. The LLM system prompt automatically includes the expanded tag vocabulary. A new builtin catalog station (`Iron Forge Radio`, tags `heavy metal`/`metal`, language `en`) validates the hierarchy. Deterministic tests confirm that `"english heavy"` finds English rock/metal stations, that subgenre queries match parent-tagged stations, and that unrelated genres remain rejected.

## Genre database and stream probing

RS-020 moves the genre hierarchy from compiled-in constants to a PostgreSQL `genre_hierarchy` table seeded with ~250 genres across 25 root categories. `GenreTaxonomy` loads from the database at startup with a builtin fallback for in-memory mode. A new `probe_streams` binary connects to each stream URL (8-second timeout, 50 concurrent), marking unreachable streams as `degraded` with the error stored in `last_probe_error`. The PostgreSQL search CTE now excludes `degraded` streams. The Radio Browser importer supports `RADIO_BROWSER_TAGS` for per-tag import passes, enabling broader genre coverage. Migrations 0006 and 0007 are applied automatically on connect.

## Station name search improvements (RS-021)

RS-021 improves station name search accuracy for voice queries such as "включи радио диджей" → `radioDJ`:

- **Stop-word filtering**: Command verbs (`включи`, `поставь`, `найди`, `play`, `find`, etc.) are removed from query terms before matching, preventing score dilution.
- **CamelCase splitting**: `tokenize()` now splits `"radioDJ"` into `["radio", "dj"]` and `"XMLParser"` into `["XML", "Parser"]`. This affects both query tokenization and `searchable_text()` at import time.
- **Transliteration expansion**: A word-level mapping (`радио`↔`radio`, `диджей`↔`dj`, `фм`↔`fm`, `рок`↔`rock`, ~50 entries) expands query terms so that Cyrillic queries match Latin station names and vice versa.
- **Substring matching**: Both in-memory ranking and the PostgreSQL search CTE now award partial credit (0.5 per term) for substring matches in station names (terms ≥ 3 chars), so "радио" finds stations with "radio" in their name even without exact token match.
- **Backfill script**: `fill-database.ps1` now includes `backfill_embeddings` as the final step after import and stream probing.
- **LLM intent normalization + fallback**: Provider `terms` are normalized into atomic tokens (`tokenize()`), expanded with transliteration aliases, and if the provider returns empty `terms` and empty `tags` the system switches to deterministic parsing for more reliable station-name matching.
- **Search performance**: Added a PostgreSQL `pg_trgm` + trigram index on `lower(stations.name)` to accelerate `LIKE '%term%'` prefiltering/substrings.

## Full-text search and similarity scoring (RS-023)

RS-023 replaces the expensive sequential `LIKE '%term%'` prefilter with three index-backed search layers:

1. **PostgreSQL FTS (tsvector)**: Migration 0009 adds a `searchable_tsv` tsvector column derived from `searchable_text` with a GIN index and auto-update trigger (config `simple` for language-neutral exact tokens). The prefilter uses `plainto_tsquery('simple', $14)` for O(log n) candidate selection.
2. **pg_trgm similarity**: The prefilter now uses the `%` operator (`lower(s.name) % qt.term`) instead of `LIKE '%term%'`, leveraging the existing GIN trigram index for fuzzy name matching. A `trgm_score` (max similarity) contributes 0.3 weight to the metadata score.
3. **Embedding cosine (unchanged)**: Semantic fallback via pgvector HNSW index remains as before.

`raw_query` (stop-words removed) is passed through `QueryIntent` → `SearchQuery` → `PostgresSearchParameters` → `$14` for FTS matching.

## Correct name ranking when LLM omits terms (RS-024)

RS-024 fixes incorrect ranking and extra latency when the LLM returns `tags` but omits `terms` (e.g. "включи радио рокс"). Previously this caused name-token matching to be skipped and ranking fell back to mostly genre-tag + semantic similarity.

Now in `SearchService::interpret_and_search`:

- if `intent.terms` is empty, we run `DeterministicQueryParser` and:
  - keep provider genre `tags` (when present),
  - but replace `terms`, `core_term_count`, and `raw_query` with deterministic tokenization output.
- the transliteration vocabulary was extended with common voice tokens:
  - `ультра`↔`ultra`, `рокс`↔`roks`, `викер`↔`viker`.

## Narrow prefilter candidate set before heavy scoring (RS-025)

RS-025 reduces slow broad queries by making the `prefiltered` CTE `MATERIALIZED`, assigning each row a cheap `prefilter_score` (exact tag hits + `ts_rank_cd` + max trigram similarity), and limiting the candidate pool to `GREATEST(limit * 20, 200)` before the expensive exact-token, substring, and embedding scoring phase.

## Indexed candidate-branch search (RS-030)

RS-030 addresses slow PostgreSQL station searches observed in request logs. The search SQL now obtains candidate IDs through three independent, index-backed branches (tag GIN, FTS GIN, and name trigram GIN), unions and de-duplicates those IDs, and only then calculates the unchanged prefilter and final ranking scores. Full-text term queries are generated once per search term, and each candidate station name is normalized and tokenized once before its exact-name, substring, and trigram scores reuse those values. This removes repeated parsing and regex tokenization for expanded/transliterated voice terms without changing matching semantics. Query interpretation, matching rules, limits, hard filters, exclusion handling, score formulae, and deterministic ordering are unchanged. Debug logs now record parser, embedding, repository, and database-search elapsed milliseconds plus result count. Live `POST /api/v1/voice/command` checks against the configured PostgreSQL database returned 30 stations in 1,387 ms for `Включи немецкий рок или хэви метал` and in 1,388 ms for the STT transcription `Включи немецкий рок или хейли метал`; the latter spent 1,097 ms in parsing and 233 ms in PostgreSQL, below the five-second voice timeout. A production `EXPLAIN (ANALYZE, BUFFERS)` comparison remains useful for broader capacity monitoring.

## Explicit world-country filters (RS-031)

RS-031 expands deterministic country recognition from three countries to the ISO 3166-1 alpha-2 country set. It recognizes common Russian and English country names plus demonyms, including `немецкий`/`Germany` -> `DE`. The parser still derives `country_code` only from an explicit word sequence in the original request, never from locale or an LLM guess. If a phrase is ambiguous (for example, `Конго` without a republic qualifier), it emits no hard country filter.

## Remove per-candidate regex tokenization from exact matching (RS-026)

RS-026 replaces the exact-term part of `matched_count` with `searchable_tsv @@ plainto_tsquery('simple', qt.term)` so PostgreSQL reuses the precomputed normalized document instead of re-running `regexp_split_to_table(...)` over station names and tags for every candidate row. The cheap prefilter ordering also now avoids early full-table trigram scoring and keeps trigram similarity only in the limited candidate phase.

## Fast empty result when prefilter has no candidates (RS-027)

RS-027 removes semantic-only fallback when metadata prefilter returns zero rows. For unknown or unsupported requests this makes search return empty quickly instead of spending extra time on embedding-neighbor fallback and returning low-value semantic matches.

## Generic bidirectional transliteration (RS-028)

RS-028 adds generic bidirectional transliteration for query terms (Russian Cyrillic ↔ Latin) as a standard step in `expand_transliterations`, instead of relying on point-by-point station-brand mappings. This improves cross-script station-name recall (for example, spoken Russian name forms matching Latin station names and vice versa) while keeping existing dictionary-based genre/radio-word normalization.

## Name-priority mode for "включи радио ..." (RS-029)

RS-029 introduces a station-name priority path for commands that explicitly start with `включи радио` / `поставь радио` (and English equivalents). The parser derives an ordered station-name hint phrase from the tail of the command, the query carries that hint through to PostgreSQL, and SQL ranking gives a strong bonus when the normalized station name contains the same words in the same order. This helps short exact station names outrank longer related variants.

## RM-004-A contract planning gate

RM-004-A is complete and approved. The repository
now contains a proposed shared-catalog contract, Draft 2020-12 JSON Schema, and matching example.
The design was based on a read-only inventory of RockServer, RockCast, and RockMobile and records the
41-row RockCast/RockMobile baseline, current URL-derived mobile IDs, provider ownership, multiple-
stream database behavior, public DTO compatibility, migration, release, rollback, and tombstone
rules. No runtime contract, code, database, client, build, CI, catalog data, or external repository
was changed. RM-004-B and later stages have not started.

Planning verification on 2026-08-21 parsed both JSON files successfully, confirmed that the schema's
embedded example matches the standalone example, checked proposal/schema terminology and required
fields, ran `git diff --check`, and confirmed the change scope is `docs/**`. Cargo and Gradle checks
were intentionally not run because this task changes documentation only.

## Next step

The next RM-004 work, if separately approved, is client integration (RM-004-E/F) and later release
automation. RockMobile can consume the verified `2026.08.2-mobile.1` package according to the
documented checksum procedure; future catalog versions must satisfy the same fixed 16,000-station
release gate. The previously recorded service follow-up remains to add deterministic RockCast-to-RockServer end-to-end coverage
for search and voice, then improve voice cancellation and state reporting across capture, upload,
recognition, search, and playback, followed by retention-safe logging, provider resilience, and a
second recognizer behind the existing trait.

## Shared internet-beta roadmap

The retired planning-only product roadmap placed RM-007, RM-011,
and RM-012 ahead of unrelated roadmap work to prepare a hosted RockServer beta with users,
registration, device linking, synchronization, and remote control across RockMobile and RockCast.
The ESP32 client is intentionally deferred until hardware is available. The documented proposed
first deployment is a single VPS with Docker Compose, Caddy, private PostgreSQL, immutable images,
manual release approval, backup, health checks, and rollback. No runtime, API, database, client,
deployment, credential, or infrastructure change was made by this documentation task.

## Executable internet-beta plan

The retired shared roadmap was decomposed into concrete, sequential Codex tasks:
GATE-001; RM-007-A through D; OPS-001-A through D;
RM-011-A through F; RM-012-A through F; then ESP-001 and ESP-002 when hardware exists. Every
task has repository boundaries, dependency, recommended model/reasoning effort, scope and
acceptance gate. The plan itself is not an approval to implement any task.

## RM-007-D cross-client review (historical evidence, 2026-08-25)

At the time of this evidence-based review, RM-007-D was **not passed**. The review in
`docs/archive/2026-08/rm-007-d-cross-client-review.md` confirmed the shared baseline release and the clients'
offline local-catalog paths, but found four unresolved High issues: RockMobile's persisted JSON is
not the portable RM-007-A profile shape; its read/init path can replace corrupt or unsupported data
with an empty profile and has no migration backup/rollback; its lifecycle resolver is not wired to
production catalog state; and RockCast records URL-derived `rockserver-*` IDs for remote/voice
plays instead of canonical server station IDs. Both clients also have incomplete favourite merge
metadata semantics.

Offline release verification passed for RockServer, RockCast and RockMobile (including the Mobile
extended manifest); catalog tooling passed 12/12 tests; RockServer targeted catalog tests passed
14/14; RockCast targeted personal-data tests passed 5/5 using a separate writable target directory
after its ordinary target lock was inaccessible. RockServer fmt, strict Clippy and full tests, а
также RockCast fmt, strict Clippy и full tests прошли; RockCast full result — 55 library и 2 relay
integration tests, 8 live-network tests ignored. RockMobile targeted unit and lint commands both
stopped before compilation on the inaccessible Gradle wrapper `.zip.lck`, despite the required
process-local `-Duser.home=C:\Users\alex`; lint is not claimed as passed and its three previously
known errors remain unresolved/unverified in this run. No network, production service, secret,
live database, device test, product code or catalog data was changed.

OPS-001-A remained independently available as design-only work. The owner later manually
confirmed RM-007-D for the limited purpose of proceeding with RM-011-A proposal work on
2026-08-26; this historical review remains evidence and must not be reinterpreted as a passed
client verification or a compatible-sync guarantee.

## OPS-001-A production deployment design

`deploy/README.md` now records the proposed single-VPS boundary: Caddy alone exposes 80/443;
RockServer (3000) and PostgreSQL (5432) remain Compose-internal, with named data/certificate
volumes, off-VPS encrypted logical backups, readiness-based rollout, and a compatibility-aware
application/database rollback procedure. It defines the safe exact placeholder
`api.rockserver.example.invalid`, an environment-variable contract with no values, owners and the
required restore rehearsal. OPS-001-B is the implementation that closes the former production gaps:
the service now requires both its Bearer credential and `DATABASE_URL`. No VPS, DNS, production
credential, registry image, firewall or deployment was created.

OPS-001-A design review was explicitly confirmed by the user on 2026-08-25. The approved design
uses the documented non-routable placeholder until a real owned domain/DNS and deployment owners
are supplied as a separate manual launch step; it does not authorize publication, credentials or
VPS changes. Secret injection, backup encryption/retention/key custody/RPO/RTO, SSH allowlist,
Caddy ACME policy and restore authority remain pre-launch operational inputs, not repository
secrets.
`git diff --check`, `cargo fmt --check`, strict all-target/all-feature Clippy, and `cargo test`
passed locally (81 regular Rust unit tests plus HTTP/contract suites; two disposable-PostgreSQL,
four billable Yandex LLM, and one credential/audio SpeechKit integration tests remained explicitly
ignored). No Docker or external-infrastructure check applied to that design-only task.

## OPS-001-B reproducible container and Compose stack

OPS-001-B adds the root `Dockerfile`, `.dockerignore`, `deploy/compose.yaml`, local and production
overrides, Caddy templates, a safe `.env.example`, and `deploy/verify-compose.ps1`. The base topology
contains `caddy`, `rockserver`, and `postgres`; only Caddy receives host ports in either local or
production launch, while PostgreSQL stays on the internal `database` network. The application and
PostgreSQL have healthchecks, Caddy waits for application readiness, and the local check reaches
`/health/ready` through loopback Caddy.

Docker image build passed with the pinned Rust 1.95/bookworm builder and non-root runtime. Local
Compose configuration and production rendering passed without printing environment values. The
disposable local stack reached healthy PostgreSQL, RockServer and Caddy states, and the loopback
Caddy request to `GET /health/ready` returned HTTP 200; the script removed its containers, network
and volumes afterward. Production launch remains a manual step requiring a real owned domain,
secret injection, immutable image, VPS, DNS, firewall and backup owners. No production external
action or secret was performed.

OPS-001-B verification: `cargo fmt --check` and strict all-target/all-feature Clippy passed;
`cargo test` passed with 82 regular tests plus HTTP/OpenAPI/WebSocket suites using the serial
`target/ops001b-test-serial` target to fit this host's pagefile. Two disposable-PostgreSQL, four
billable Yandex LLM, one credential/audio SpeechKit and one ONNX asset test remained explicitly
ignored. `graphify update .` refreshed the local graph to 1,673 nodes, 3,192 edges and 98
communities. OPS-001-B is **passed locally**; public deployment remains outside this task.

### RM-007-D remediation

The four original High findings were remediated in client source: RockMobile now uses the portable
v1 profile/timestamp shape with checked persistence, fail-closed reads, legacy backup/journal,
explicit rollback and wired baseline lifecycle resolution; RockCast now preserves canonical server
IDs for search/voice personal records and completes dedup/journal/rollback behavior. RockCast fmt,
strict Clippy and full tests pass after remediation. Android targeted unit and lint commands
remained blocked before compilation by the inaccessible Gradle wrapper lock. The owner later
manually confirmed RM-007-D for RM-011-A proposal work; that decision does not claim the blocked
Android verification as passed.

## OPS-001-C CI image, release, backup and rollback runbook

OPS-001-C is implemented locally. `.github/workflows/ci-release.yml` runs the required Rust
format/Clippy/test checks, builds a container labelled with the source commit SHA, and runs a
loopback Compose readiness smoke using credentials generated only inside the CI job. Publishing to
GHCR is behind `workflow_dispatch`, `publish_image=true`, and the repository `release-gate`
environment approval. No registry credential or application secret is stored in the workflow.

`deploy/release.ps1` is the documented release entry point. It accepts only an image reference with
an SHA-256 digest, renders production Compose without printing its environment, rejects host ports
on PostgreSQL/RockServer, and requires an environment file outside the repository for deploy or
rollback. Deploy backs up PostgreSQL in custom `pg_dump` format before starting the immutable image,
records the backup SHA-256 beside a release record, waits for Docker health and then requires an
approved readiness URL to return HTTP 200. Rollback reuses the same path with a previous verified
image digest; incompatible migrations still require the documented backup restore procedure.

`deploy/restore-rehearsal.ps1` performs a non-production `pg_restore` into a disposable PostgreSQL
container/network, validates restored RockServer tables, runs the local RockServer image against
the restored database and checks readiness inside that network. Temporary credentials are generated
at runtime and are not printed. Disposable cleanup completed successfully in the verified rehearsal.

OPS-001-C local verification on 2026-08-25: PowerShell syntax checks passed for all deployment
scripts; production Compose rendering and port isolation passed; the pinned Docker image built;
the local Compose stack reached healthy PostgreSQL/RockServer/Caddy and loopback readiness HTTP 200;
release preflight dry-runs passed for both `preflight` and `rollback`; and the full disposable
`pg_dump`/`pg_restore` rehearsal passed with restored application readiness. The first rehearsal
attempt exposed and fixed a binary stdout redirection issue and a missing explicit restore username;
the corrected run passed. Final local checks also passed: `git diff --check`, `cargo fmt --check`,
`cargo clippy --all-targets --all-features -- -D warnings`, `cargo test` (82 passed; 2 PostgreSQL,
4 Yandex LLM, 1 SpeechKit and 1 ONNX integration cases ignored by their explicit gates), and
`graphify update .` (1,683 nodes, 3,204 edges, 103 communities; the existing zero-node JSON
warnings remain non-fatal).

The actual GHCR publication, production backup/deploy, public HTTPS readiness, and live rollback
remain manual actions requiring an approved registry/release environment, owned domain/VPS,
external backup target and injected secrets. They were not performed or claimed here.

## MVP-001-B — anonymous `/v1` public policy (local implementation)

`/api/v1/catalog/stations`, `/api/v1/catalog/stations/{station_id}`, `/api/v1/search`,
`/api/v1/voice/command`, and `/api/v1/voice/stream` now use the approved anonymous route boundary;
the existing `/api/v1` aliases retain Bearer authentication. Anonymous JSON is capped at 16 KiB;
search/transcript length is capped at 500 characters and results at 20/10. Until trusted proxy
CIDRs are configured, forwarded headers are ignored and a conservative direct-peer fallback
bucket is used. Voice streaming has global admission, 16 kHz PCM16 mono, 32 KiB frames,
2 MiB/60-second audio, and bounded idle/wall/STT/search time.

The changed public handlers log only aggregate-safe fields; request content, transcripts, URLs,
credentials, provider payloads, IPs and forwarded headers are not emitted. `api/openapi.yaml`
remains unchanged until it is reconciled line-for-line with the runtime contract.

## MVP-001-C follow-up — local launcher credential fallback

`run-rockserver-local.ps1` no longer rejects a local `.env` solely because it
omits `ROCKSERVER_API_BEARER_TOKEN`. It generates a random, non-production,
process-local development credential only for the legacy protected `/api/v1`
and local admin access gate. The anonymous `/v1` allowlist remains
unauthenticated; production startup policy is unchanged.

## RM-011-C — unified web shell and auth runtime (current snapshot)

Итоговый отчёт текущего прогона: [`docs/archive/2026-08/rm-011-c-report.md`](archive/2026-08/rm-011-c-report.md). RM-011-C
имеет статус **RM-011-C server/browser implementation verified**. Full real-client staging E2E
явно перенесён в RM-011-D/E и не является prerequisite этой серверной задачи.

The chosen single first-party frontend/admin stack is **TypeScript + Vite + Preact** in `web/`.
It has one shared same-origin API client and types, passkey registration/authentication, pairing
lookup/approval, and local QR presentation; it never stores a bearer, refresh, browser-session or
pairing secret in localStorage. Caddy serves the static bundle and proxies only `/v1`, `/api/v1`,
and health routes to RockServer, injecting a deployment-only proxy proof header so direct browser
requests fail closed. The Rust routes include registration and authentication options/verify with
cryptographic WebAuthn checks, Secure/HttpOnly/SameSite cookies, CSRF/origin checks, PostgreSQL
rate limits, and desktop pairing completion with one-time native access/refresh issuance.
The browser never receives native tokens; the desktop completion client belongs to RM-011-E.

The runtime now also creates a ten-minute desktop pairing request at `POST /api/v1/pairing-requests`
and resolves pending short codes at `GET /api/v1/pairing-requests/lookup?code=...`. PostgreSQL supplies
the expiry clock and persists only SHA-256 proof hashes; lookup exposes only device metadata and the
verification phrase. Approval, completion and request throttling are implemented; the browser UI
executes approval, while the native desktop client remains responsible for calling completion.
Completion accepts only the desktop proof; PostgreSQL derives the owner from the approved request
inside the same transaction, so native clients never need or submit an account UUID.

The approve endpoint is now present at `POST /api/v1/pairing-requests/{request_id}/approve`; it
requires an `HttpOnly` browser cookie proof, the `X-CSRF-Token` double-submit header, exact
first-party HTTPS origin, and the configured Caddy proxy proof. A new nullable cookie-hash column
keeps old B2 rows readable while all newly created browser sessions bind an opaque cookie hash.

Native session/account management is exposed through `POST /api/v1/auth/device-session`,
`GET /api/v1/account/profile`, `GET /api/v1/devices`, and `DELETE /api/v1/devices/{device_id}`.
Access-token lookup and device revocation are owner-scoped in PostgreSQL; the durable device secret
can create a replacement short-lived access session without rotating or storing a refresh token.

Verification on this snapshot: `cargo fmt --check`, `cargo clippy --all-targets --all-features --jobs 1
-- -D warnings`, `cargo test --jobs 1` (93 unit/library tests plus regular integration suites), web
`tsc --noEmit`, and a direct Vite production build with the bundled Node runtime all pass.
All four opt-in PostgreSQL integration tests passed sequentially against a disposable local
`pgvector/pgvector:pg17` container. Both Caddyfiles validated in Caddy 2.10 containers with test
environment values. Web dependencies were installed with the bundled pnpm runtime; `pnpm typecheck`,
`pnpm lint`, and `pnpm build` passed with the bundled Node path (the unconfigured host PATH still
has no `node` command).

RM-011-C is complete at its server/browser boundary. Real-client staging pairing and mobile/native
session UX are explicitly deferred to RM-011-D/E.

## RM-011 wave 1 — A1/A2 browser pairing state

The Preact pairing page now keeps editable registration input separate from the verified browser
account name. Approval requires a verified account, CSRF token, pending preview, and the exclusive
`authenticated` pairing state. A successful approval enters a dedicated success screen; pending
details and registration/passkey/approval controls are removed, and Mobile/RockCast-specific return
guidance plus an account-centre link are shown. Reloading an approved or consumed request resolves
to a terminal screen because lookup no longer returns a pending preview.

Verification: all eight web UX regressions, TypeScript typecheck/lint, Vite production build,
`cargo fmt --check`, strict all-target/all-feature Clippy, and all available Rust tests pass. Six
disposable PostgreSQL tests and six credential/asset-dependent live tests remain intentionally
ignored. OpenAPI and server behavior were not changed; staging/manual browser smoke was not run.

## HTTP transport refactor

The HTTP module is now a thin public facade. Route handlers and transport logic live in
`src/http/endpoints.rs`, while shared application state and anonymous admission controls live in
`src/http/state.rs`. Runtime behavior and the public API are unchanged.

Verification after the refactor: `cargo fmt --check`, `cargo clippy --all-targets --all-features
-- -D warnings`, and `cargo test` passed (92 unit tests plus regular integration suites; external
PostgreSQL, LLM, SpeechKit, and ONNX cases remain ignored behind their explicit gates).

Local Cargo concurrency is capped at two jobs via `.cargo/config.toml` to reduce CPU and memory
pressure during builds; acceptance checks in this run used explicit `--jobs 1` sequentially.

## Future device-control roadmap (planned, 2026-09-02)

## DC-007 — device-control connection registry and presence (complete, 2026-09-02)

`GET /api/v1/devices/connect` now authenticates only the existing native Bearer session before
WebSocket upgrade. It runs the bounded v1 hello/welcome/register handshake and derives all account
and device identity from `DeviceControlPrincipal`. A process-local, per-user registry publishes
bounded owner-scoped presence history and snapshots. Registration makes a device online; server
heartbeats update server-observed activity and a 60-second TTL produces one offline transition.
Each reconnect has a fresh connection ID. Registering a newer connection atomically replaces the
old generation; stale cleanup is guarded by connection ID and cannot remove the new connection.
The transport uses typed envelope and payload DTOs for hello, register, heartbeat and every server
reply; the register manifest stays only a bounded opaque object until DC-008 defines its semantics.

The router's graceful-shutdown path broadcasts a controlled close to live control sockets; their
registry cleanup remains generation-guarded. Existing owner-authorized device revoke paths also
remove the active connection with reason `revoked` after durable revocation succeeds.

This is deliberately not DC-008 or DC-010: manifests/state/telemetry/commands are neither stored
nor forwarded, and no public controller directory or subscription endpoint exists. Local WebSocket
transport tests cover native 401/503 before upgrade, handshake, identity injection, reconnect,
heartbeat/TTL, malformed/binary/timeout handling, transport/graceful cleanup and shutdown.

## DC-006 — control-plane native authentication foundation (complete, 2026-09-02)

`device_control_auth` reuses the existing native-session lookup rather than creating a control
credential, device table, pairing flow, or renewal path. A bounded `Bearer` access token resolves
only through active native sessions into a server-derived `(user_id, device_id)` principal. The
PostgreSQL lookup now additionally requires that the resolved device belongs to the session owner;
expired, unknown, revoked, malformed, legacy, administrator, and browser credentials do not
produce a principal. Lookup failure is distinct and retryable (`Unavailable`), without revoking a
device or altering its durable secret/binding.

`http::authenticate_control_ingress` is the reusable header extractor used by DC-007. It maps
invalid credentials to a generic 401 and storage failures to a retryable 503 before upgrade.
`POST /api/v1/auth/device-session` remains the sole access-token renewal flow, and the future Home
Assistant integration remains a separate credential type.

Verification: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and
`cargo test` passed (120 library tests, all regular suites). The four OpenAPI contract tests passed
within the full suite; PostgreSQL, live provider, and ONNX opt-in tests remained ignored because no
disposable `TEST_DATABASE_URL` was configured.

## DC-005 — device-control persistence foundation (complete, 2026-09-02)

Migration `0021_add_device_control_persistence.sql` adds owner-linked manifest, current
capability/entity/surface, latest device/entity state, and bounded command-idempotency tables.
All rows refer to the existing `devices.id`; no HTTP/auth/runtime wiring, provider identity,
telemetry history, pairing, or device-secret model was added. Manifest replacement tombstones
omitted projections and command pruning retains terminal records for at least 24 hours.

The `DeviceControlStore` and `PostgresDeviceControlStore` preserve current-only state (no sensor
history), revision outcomes, active-owner/revocation filtering, safe tombstone revival, and the
24-hour command idempotency/retention boundary. The contract remains transport-only: no route,
authentication wiring, presence registry, provider adapter or command execution was introduced.

Verification: a separately named local Compose project supplied a loopback-only disposable
`TEST_DATABASE_URL`; the focused ignored PostgreSQL case covered migration, populated account/device
ownership, manifest replacement/revival, latest snapshots, command duplicate/result/pruning,
constraints and revocation. The container, network and named volume were removed afterwards.

The planned architecture and ordered backlog are stored in
`docs/roadmap/device-control-rockcast-esp32.md` and
`docs/roadmap/device-control-tasks.md`. They now cover synchronous and asynchronous
speech output, durable server-side operations, timers, a read-only weather provider,
TTS/audio delivery, and allowlisted device actions in addition to RockCast, ESP32
sensors/displays/voice, and Home Assistant. This is planning documentation only: no
device-control endpoint, scheduler, weather provider, TTS path, or asynchronous delivery
is implemented by this change.

The roadmap reuses the implemented account-owned `devices`, pairing requests, durable
device secret, native access-session renewal, `GET /api/v1/devices`, and device revocation.
It does not introduce a second device table, pairing flow, or RockCast machine credential;
new control-plane persistence is linked to the existing `devices.id`.

Verification for this documentation update: embedded roadmap JSON examples and the
continuous DC-000 through DC-038 task sequence were validated; `cargo fmt --check`,
strict all-target/all-feature Clippy, and `cargo test` passed. The regular suite
included 113 library tests and the listed binary/integration suites; external
PostgreSQL, Yandex, SpeechKit, and asset-dependent tests remained ignored.

## DC-008 — manifest and latest-state ingress (complete, 2026-09-03)

The native control socket now accepts typed, validated `DeviceManifest`, complete device-state,
device-state delta, and entity-state payloads after DC-007 registration. Production routers share
the existing PostgreSQL pool with `PostgresDeviceControlStore`, preserving owner/active/revoked
checks and DC-005 manifest tombstones; offline routers retain no durable state. Accepted latest
snapshots and entity values enter an account-scoped bounded internal broadcast hub. Slow receivers
are lossy (`broadcast::Lagged`) and cannot block a provider connection. Entity freshness is derived
at server time from received/stale timestamps and unknown or removed entities are rejected rather
than fabricated as zero values.

Full snapshots are required before heartbeat; replay is idempotent, and gaps/conflicts request a
full resync. This intentionally excludes the DC-009 command router and DC-010 public
directory/subscription API. Verification: `cargo fmt --check`, strict Clippy, `cargo test` (130
library tests and regular suites), OpenAPI fixture tests, and `git diff --check` passed.
PostgreSQL integration tests were not run because no disposable `TEST_DATABASE_URL` was supplied.
## TOOLCHAIN-001 — 2026-09-30 — Rust 1.98.0

CI and the pinned Docker builder now target Rust 1.98.0. `cargo fmt --check`, strict Clippy, and
`cargo test` pass with Rust 1.98.0. PostgreSQL and billable external-provider tests remain ignored
under their existing environment gates.

## Pairing with an active browser session — 2026-10-02

A valid browser cookie and refreshed tab-local CSRF proof now allow explicit approval of the QR-linked device without a second passkey ceremony. The one-time pairing secret, verification phrase, request expiry, account ownership, trusted-origin checks and explicit approval remain required. Missing or expired browser sessions still require passkey sign-in. The older two-minute passkey gate documented above has been superseded for pairing only; account deletion retains its separate fresh-passkey requirement. Web regression tests (15/15), typecheck, production build, cargo fmt, strict Clippy and cargo test passed. The disposable PostgreSQL integration case covering an aged passkey and valid session was updated but not run because TEST_DATABASE_URL is not configured. The deployed site has not been changed.

## Frontend redesign plan — 2026-10-02

A user-facing implementation plan and three conceptual HTML mockups are stored in `docs/frontend-redesign-plan.md` and `docs/mockups/`. They cover desktop/mobile catalog and persistent player plus mobile QR pairing. This change is documentation and design assets only; none of the redesigned screens has been implemented or deployed. The existing local pairing-session change remains separate. Next step: implement the P0 stages against real UI state and verify in desktop/mobile browsers.

## Mockup file encoding correction — 2026-10-02

The three conceptual frontend mockups are now standalone HTML documents with an explicit UTF-8 charset and BOM, so Russian text renders correctly when opened locally in Windows. This is an asset-format correction only; runtime UI remains unchanged.

## Frontend plan sequence — 2026-10-02

The frontend redesign plan now contains seven ordered implementation steps with exit criteria; the mockups and runtime state are unchanged.

## Frontend baseline — 2026-10-02

The redesign plan now records browser-observed desktop/mobile findings and code-only pairing findings in a scenario table. Stage 1 is partially complete: the QR flow and failure/expiry outcomes have not been exercised end-to-end on a phone. The existing local pairing-session change remains undeployed.

## Frontend redesign stage 2 — 2026-10-02

The cabinet shell now has four sections (Эфир, Избранное, История, Устройства), one header search wired to the existing search state, catalog-only genre presets, compact desktop/tablet side navigation, and mobile bottom navigation. Static relay/sync indicators, the duplicate catalog search, and the always-visible device column are removed. The player remains mounted outside section content.

Verified in a local browser with fixture station/account data at 390×844, 800×1000, and 1440×900: search, first station, section navigation, and player controls remained visible without horizontal overflow or navigation overlap. A local WAV played continuously through all four sections (`paused=false`, advancing `currentTime`). Web typecheck/build and 15/15 web regression tests passed. `cargo fmt --check`, strict Clippy, and `cargo test` passed sequentially. Disposable PostgreSQL and external-provider tests remained ignored by their environment gates.

Current limitations: this was a local fixture browser run, not a live authenticated account or external radio stream; stage 1 QR phone outcomes remain unverified. Next step is stage 3 catalog/favorites/history work, separately from this shell change.

## Frontend redesign stage 3 — 2026-10-02

Catalog cards and table rows now expose named play and favorite controls, available tags, country, language, codec, and rounded bitrate. Missing metadata has a neutral label; repeated station names retain their distinguishing metadata. The favorites list and its header count both follow the same saved station IDs, including a neutral placeholder when station details are unavailable. History prefers synced station data or recorded names and uses a neutral fallback. Search submission and retry issue a new request even for the same query; existing search and genre controls remain in place.

Verified with the local authenticated browser fixture: search/clear, genre selection/reset, grid/table, play attempts from both views, favorite add/remove and count 1→0, history transition, empty search result, missing metadata, and error followed by successful retry. The fixture has no playable audio stream, so external playback was not verified. `pnpm typecheck`, `pnpm test` (16/16), `pnpm build`, `cargo fmt --check`, strict Clippy, and `cargo test` passed sequentially. Disposable PostgreSQL and live provider tests remained ignored by their environment gates. Stage 4 player work has not started; next step is stage 4 when requested.

## Yandex Home restored to redesign scope — 2026-10-02

Desktop/mobile mockups now include a Devices view with Yandex Home and illustrative connection, loading, empty, error and expired-access states. Stage 6 explicitly retains OAuth connection/return, sensor data, refresh and confirmed disconnect. Production frontend code was not modified; real OAuth/sensor checks remain unverified.

## Frontend redesign stage 4 — 2026-10-02

The persistent player was rebuilt around the same single cabinet-level audio element and stream/now-playing/SSE APIs. The desktop panel shows station, a truthful status badge (В эфире / Подключение / Пауза / Ошибка), track title or honest fallback, previous/play/pause/next, codec and bitrate only when actually reported, volume, and favorite. At ≤900 px the deck wraps into a two-row block: station and track/status on top, volume plus a 48 px play control below; it sits flush above the mobile bottom navigation and `cabinet-layout` reserves 210 px of scroll space so list and footer stay reachable. Status changes are announced via `aria-live="polite"`, and a stream failure always offers a «Повторить» action that fully reloads the stream URL. Fabricated indicators (LIVE ICY, DIRECT RELAY, CAST: RockCast, fallback 320 KBPS) were removed, and the cabinet no longer writes a status placeholder into the track title.

Verified with the local harness (`--stage4`: endless WAV drip streams, a slow-start station, a permanently failing 503 station, SSE metadata, now-playing snapshots) in a real browser at 390, 800, and 1440 px: start, pause/resume, buffering indicator, stream error plus retry (frame-level trace showed connecting → network reload → error with no false «В эфире» flash), next/previous station, volume applied to the audio element and persisted in localStorage, favorite toggle, and section switches across all four sections keeping playback continuous (advancing `currentTime`, single audio element). Screenshots of playing, buffering, and error states were visually inspected; no overlap with the list or bottom navigation and no horizontal overflow. `pnpm typecheck`, 17/17 web regression tests, `pnpm build`, then `cargo fmt --check`, strict Clippy, and `cargo test` passed sequentially.

Current limitations: playback was verified against the local fixture WAV streams, not a real external radio stream, so real-radio audibility remains unverified; a live authenticated account was not used; browser console output was not collected (the in-app browser tooling exposes no console listener). Stage 5 (QR pairing page) has not started; next step is stage 5 when requested.

## Frontend follow-up stages — 2026-10-02

The user reports the deployed redesign works. Stages 8 (infinite list loading) and 9 (browser voice search) are now planned in docs/frontend-redesign-plan.md. Existing search pagination and voice streaming contracts were inspected; browser voice auth/audio compatibility is explicitly a prerequisite, not assumed implemented. These stages are planning only.

## Browser microphone policy fix — 2026-10-02

The live HTTPS response was verified to send `Permissions-Policy: camera=(), microphone=(), geolocation=()`, which blocks getUserMedia before the browser can ask for permission. Both Caddy templates now allow microphone=(self), retaining camera/location denial and excluding other origins. A deployment-template regression check covers the policy. Deployment tests, cargo fmt, strict Clippy and cargo test passed. Fix commit 8c1f818 was pushed and deployed through deploy/ops-001-d.ps1 with readiness=passed; the public page now sends microphone=(self), and /health/ready returns HTTP 200. Real microphone capture remains for the user to retry after reloading the page.
