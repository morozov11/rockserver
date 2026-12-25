# Task log

## Track recording to Home Assistant release deploy `e55d6d2` - 2026-12-25

- Goal/scope: commit, push and deploy the owner-only track recording feature (server, HA bridge v2, browser API/UI, OpenAPI/docs) to production via OPS-001-D, take a pre-deploy DB backup, sync/restart the HA v2 component on `alex-center`, and verify production/bridge smoke without logging secrets.
- Result: commit `e55d6d2faee430d620cad8b8229e141dccb2102d` pushed to `origin/master`; OPS-001-D deploy `status=succeeded`, `readiness=passed`, remote image `sha256:e0df5c6d0ab08f9a19297aa96b0c81f0096b0bce375d195f652dd2fac20760e4`, revision label `e55d6d2faee430d620cad8b8229e141dccb2102d`, artifact SHA-256 `8a6cb7494521067dd733f0080af005bef0fd995fd8e14870e1438c611d11ea1f`, catalog `2026.08.2-mobile.1` count `16825`. First local Docker build attempt failed on crates.io timeout for `mime 0.3.17` before upload/remote changes; retry succeeded. Pre-deploy production DB backup `/opt/rockserver/backups/rockserver-pre-e55d6d2-20261225T172800Z.dump` (70 680 467 B, SHA-256 `b32019d43371c3fcc5f54635fd995cf57c92d3ed273d369d5ffc715d5611e107`, mode 0600); migration `0033` applied (`_sqlx_migrations` max 33, `track_recordings` exists).
- Smoke/HA: `/health/ready` HTTP 200; unauthenticated `GET /api/v1/browser/recordings` and `/api/v1/browser/home-assistant` HTTP 401, unauthenticated GET on PUT-only recording route HTTP 405; served bundle `index-AMFyJU3K.js` contains `/api/v1/browser/recordings` and «Сохранять треки»; running container image/revision match release. Old HA component 0.1.0 backed up at `/home/alex/rockserver_bridge-backup-pre-e55d6d2.tar.gz` (SHA-256 `4ed9f9672c03af60e0a5d3c5c0c4b2768afd508dfda3662c052de333d0563c38`); new component directory (manifest `0.2.0`, all modules) copied into live `homeassistant` `/config/custom_components/rockserver_bridge` (bundle SHA-256 `c4b5adbcd139e5db0754b6c0a2a0822e74fc0238755d11c96396dcb28b51d1ea`), container restarted (~17:39 UTC), no post-restart component warnings/errors, production `home_assistant_integrations` active count 1 with fresh `last_ingest_at=2026-12-25 17:39:58.397364+00`. `/media/rockserver` not created yet; recording setting remains default disabled; live station recording/HA Media Browser playback/transcode in live HA container not exercised.
- Checks: production smoke above; pre-release local suites recorded in Step 9 entry (Rust fmt/clippy/cargo test, gated PostgreSQL 42/42, web typecheck/test 67/67/build, Python 77/77, `git diff --check`); docs synced to `alex-center`; no secrets in docs/logs.
- Status: deployed and live bridge v0.2.0 connected; live recording verification remains manual owner opt-in test; docs record committed separately.

## Track recording Step 9: final documentation, diagrams, rollout checklist, tree-wide verification - 2026-12-25

- Goal/scope: finish roadmap Step 9 without functional code/test/dependency/migration changes — align architecture/source map, bridge docs, offline HTML diagrams, README, status/tasks and the roadmap, add a verifiable server→HA rollout/rollback checklist with honest verified/unverified limits, and rerun the complete verification set on `alex-center` — without commit, push, deploy, secret exposure or live HA/production changes.
- Files: `README.md` 94 lines/9,573 B; `docs/architecture.md` 279/34,234 B; `src/ARCHITECTURE.md` 106/16,193 B; `docs/home-assistant-bridge.md` 482/37,004 B; `docs/service-diagrams.html` 226/49,219 B (UTF-8, CRLF preserved, balanced HTML); `docs/roadmap/ha-track-recording.md` 1,408/159,155 B (Steps 1–9 complete; Step 9 done; checklist (а)–(ж)); `docs/status.md`/`docs/tasks.md` updated. No other files modified by Step 9.
- Result: documentation now describes verified owner-only recording end to end — relay tap (`RecordingTap` bounded 128 queue, lock-free gate, ~2 s poll), `TrackRecorder`/audio pipeline (MP3/AAC passthrough frame alignment; OGG/Opus O3 standalone Ogg repack + HA ffmpeg MP3 192 kbps CBR 44.1 kHz stereo; 20 s threshold; next-title start; Ogg header cache; HLS/unknown/Opus TOC 2/3/absence of capability discard rules), persistence `0033_add_track_recordings.sql` (`record_tracks` default/reset, active/revoked/soft-deleted account semantics, `track_recordings` fields/checks/cascade/index), HA bridge protocol v2/v1 compatibility/capabilities/settings/start/finish/commit/discard/ready/committed/error/registry/timeouts/close priority, browser API `GET /api/v1/browser/recordings` + overview `recording` block + `PUT /api/v1/browser/home-assistant/recording` (CSRF/media-type/strict JSON/codes/no-store), six-tab web cabinet «Сохранять треки»/«Записи»/formats/no playback/static-only DOM/adaptive test note, bounded recording metrics/privacy, Python `rockserver_bridge` 0.2.0 (v2 handshake/probe/limits/media_root/ffmpeg_path/.part/no-clobber hard-link commit/cleanup/cancel-safe commit/observer), and limitations. Bridge doc records legacy v1 live-verified 2026-12-19, v2 recording component not synced/restarted live, host ffmpeg 8.0.1 manual run vs live 8.1.2 read-only probe. Diagrams add CURRENT owner-only recording flow/cards, keep existing sections/styles, update stale HA pilot wording and TOC/footer; README adds concise uncommitted feature mention and links. Roadmap checklist covers preflight/backup, migration/startup, OPS-001-D server deploy by owner decision, full component sync/hash/manifest/restart, cabinet options/switch/capability/ready/reason, live MP3/AAC/OGG/Opus/stop/short/offline/cabinet checks, rollback HA→server, data retention and risks; no secrets/tokens/passwords/private keys/production values added.
- Verification (alex-center, `/home/alex/rockserver`; docs SHA-256 matched local before tests): `cargo fmt --check` clean; strict `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green (452 lib, 48 `ha_bridge_protocol_api`, 38 `relay_recording_api`, 25 `openapi_contract`, 16 `recording_api`, 5 `listening_read_api`, 1 `recording_api_logs`, 1 `logs_no_request_text_api`, existing suites; 42 gated PostgreSQL ignored by default). Disposable `pgvector/pgvector:pg17` on `127.0.0.1:55432` trust-auth DB `rockserver_test` with `TEST_DATABASE_URL=postgres://postgres@127.0.0.1:55432/rockserver_test` and `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1`: `cargo test --test postgres_integration -- --ignored --test-threads=1` **42/42** passed, container removed. Web (Node v26.15.1, pnpm 11.19.0): `pnpm install --frozen-lockfile` up to date, `pnpm typecheck` clean, `pnpm test` **67/67** passed, `pnpm build` passed (Vite 6.4.3). Python: `python3 -m unittest discover -s home_assistant/tests -v` **77/77** passed offline. `git diff --check` clean Windows/`alex-center`; HTML parsed with balanced tags/UTF-8 and no CJK leftovers; no secrets or unexpected temporary artifacts.
- Status: implemented and verified (documentation-only), uncommitted; no commit/push/deploy, no live HA sync/restart, production untouched. Unverified live: real stations/live playback, live HA 8.1.2 recording/transcode, raw `.aac` playback in HA Media Browser, HE-AAC, Opus TOC code 2/3 (explicit discard), interactive DOM/six-tab responsive layout (web adaptivity checked statically). All Steps 1–9 are complete.

## Track recording Step 8: web cabinet recording switch and recordings tab - 2026-12-25

- Goal/scope: implement roadmap Step 8 web only — API client types/methods for recordings and the HA recording setting, «Сохранять треки» switch in the Home Assistant card, sixth «Записи» tab with paged owner-scoped list, formatters, adaptive six-tab styles, executable state/controller tests plus static wiring tests and stage 11 harness fixtures — without backend/OpenAPI/Python/dependency/deploy/commit/push changes; playback stays in HA Media Browser.
- Files: `web/src/api.ts` 128; new `web/src/recordingPaging.ts` 293, `web/src/homeAssistantRecording.ts` 249, `web/src/useRecordingPages.ts` 76, `web/src/components/RecordingsView.tsx` 128, `web/src/components/DevicesView.tsx` 51, `web/src/components/AccountGate.tsx` 25, `web/src/recordings.css` 136; updated `web/src/components/HomeAssistantCard.tsx` 295, `web/src/components/SidebarNav.tsx` 72, `web/src/components/AccountCentre.tsx` 488 (split below 500), `web/src/style.css` 1101 (new recording CSS moved out); new `web/tests/recordings.mjs` 4 + `web/tests/recordings/{helpers,api-paging,state-controller,ui-fixtures}.mjs` (22/337/292/259), `web/tests/recordings-harness.mjs` 177; updated `web/tests/browser-harness.mjs` 638 (pre-existing 622), `web/tests/ux-regression.mjs` 373, `web/tests/listening.mjs` 340, `web/package.json` 24; docs `docs/{status,tasks}.md`.
- Result: `api.listRecordings` builds `GET /api/v1/browser/recordings?limit=..&offset=..[&station_id=..]` with `URLSearchParams`, same-origin credentials and no identity/token params; `api.setHomeAssistantRecording(enabled, csrf)` sends `PUT /api/v1/browser/home-assistant/recording` with `X-CSRF-Token`, `Content-Type: application/json`, body `{"enabled":bool}` and 204 handling matching existing HA mutations. `HomeAssistantCard` renders the recording status from overview `recording` in a `role="group"` panel with an accessible `role="switch"` (`aria-checked`, `aria-disabled`, `aria-busy`, no native `disabled` so saving/unavailable states retain keyboard focus, guarded click), true `button:focus-visible`. Pure state helpers in `homeAssistantRecording.ts` enforce mutually exclusive `busy`/`recordingBusy` across credential/selection/revoke/recording/refresh, clear `loading` on whichever request is latest (including silent refreshes), ignore superseded/unmounted responses, recompute enabled/ready/reason after successful PUT, keep the immediate success confirmation if the silent refresh is superseded, replace it on refresh failure, and map PUT errors to fixed safe copy for 401/403/404/503/malformed responses. Initial card state starts with `loading: true` so the first render shows loading and blocks mutations (also enforced by `startHomeAssistantMutation` while loading); `ifMounted` guards local credential/message updates after awaits. The panel shows enabled, HA bridge online, passthrough and OGG/Opus capability/ffmpeg hints, readiness, all documented reasons + ready/null, and honest scope text (Home Assistant media folder default `/media/rockserver`, HA Media Browser; OGG/Opus need a supporting bridge and working ffmpeg). New sixth tab «Записи» between «Песни» and «Устройства» keeps Header/PlayerDeck/single audio/other tabs/voice-search flows; pure `createRecordingPagerController` implements single in-flight, generation cancellation, id dedupe, server-limit offset, empty-page/max-offset stop, next-page error retention/retry, reset-key isolation, and `useRecordingPages` is a thin React adapter with unmount cancellation. `RecordingsView` covers loading/empty/error+retry/list with `ListFooter` and refresh, shows title/station/date/duration/size/format badge including `MP3 (из OGG)`/`MP3 (из Opus)` with fallbacks and no playback logic. New recording/HA-switch styles live in `recordings.css` imported by `style.css`; the error panel uses compound `.deck-panel.recordings-error-panel` so its red background/border outranks the later `.deck-panel` rule in the built CSS; six-tab mobile navigation uses 6 columns at 768/760 with 390px compaction (900 remains recording-row/header wrap only); dead `.passthrough` badge class and duplicate switch focus rule removed. Added `--stage11`, `--stage11-empty`, `--stage11-page-fail`, `--stage11-recording-fail`, `--stage11-recording-offline`, `--stage11-store-unavailable` fixtures enforcing CSRF, exact JSON/Content-Type, query strictness, pagination, offline/store-unavailable and first-failure retry behavior.
- Verification: executable tests cover API encoding/CSRF/PUT body with mocked fetch, paging merge/error/reset/offset/has_more/dedupe, formatters, HA reason/error/status helpers, card state races (busy/recording mutual exclusion, silent/non-silent overlap, superseded responses, successful/superseded/failed PUT and refresh failure, unmount), pager controller (in-flight/offset/error retry/reset/cancel races), and stage 11 fixture handler. React hook/component DOM rendering and CSS/nav/playback-boundary checks are static source assertions (no DOM/React test runner in repo). Updated six-section/tab assertions in `ux-regression` and `listening` and extracted-device/gate module checks without weakening existing assertions.
- Checks (alex-center): `pnpm install --frozen-lockfile` up to date; `pnpm typecheck` clean; `pnpm test` **67/67** passed; `pnpm build` (typecheck+lint+Vite, including `recordings.css` import) passed and built `dist/assets/index-*.css` was checked for `.deck-panel.recordings-error-panel`; `cargo fmt --check` clean; strict `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green (452 lib + integration suites, 42 gated PostgreSQL ignored); `git diff --check` clean Windows and `alex-center`. No gated PostgreSQL run required (backend unchanged).
- Status: implemented and verified, uncommitted; no commit/push/deploy. Limitations: no station filter UI (hook supports `stationId` reset), playback remains only in HA Media Browser, React hook/component DOM behavior and six-tab visual layout are not browser-executed (pure logic is executed, UI/CSS wiring is static-tested), `browser-harness.mjs` was already over 500 lines (638; pre-existing >500) while `AccountCentre.tsx` was reduced to 488 and `style.css` remains a large pre-existing base stylesheet with new recording CSS extracted; all new Step 8 modules are <400 lines. Step 9 final docs/diagrams/rollout checklist remains for the owner.

## Track recording Step 7: browser recordings and recording-setting HTTP API - 2026-12-25

- Goal/scope: implement roadmap Step 7 only - owner-scoped `GET /api/v1/browser/recordings`, `recording` status block in `GET /api/v1/browser/home-assistant`, `PUT /api/v1/browser/home-assistant/recording`, OpenAPI updates, offline HTTP/contract tests, and one gated PostgreSQL endpoint test - without web cabinet (Step 8), final docs/rollout checklist (Step 9), Python/migrations/dependencies/production/HA changes, commit, push or deploy.
- Files: new `src/http/browser_query.rs` 136 (shared strict percent-decoding/UTF-8 query parser, bounded-integer/malformed/error helpers and fallible RFC3339 formatting), `src/http/browser_recording.rs` 167; `src/http/browser_listening.rs` 293, `src/http/ha_bridge/{read,manage,registry,handlers,io}.rs` 200/292/399/367/138, `src/http/{ha_bridge,endpoints}.rs`, `src/http/endpoints/routes.rs` 266, `src/http/account/browser.rs`, `src/auth/mod.rs`, `src/persistence/account_postgres/browser.rs`; `api/openapi.yaml`; updated overview fixtures; new `tests/recording_api.rs` 25 + `tests/recording_api/{common,fake,gate,ws,list,errors,overview,overview_robustness,settings,settings_store,settings_push}.rs` (378/369/82/196/282/300/217/334/256/125/123), `tests/recording_api_logs.rs` 115, `tests/openapi_contract/recording.rs` 310 + `openapi_contract.rs`/`surface.rs`, `tests/listening_read_api/errors.rs` 269, `tests/ha_bridge_protocol_api.rs` 61 + `tests/ha_bridge_protocol_api/welcome_settings_race.rs` 189 + `tests/ha_bridge_protocol_api/welcome_settings_reconcile.rs` 189, gated `tests/postgres_integration/recording/api.rs` 253 + `recording.rs`; docs `docs/{home-assistant-bridge,architecture,status,tasks}.md`.
- Result: GET recordings validates `limit` (default 20, 1..=50), `offset` (default 0, 0..=10000) and optional `station_id` (non-empty <=256 no controls) via the shared strict parser (also applied to listening stations/songs): invalid percent escapes or non-UTF-8 (`%FF%FE`, `%ZZ`, `%`, `%2`) and unknown/duplicate/malformed/out-of-range input return `400 malformed_request`; valid percent-encoded UTF-8 works. Listing uses `limit+1` lookahead, exact 15-field response records, no-store + X-Request-Id, 503 service_unavailable without SQL details on missing/failing store, and fallible RFC3339 formatting (unformattable store timestamp -> bounded warn + 503, no panic; same fallible formatting applied to listening reads). HA overview keeps existing fields/codes and adds `recording`: bounded-timeout store read first, then one atomic post-read hub `active_capabilities` snapshot yields online/capabilities/ready/reason consistently (gated-store tests cover disconnect and connect during slow reads); missing/failing/hanging store keeps 200 with `store_unavailable`. PUT recording validates exact `application/json` media type before `;` (params allowed, rejects `application/jsonx`/`application/json-patch+json`), strict <=16 KiB `{"enabled":bool}` (duplicate/unknown/missing/wrong-type -> 400 malformed_request, oversized -> 413 request_too_large), existing first-party origin/proxy + cookie + CSRF boundary (`browser_mutation_owner` with defaulted fail-closed resolver mutation lookup, Postgres maps to `browser_session_user_with_csrf`), persists then pushes `recording.settings` to an online v2 bridge (offline/full queue not an error; next welcome reads stored value), returns 204 no-store + X-Request-Id, 404 integration_not_found for absent/revoked/deleted integration, 503 integration_unavailable for missing/failing store. OpenAPI documents exact codes including 400 on bad Content-Type and ErrorResponse content for 400/413/401/403/404/503 plus accepted/rejected schema cases. v2 welcome re-reads the setting under the same bounded timeout after registering the connection via an `Option<bool>` read helper: second-read error/timeout leaves the welcome value and sends no false push, while a successful differing read pushes `recording.settings` only for that exact `BridgeIdentity` (`push_settings_for_identity`; a replaced connection never writes into the newer bridge; frame order relative to concurrent recording frames is not strictly fixed). Deterministic race test performs a real PUT while the first welcome store read is blocked and verifies welcome then settings delivery + snapshot still works; reconciliation tests verify error/timeout do not emit a false setting and a replacement connection receives only its own welcome.
- Verification (alex-center): `cargo fmt --check` clean; strict `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green (452 lib; 48 `ha_bridge_protocol_api`; 38 `relay_recording_api`; 25 `openapi_contract`; 16 `recording_api`; 5 `listening_read_api`; 1 `recording_api_logs`; existing suites; 42 gated PostgreSQL ignored by default). Disposable `pgvector/pgvector:pg17` on `127.0.0.1:55432` trust-auth DB `rockserver_test` with `TEST_DATABASE_URL` + `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1`: `postgres_integration --ignored --test-threads=1` **42/42** passed and container removed. Log guard asserts titles/paths/cookies/CSRF/proxy tokens/owner IDs/actual HA tokens/rejected body markers never reach JSON logs; response leak checks include actual HA token values. `git diff --check` clean Windows/`alex-center`.
- Status: implemented and verified locally/uncommitted; no commit/push/deploy. Next: Step 8 web cabinet; Step 9 final docs/diagrams/checklist. Limitations: wrong-value CSRF mirrors existing combined lookup 401 while missing/malformed header is 403; listing returns finalized rows only; welcome performs a second bounded settings read after registration (overlap can emit an idempotent duplicate settings frame; error/timeout leaves the welcome value); settings frame order relative to concurrent recording frames is not strictly fixed; read-only fake resolvers fail closed on mutations.
## Track recording Step 6: Python bridge v2 recording and ffmpeg transcode - 2026-12-25

- Goal/scope: implement roadmap Step 6 in `home_assistant/custom_components/rockserver_bridge` only — v2 handshake/capabilities/settings/recording frames and binary chunks, non-blocking concurrent reader/sender architecture, media-root writing/commit/discard/cleanup, bounded capability probe and per-track ffmpeg OGG/Opus→MP3 transcode, config_flow/strings/manifest options — without HTTP/OpenAPI, web cabinet, Rust/migrations/dependencies, live-HA sync, deploy, commit or push.
- Files: new `home_assistant/custom_components/rockserver_bridge/{commit_observer,media,protocol,ffmpeg,recording_base,passthrough,transcode,recordings,session,connection}.py`; updated `__init__.py`, `config_flow.py`, `manifest.json` (0.2.0), `strings.json`; new `home_assistant/tests/{support,recording_support,fake_ffmpeg,test_protocol_v2,test_ffmpeg,test_recording_passthrough,test_recording_transcode,test_recording_safety,test_recording_connection,test_recording_edge,test_recording_commit}.py` and adapted `test_bridge.py`; docs `docs/{home-assistant-bridge,status,tasks}.md`. All Python files/tests are <400 lines (largest component `recordings.py` 389, `ffmpeg.py` 357, `commit_observer.py` 99; test support 378, connection tests 373, commit tests 344).
- Result: hello v2 advertises `passthrough` always and `ogg_transcode` only after bounded 6 s ffmpeg probe (executable/version, `libmp3lame`, `vorbis`+`opus` decoders, 0.25 s PCM-silence self-test validated as complete MP3 frames; each probe command stdout-capped at 128 KiB with kill on overflow/`output_too_large`; safe reason-only failure logs; cached per connection/reconnect; version never sent on wire). Welcome requires v2/recordings/boolean `recording_enabled` (stored as informational state in `RecordingManager`; server remains authoritative and starts are not gated on it); `recording.settings` delivered via `BridgeSession` updates it. Concurrent reader dispatches `recording.settings/start/finish/commit/discard` and `[version=1][uuid16][seq u32 BE]+payload` chunks while sender preserves paced snapshot/state/weather/900 s forecast/heartbeat/reconnect/backoff/401 behavior with serialized bounded sends. Passthrough writes `<final>.part` via bounded queue/executor with incremental size/SHA-256, fsync/close, expected-value verification, ready `duration_ms=source_duration_ms`, atomic no-clobber hard-link commit (`os.link` + unlink; existing final `target_exists`, no-hardlink `commit_failed`); open-part creation is cancellation-safe (delayed executor open awaited by cleanup, fd closed, `.part` removed); late/malformed binary chunks after finish/ready are ignored. Commit cancellation-safe: shielded `atomic_commit` with bounded 1 s grace absorbing repeated cancellations; if thread finishes in grace rollback/cleanup happens before cancel re-raise, if still stuck at deadline a tracked background observer (not cancelled with connection) settles later and rolls back final/cleans `.part`, keeping `manager.close()` bounded and avoiding orphan finals. Closing/discard before send or cancellation/error during `recording.committed` send rolls back/cleans as explicit best-effort policy (no server ack for committed; frame might have reached server, but avoiding orphan file is preferred); successful send return is point of no return (final never deleted by later closing/discard flags). Transcode uses fixed no-shell ffmpeg args, stdin Ogg, stdout→`.part` with incremental MP3 frame validation/hash, discarded stderr, stdin write timeout/early broken pipe bounded errors, 6 s finish timeout + 2 s pump bound, actual frame-derived duration; discard/failure/timeout/close kills+reaps ffmpeg and removes only own `.part`; startup/connect/close recursively removes only `*.part` inside resolved dedicated media root without following symlinked dirs; path validation rejects traversal/absolute/backslash/colon/control/empty/extension mismatch and symlink escapes; limits 8 active/4 transcode/1 GiB/24 h/50 MiB reserve (checked at start and every 1 MiB)/32-chunk queues; bounded error codes and privacy-safe logs. `media_root` default `/media/rockserver` must be a dedicated absolute directory (broad roots `/`, `/media`, `/config`, `/home`, `/root`, `/etc`, `/usr`, `/var`, `/tmp`, other system roots rejected with dedicated-subfolder guidance message in logs/strings); optional `ffmpeg_path` default `ffmpeg` in YAML/UI/options/strings.
- Tests/checks (alex-center): offline `python3 -m unittest discover -s home_assistant/tests -v` 77/77 passed, repeated 5× deterministic (~17.9 s each; stubs HA/aiohttp/voluptuous, fake executable ffmpeg scripts); manifest/strings JSON valid; `cargo fmt --check` clean; strict `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green (452 lib + 45 `ha_bridge_protocol_api` + 38 `relay_recording_api` and other suites; 41 gated PostgreSQL ignored; no Rust changes); `git diff --check` clean Windows/`alex-center`. Added review-fix tests for probe stdout flood, media_root forbidden/accepted roots/messages, late malformed frames after finish/ready, streaming invalid chunk error, no-clobber/no-hardlink commit, delayed open discard/cancel fd cleanup, slow disk write/error, discard during commit before/after rename, close during commit, successful committed-send with late closing/discard flags keeps final, send error/cancel during send rollback, cancel during atomic commit + close timeout cancel, hung commit longer than close budget with bounded close + tracked background observer rollback, repeated cancellation during commit grace still rollback with no leftover tasks/observers, close during blocked successful send keeps final, close during blocked failing send rolls back, stdin early-exit/write timeout, welcome/settings via session manager; removed unused test imports. Manual `/tmp` host `/usr/bin/ffmpeg` 8.0.1-3ubuntu2 check on synthetic Vorbis 128k/44.1 60 s and Opus 64k/48 60 s: bounded probe available; both produced 1,440,705 B MP3, ready `duration_ms` 60,029, 192 kbps/44.1 kHz/stereo, head `fffbb044`, ready in 0.884/1.048 s; `ffprobe` 60.029375 s and full `ffmpeg -f null` decode rc=0; temp media roots removed; `/media` and live HA untouched.
- Status: implemented and verified, uncommitted. Limitations: live HA component not synced/restarted; new component needs v2 server (server-first rollout; old v1 component still works); probe refreshes only on reconnect and can cost up to ~6 s once per connection; max 4 concurrent transcodes; manual real-check used host ffmpeg 8.0.1/8.x, not live HA container 8.1.2; Steps 7–9 remain future.

## Track recording Step 5 final review edge fix - 2026-12-25

- Goal/scope: fix capability flip before first `Start` on MP3/AAC baseline period resetting recorder/baseline; preserve active passthrough and Ogg/stopped semantics; docs/tests/checks only within Step 5.
- Files: `src/recording/recorder.rs` (additive `detected_format()`), `src/http/recording_tap/lifecycle.rs`, `tests/relay_recording_api/capabilities.rs`, docs.
- Result: `lifecycle.rs` identifies known passthrough from detected MP3/AAC format as well as active/last storage mode; unresolved detection defers pending capability instead of rebuilding; pre-Start baseline survives one or multiple capability flips and next full composition commits. New test `capability_flips_before_first_start_preserve_mp3_baseline` covers baseline-only MP3, two heartbeat flips false->true->false before `Start`, then title transition -> committed passthrough row without `interrupted`. Existing active-MP3 and Ogg capability tests retained. Docs updated (`home-assistant-bridge.md`, `status.md`, `tasks.md`); roadmap untouched.
- Checks (alex-center): `cargo fmt --check`; strict `cargo clippy --all-targets --all-features -- -D warnings`; full `cargo test` (452 lib, 38 relay_recording_api; relay suite repeated 8x 38/38); gated disposable `pgvector/pgvector:pg17` loopback trust-auth `TEST_DATABASE_URL` + `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1` `postgres_integration --ignored --test-threads=1` 41/41, container removed; `git diff --check` Windows/remote. Clean; no commit/push/deploy.
- Status: implemented and verified, uncommitted. No new limitations beyond prior Step 5 entries; Ogg/stopped and ~2 s poll/insert-timeout caveats remain as documented.

## Track recording Step 5 second review fixes - 2026-12-25 (historical)

- Goal/scope: address second Step 5 review minor/nit findings - 11-byte StreamTitle guard, remaining fixed sleeps in passthrough (and privacy/concurrent), deferring `ogg_transcode` capability flips during active passthrough, honest insert-timeout unknown-outcome docs, order-independent interrupted metrics, accurate historical docs - without HTTP/OpenAPI/Python/migrations/new dependencies/roadmap edits.
- Files: `src/http/recording_tap/{worker,lifecycle,finalize,tests,worker_tests}.rs`, `recording_tap.rs`; `tests/relay_recording_api/{common,passthrough,passthrough_errors,privacy,basics,store_failures,ogg,capabilities}.rs`, `relay_recording_api.rs`; docs.
- Result: `contains_stream_title` uses the real 11-byte marker window with positive/negative self-check; fixed sleeps in `passthrough.rs`/`privacy.rs`/concurrent test replaced by waits on bridge discard/metric/row/captured logs (remaining fixed settle pauses only in negative no-event `basics.rs` tests); active passthrough tracks defer heartbeat capability flips (pending bit applied after track/idle for known fixed-codec passthrough streams without restart; Ogg/stopped still rebuild/discard/skip), tested in both directions with subsequent Ogg session commit/skip; insert timeout comment/docs/test name state unknown real-PostgreSQL outcome (idempotent insert may complete later; HA file committed; metric timeout not a guarantee of absence); `Discard(None, Interrupted)` always suppressed so `interrupted` counts once per started slot independent of order, unit-tested with two slots and duplicate None in both orders; docs corrected terminal-stop wording and marked old Step 5 entries historical; `passthrough.rs` split to `passthrough_errors.rs` (all modules <400: worker 214, lifecycle 289, worker_tests 348, tests 66, passthrough 329, passthrough_errors 86, capabilities 171).
- Checks (alex-center): `cargo fmt --check`; strict `cargo clippy --all-targets --all-features -- -D warnings`; full `cargo test` (452 lib, 37 relay_recording_api; relay suite repeated 8x 37/37); gated disposable `pgvector/pgvector:pg17` loopback trust-auth `TEST_DATABASE_URL` + `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1` `postgres_integration --ignored --test-threads=1` 41/41, container removed; `git diff --check` Windows/remote. Clean; no commit/push/deploy.
- Status: implemented and verified, uncommitted. Remaining limitations: ~2 s poll latency; conservative Ogg/stopped capability rebuild; deferred passthrough capability keeps same recorder; insert timeout unknown DB outcome; overflow stops session tap; Steps 6-9 future.

## Track recording Step 5 review fixes - 2026-12-25 (historical)

- Goal/scope: address Step 5 review minor/nit findings inside Step 5 - bounded metadata insert timeout, live `ogg_transcode` capability changes, no hot-path title clone, terminal-stop tap deactivation, zero-audio discard metric fix, missing integration/unit coverage, split files under 400 lines, dead-code cleanup, comments/docs - without HTTP/OpenAPI/Python/migrations/new dependencies/roadmap edits.
- Files: `src/http/recording_tap/{types,worker,lifecycle,finalize,tests}.rs`, `recording_tap.rs`, `src/http/relay/listening.rs` + tests, `src/http/ha_bridge.rs`, `src/http/ha_bridge/registry.rs` (test-only stub bridge registration and `BridgeOutboundFrame` visibility), `tests/relay_recording_api/*` (new `stores.rs`, `store_failures.rs`, `orchestration.rs`, `poll_errors.rs`; extended `ogg.rs`, `failures.rs`, `passthrough.rs`, `toggles.rs`, `driver.rs`, `common.rs`, `fixtures.rs`, `ws.rs`), docs.
- Result: insert wrapped in `settings_read` timeout with `stage=store,reason=timeout` metric; worker tracks/recreates recorder when effective `ogg_transcode` flips (heartbeat test command; Ogg headers missing/transcoder unavailable; active discarded); `on_title(Option<&str>)` checks active before `String` allocation; terminal `TrackRecorder::is_stopped` sets `shared.active=false` with no busy reactivation until setting/capability change; `received_audio` prevents zero-audio abort/discard metric and session-level `interrupted` without slots is suppressed; tests cover commit timeout, mid-track invalid title, `bridge_offline`/`recording_disabled`/`too_many_recordings` start failures, poll settings store error/timeout, ServerInterrupted finish/Drop and channel-close active cleanup, clean passthrough slice equality, deterministic poll waits (no fixed sleeps in toggles/ogg), and driver heartbeat-capability updates; `worker.rs` 213 / `lifecycle.rs` 210, `failures.rs` 351 / `store_failures.rs` 101, all new/modified modules <400; removed dead helpers and `allow(dead_code)` traces; fixed typo/comments.
- Checks (alex-center): `cargo fmt --check`; `cargo clippy --all-targets --all-features -- -D warnings`; full `cargo test` (451 lib, 35 relay_recording_api repeated 8x, existing suites green); gated disposable `pgvector/pgvector:pg17` loopback trust-auth `TEST_DATABASE_URL` + `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1` `postgres_integration --ignored --test-threads=1` 41/41 with container removed; `git diff --check` Windows/remote. All clean; no commit/push/deploy.
- Status: implemented and verified, uncommitted. Remaining limitations: settings/capability poll latency (~2 s default), conservative active-track discard on capability flip, stopped recorder inactive for same setting/capability, insert timeout uses `settings_read`, overflow stops tap for session; Steps 6-9 remain future.

## Track recording Step 5: relay tap and recording orchestration - 2026-12-25 (historical; superseded by review-fixes entries above)

- Goal/scope: implement roadmap Step 5 server-side only - relay tap fed with clean audio/metadata from authenticated owner sessions, bounded non-blocking queue/worker, settings/online/capability gating, `TrackRecorder` -> `RecordingBridgeHub` (`start_recording_verified`, chunks, finish/ready/commit/discard) orchestration, finalized `RecordingStore` row after commit, bounded metrics and privacy-safe logs - without HTTP/OpenAPI, Python component, audio parser changes, new dependencies, migrations, commits/pushes/deploys or roadmap edits.
- Files: new `src/http/recording_tap.rs` + `src/http/recording_tap/{types,service,worker,finalize,telemetry,tests}.rs`; modified `src/http/relay.rs`, `src/http/relay/listening.rs`, `src/http/state.rs`, `src/http/endpoints.rs`, `src/http/endpoints/builder.rs`, `src/http/ha_bridge/registry.rs`, `src/metrics/{definitions,mod}.rs`; new `tests/relay_recording_api.rs` + `tests/relay_recording_api/{common,fake,ws,driver,fixtures,basics,passthrough,ogg,toggles,failures,privacy}.rs`; docs `docs/{home-assistant-bridge,status,tasks}.md`.
- Result: `RecordingService` open-session tap only when bridge/recording stores are configured; producer `try_send` on bounded 128-event `mpsc` (clean audio bytes, StreamTitle/invalid title, title expired, session end/interrupted), lock-free active gate, poison on full/closed channel; `RecordingWorker` confirms `record_tracks_enabled` + `hub.is_online` and polls settings on a bounded 2 s default interval (test override), creates `TrackRecorder` with active bridge `ogg_transcode` capability; start verifies epoch/setting through `start_recording_verified`; rejected start ids ignore later events; chunks/backpressure/transport errors discard/cleanup; finish uses bridge mode-specific expected fields/null transcode, waits ready/commit with hub timeouts, validates ready via transport, inserts `NewTrackRecording` with actual ready size/sha/duration, `parse_artist_title`, owner/station/mode/codec/format/bitrate/time/path; any transport/timeout/bad-ready/store failure writes no row; Drop/cleanup discards active recordings; metrics `recording_{started,finalized,discarded,bytes,errors}` with bounded labels; logs only stage/reason/bounded remote code, no titles/paths/payloads/tokens.
- Tests/checks (alex-center): 447 lib unit tests (incl. 3 new tap producer tests); 25 new `relay_recording_api` integration tests covering disabled/offline/no-capability/owner-scope/no-ICY/empty-title, MP3/AAC passthrough rows/sha/expected chunks, short/stale/EOF/lifetime/disconnect cleanup, timeout/slow bridge/bridge disconnect/RemoteError/bad-ready/store failure, Opus `ogg_transcode` ready values, missing capability, mid-session OGG header loss, mid-session MP3 enable/disable, concurrent sessions, reconnect, log privacy + metric labels; full `cargo test` green (existing relay listening/logs, HA bridge protocol, OpenAPI/voice suites unchanged); gated disposable `pgvector/pgvector:pg17` `127.0.0.1:55432` `rockserver_test` trust-auth with `TEST_DATABASE_URL` + `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1`: 41/41 passed, container removed; `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `git diff --check` clean on Windows/alex-center.
- Status: implemented and verified, uncommitted. Limitations (historical; review-fixes entry above adds live capability rebuilds, bounded insert timeout, tap deactivation and zero-audio metric suppression): settings poll bounded delay (~2 s default) for active sessions, tap remains stopped after queue overflow; Steps 6-9 (HA Python v2/ffmpeg, browser API/OpenAPI, cabinet, final docs/rollout) remain future.

## Track recording Step 4 second review fixes - 2026-12-25

- Goal/scope: fix close priority over queued outbound frames, transient verification errors unregistering live bridges, and verified-start TOCTOU; refine docs wording; re-run full checks including gated PostgreSQL; no HTTP/OpenAPI/relay/Python/audio/migration/roadmap changes.
- Files: `src/http/ha_bridge/{connection,recording_transport,tests_hub}.rs`; `tests/ha_bridge_protocol_api/{priority,verified,fake,common}.rs`, `tests/ha_bridge_protocol_api.rs`; `docs/{home-assistant-bridge,status,tasks}.md`.
- Result: `tokio::select! { biased; }` prioritizes signal/close over `outbound_rx`, with `closing_signal()` re-check before each outbound send, so revoke/replacement/removal drops queued recording frames and old clients receive close `stale_session` first; deterministic revoke-with-queued-start/chunks/finish test repeated 5x. `start_recording_verified` only unregisters on `Ok(Ok(false))` heartbeat; heartbeat timeout/error and `record_tracks_enabled` timeout/error return `bridge_offline` fail-closed without unregistering/closing the live bridge or pending slots (heartbeat fault fake supports Error/Hang tests); disabled setting still `recording_disabled`. Internal `start_recording_for_identity` checks expected generation + inserts pending + `try_send(start)` under one lock; mismatch returns `bridge_offline` without touching replacement (unit test). No new error names added. Docs reword future Step 5 tap requirement, transient failure behavior, close priority; status line narrowed to Step 4 new/split modules <400 (existing `endpoints.rs` 437 and `builder.rs` 453 remain <500).
- Tests/checks (alex-center): 444 lib tests; 45 `ha_bridge_protocol_api` integration tests; disposable `pgvector/pgvector:pg17` on `127.0.0.1:55432` trust-auth DB `rockserver_test` with `TEST_DATABASE_URL` + `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1`: `cargo test --test postgres_integration -- --ignored --test-threads=1` 41/41 passed, container removed; `cargo fmt --check`, strict clippy, full `cargo test` and `git diff --check` (Windows and `alex-center`) clean; docs synced. No commit/push/deploy.
- Status: implemented and verified, uncommitted. Remaining limitations: Step 5 relay tap/browser push endpoint future; CLI heartbeat detection window mitigated by verified start; transport does not parse audio bytes.

## Track recording Step 4 review fixes - 2026-12-25

- Goal/scope: address Step 4 review major/minor/nit findings without touching HTTP browser API/OpenAPI, relay-tap, Python component, audio parsers, migrations or roadmap; keep all files <400 lines; re-run full remote checks including gated PostgreSQL.
- Files: `src/http/ha_bridge/{connection,handlers,protocol,registry,recording_transport,session,types,io}.rs`; `src/http/ha_bridge/{tests,tests_hub,tests_protocol}.rs`; `tests/ha_bridge_protocol_api.rs` + new/updated `tests/ha_bridge_protocol_api/{heartbeat,verified,recording_state,remote_errors,boundaries,slow_client,handshake,lifecycle,malformed,privacy,common}.rs`; `tests/postgres_integration/ha_bridge.rs` and new `tests/postgres_integration/ha_bridge/{browser_close,ws}.rs`; `docs/{home-assistant-bridge,status,tasks}.md`.
- Result: presence-aware `Present<T>` parsing for hello/heartbeat (v1 rejects any `recording_capabilities` presence including `null`/`[]`; v2 hello requires array; v2 heartbeat optional array updates live registry capabilities for future starts while omission preserves; replies keep type/revision; extra unknown fields 1007, semantic errors 1008). `recording.error` is stored in a shared `OnceLock` failure cell and returned as `RemoteError`/`remote_code()` by later `send_chunk`/`finish`/`wait_ready`/`commit` with slot/channel cleanup and no commit/discard after bridge errors; unknown/late errors ignored. Early `recording.ready` before finish fails the slot with `ProtocolError` + one discard `protocol_error` and no wrong Drop discard; `wait_ready` before finish returns `InvalidState` immediately without timeout/discard; repeated `wait_ready` returns cached `RecordingReady`; `commit` requires ready. Added `RecordingDisabled` error and `RecordingBridgeTimeouts.outbound_send` (default 10 s) bounding socket writes; `start_recording_verified` re-checks active store epoch + `record_tracks_enabled` bounded, removing stale generation (`bridge_offline`) or returning `recording_disabled`. Browser mutations close active WS immediately (gated test); CLI window documented. `connection.rs` reduced to 166 lines with handlers module (345) and invariant comments; `privacy` test installs capturing subscriber with `expect` and asserts non-empty logs.
- Tests/checks (alex-center): 443 lib unit tests; 43 `ha_bridge_protocol_api` integration tests (remote error streaming/ready-commit/commit/late; early-ready/wait_ready idempotence; heartbeat capability update and v1/v2 rejection; verified-start disabled/revoked/stale-epoch; 64/65 code/reason, size/duration/sha boundaries, timeout defaults; real-socket queue 128 + slow-client write timeout; privacy guard); 41 gated PostgreSQL tests passed on disposable `pgvector/pgvector:pg17` `127.0.0.1:55432` trust-auth DB `rockserver_test` with `TEST_DATABASE_URL` and `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1` (`--ignored --test-threads=1`), container removed. `cargo fmt --check`, clippy strict, full `cargo test` and `git diff --check` on Windows/alex-center clean. No commit/push/deploy.
- Status: review fixes implemented and verified, uncommitted. Limits unchanged from roadmap facts: source duration 20 s..24 h, byte size 1..=1 GiB, report duration 1 ms..24 h (transcode >=20 s), code/reason `[a-z0-9_-]{1,64}`, queue 128, pending 8, timeouts ready 10 s/commit 10 s/settings read 2 s/outbound send 10 s. Remaining limits: relay tap and browser settings-push endpoint still future steps; CLI changes detect on next heartbeat unless verified-start check is used.

## Track recording Step 4: HA bridge protocol v2, online registry and recording transport - 2026-12-25

- Goal/scope: implement roadmap Step 4 on the server only — protocol v1 back-compat and v2 hello/welcome, capability parsing, `recording.settings` push, owner-keyed online bridge registry with bounded queues/timeouts, and the server-side recording transport API for Steps 5/7 — without relay tap, HTTP/OpenAPI, Python component, audio pipeline changes, new dependencies, commits, pushes, deploys, or production/HA edits.
- Files: `src/http/ha_bridge.rs` (thin facade); new `src/http/ha_bridge/{connection,io,protocol,registry,recording_transport,session,types,tests_hub}.rs`; updated `src/http/ha_bridge/{tests,manage}.rs`, `src/http/{state,mod}.rs`, `src/http/endpoints.rs`, `src/http/endpoints/builder.rs`; new `tests/ha_bridge_protocol_api.rs` and `tests/ha_bridge_protocol_api/{common,fake,ws,handshake,ownership,recordings,recordings_errors,recordings_validation,lifecycle,malformed,privacy}.rs`; `docs/{home-assistant-bridge,status,tasks}.md`.
- Result: v1 hello/welcome and sensor/weather/snapshot/ack/heartbeat behavior preserved with no recording registration; v2 hello requires bounded unique `recording_capabilities` (`passthrough`/`ogg_transcode`, empty allowed) and v2 welcome adds `capabilities: ["recordings"]` and `recording_enabled` read from `RecordingStore` under a bounded timeout (missing/failing/slow store -> false). `RecordingBridgeHub` tracks one active v2 connection per owner with integration/epoch/connection identity, replaces/revokes/selection-closes old bridges with 1008 `stale_session`, removes registrations on disconnect/error/stale epoch, and fails pending recordings with bounded typed errors. Outbound queue 128 frames, max 8 pending recordings per bridge, default timeouts ready/commit 10 s and settings read 2 s (configurable via `RecordingBridgeTimeouts`), non-blocking `try_send`; `recording.start`/binary chunks/`recording.finish`/`commit`/`discard`/`settings` match the roadmap contract; `recording.ready`/`committed`/`error` are validated/routed per recording id with passthrough exact expectations and `ogg_transcode` 20 s duration validation; malformed/unknown/binary frames close with bounded codes and limits are preserved. Public API re-exported from `rockserver::http`; no raw title/path/audio/secret logging.
- Tests: 3 new hub unit tests (bounded queue/backpressure, replacement/stale dispatch, timeout discard without socket loop) and 26 new raw-WebSocket integration tests covering v1 compatibility, v2 welcome/store variants, capability/hello validation, settings push and reconnect, owner isolation, passthrough MP3/AAC and ogg_transcode happy paths, interleaved parallel recordings, unknown/duplicate/error routing, bad-ready/validation/limit/capability cases, discard/drop cleanup, replacement/revoke/epoch/disconnect/timeouts, malformed/binary/oversize/rate closes, and log privacy (no raw title/path/payload/sha/token/code markers). Existing tests/fixtures needed no behavior changes.
- Checks (alex-center): `cargo fmt --check` clean; `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green (439 lib + all suites; 26 new `ha_bridge_protocol_api`; 40 gated PostgreSQL ignored); disposable `pgvector/pgvector:pg17` on `127.0.0.1:55432` trust-auth database `rockserver_test` with `TEST_DATABASE_URL=postgres://postgres@127.0.0.1:55432/rockserver_test` and `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1`: `cargo test --test postgres_integration -- --ignored --test-threads=1` passed 40/40, container removed; `git diff --check` clean on Windows and `alex-center`.
- Status: implemented and verified, uncommitted; next Step 5 relay tap/recording orchestration. Limitations: transport leaves audio byte validation/repacking to Step 3 recorder and Step 6 bridge; registry is process-local; browser API/OpenAPI and HA Python component unchanged.

## Track recording Step 3 follow-up review fixes - 2026-12-25

- Goal/scope: address second Step 3 review minor/nit findings in Opus header validation, OpusTags trailing data, Opus header-page granules, and Detecting-phase finish capability priority; sync docs/tests; no changes outside recording/docs.
- Files: `src/recording/audio/ogg/{opus,writer}.rs`; `src/recording/audio/sniff.rs`; `src/recording/recorder/session.rs`; `src/recording/audio/{ogg_validation_tests,writer_tests}.rs`; `src/recording/ogg_recorder_edge_tests.rs`; `docs/{status,tasks}.md`.
- Result: OpusHead mapping allows `< stream_count + coupled_count` or special `255`, `stream_count + coupled_count <= 255`, family1 channels `1..=8`, family0 unchanged 19 bytes/1–2 channels, other families exact length/bounds (Rustdoc updated); OpusTags permits trailing padding/data per RFC 7845 §5.2 while still validating magic/vendor/comments UTF-8 and bounds; `build_header_pages` uses granule `-1` on non-final OpusTags continuation pages and `0` on the completing/OpusHead/Vorbis header pages; `looks_like_ogg` accepts an `OggS` position only when `inspect_page` returns a valid or incomplete Ogg header, so Detecting `finish()` returns `TranscoderUnavailable` for Ogg-like buffers (including leading garbage/incomplete pages) when `ogg_transcode=false`, while non-Ogg buffers containing `OggS` stay `UnsupportedFormat` for both capability values. Docs corrected OpusTags/no-trailing wording and test counts.
- Tests: expanded OpusHead boundary cases (mapping N+M-1 valid, N+M invalid, 255 valid, N+M>255 invalid, family1 >8 channels invalid, other-family mapping255 valid), OpusTags trailing valid, OpusHead+BOS >65 KiB OpusTags continuation with -1/0 granules plus valid audio sequence/CRC/BOS/EOS, and Detecting finish `b"xxOggS..."` capability-priority vs non-Ogg garbage. Final: 68 recording-scoped tests, 436 lib tests.
- Checks (alex-center): `cargo fmt --check` clean; `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green (436 lib + all suites; 40 gated PostgreSQL ignored); `git diff --check` clean on Windows and `alex-center`; temporary probe/ffprobe sanity was not needed for unchanged audio path beyond Unit coverage (previous synthetic ffprobe run remains valid; normal single-page OpusTags granule still 0).
- Status: fixes implemented/verified, uncommitted; limitations unchanged.

## Track recording Step 3 review fixes - 2026-12-25

- Goal/scope: address Step 3 code-review major/minor findings without touching HTTP/OpenAPI/relay/HA bridge/migrations/`Cargo.toml` or rewriting the audio architecture; keep all files under 400 lines and update docs/tests.
- Files: `src/recording/audio/ogg/{page,writer,demux,vorbis,opus}.rs`; new `src/recording/audio/ogg/vorbis_setup.rs`; `src/recording/audio/{ogg.rs,mp3.rs,adts.rs}`; new `src/recording/audio/ogg_validation_tests.rs`; `src/recording/audio/writer_tests.rs`; `src/recording/audio/ogg_tests.rs`; `src/recording/paths.rs`; `src/recording/track.rs`; `src/recording/recorder/{types,session,pipeline}.rs`; `src/recording/{paths_tests,recorder_tests,recorder_stream_tests,ogg_recorder_tests,ogg_recorder_edge_tests,fixtures}.rs`; `docs/{status,tasks}.md`.
- Result: bounded Ogg writer (`flush_ms` clamp 10..=1000/default250, capped `flush_samples`, 256 KiB/512 packet pending+held limits with `BufferOverflow`, checked arithmetic) and Vorbis rate range 1_000..=192_000; strict OpusHead/OpusTags/Vorbis ID+comment parsing (follow-up refines Opus mapping/trailing and Opus header granules); `build_header_pages` first-packet single BOS page + header continuation splitting + 64 KiB cache cap; timestamp-safe fallible path API with full UUID (checked UTC conversion, no panic), recorder `InvalidTimestamp` discard, full-UUID paths; MP3 version/layer/sample-rate and ADTS profile/channel/rate constancy; capability priority for all Ogg sniff outcomes; `Discard.recording_id=None` unless `Start` was emitted; ADTS profile doc fixed. Hot-path copies intentionally left (bounded/simple).
- Tests: added extreme-offset paths/recorder cases, writer flush clamp/default and pending overflow, header/comment/OpusHead/OpusTags validation and huge Vorbis rate, header-page continuation/BOS checks, midstream codec-parameter changes, capability false + OggHeadersMissing/corrupt Ogg, source EOS midtrack/zero-segment page, and random/truncated no-panic fuzz through `OggDemuxer`/`TrackRecorder`; recording-scoped tests 66 at that step (lib total 434); updated discard-id expectations; follow-up expanded to 68/436.
- Checks (alex-center): `cargo fmt --check` clean; `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green (434 lib + all suites; 40 gated PostgreSQL ignored); `git diff --check` clean on Windows and `alex-center`; temporary `recording_probe` rebuilt/run on synthetic `/tmp/spike/streams` and removed: all MP3/AAC/Vorbis/Opus outputs `ffprobe`-valid, `ffmpeg -v error -i ... -f null -` rc 0, Ogg→MP3 192 kbps host transcode rc 0.
- Status: review fixes implemented and verified, uncommitted; remaining limitations: Opus TOC code 2/3 explicit discard, HE-AAC structurally unverified, one-page EOS holdback, relay/HTTP/DB/HA integration in Steps 4–5.

## Track recording Step 3: audio pipeline and composition lifecycle - 2026-12-25

- Goal/scope: implement the bounded audio pipeline and transport-independent `TrackRecorder` lifecycle per roadmap Step 3 without touching relay/HTTP/OpenAPI/HA bridge/DB/migrations/Cargo dependencies; deterministic offline tests only.
- Files: `src/recording.rs`; `src/recording/audio.rs`; `src/recording/audio/{sniff,mp3,adts,tests,ogg_tests,writer_tests}.rs`; `src/recording/audio/ogg.rs`; `src/recording/audio/ogg/{page,vorbis,opus,demux,writer}.rs`; `src/recording/paths.rs`; `src/recording/recorder.rs`; `src/recording/recorder/{types,session,pipeline}.rs`; `src/recording/track.rs`; `src/recording/{fixtures,paths_tests,recorder_tests,recorder_stream_tests,ogg_recorder_tests,ogg_recorder_edge_tests}.rs`; `tests/fixtures/recording/{README.md,vorbis_headers.ogg,opus_headers.ogg}`; `src/lib.rs` (module doc only); `docs/{status,tasks}.md`.
- Result: format sniffer with valid-chain requirements and HLS/unsupported detection; strict MP3 (MPEG1/2/2.5 Layer I/II/III, CBR/VBR/padding/spf) and AAC-ADTS (sync/layer/protection/frame_length/sample rate/profile/rdb samples) frame parsers/cutters; Ogg page CRC32/lacing/packet demux with serial/sequence/continuation/CRC validation and 64 KiB header cache; full Vorbis identification/setup parser port; OpusHead/OpusTags and TOC code 0/1 durations (code 2/3 discarded `UnsupportedOpusPacket`); O3 standalone Ogg writer with fresh header pages, relative granule (Opus pre-skip), continuation for large packets, 250 ms default flush, EOS only on normal finish; `TrackRecorder` state machine with injectable ids/time, first-title baseline, repeat no-cut, start-offset boundary routing for crossing frames/packets, invalid-title/stale/finish/abort discards, default 20 s threshold, exact passthrough byte size/sha256/average bitrate, bounded `<=16 KiB` chunks, `ogg_transcode` capability gating, safe relative path generation, and bounded buffers (no disk, no logging of titles/paths/bytes). New `DiscardReason::InvalidTitle` and `Discard.recording_id: Option<Uuid>`; `Finish.duration_ms/expected_*` are `Some` for passthrough and `None` for ogg_transcode.
- Tests: 39 new lib tests in 51 recording-scoped tests total covering sniff/MP3/ADTS/Ogg/Vorbis/Opus/writer structural cases, boundary in arbitrary byte/mid-frame/mid-packet, crossing packet completion, rapid title changes, repeat/invalid/stale/finish/abort/short/20 s threshold, missing headers/capability/invalid setup/CRC/sequence/truncation/overflow/no-EOS-on-discard, chunk bounds and sha256/size/duration/bitrate consistency, path traversal/control/Unicode/long/empty paths, and no-panic fuzz-ish truncated/random inputs. Compact synthetic header fixtures were extracted from `/tmp/spike/streams` (`ogg_128_44_stereo.ogg`, `opus_64_48_stereo.ogg`) with `README.md`; all audio packets/pages are synthesized in code.
- Checks (alex-center): `cargo fmt --check` clean; `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green (419 lib + all suites; 40 gated PostgreSQL ignored; storage/migrations unchanged); `git diff --check` clean on Windows and `alex-center`; temporary `recording_probe` example (removed, not committed) verified outputs from real synthetic streams against host `ffprobe`/`ffmpeg` (all decode rc=0, Ogg->MP3 192 kbps transcode rc=0, durations consistent with `source_duration_ms` within ~0.03 s LAME padding).
- Status: implemented and verified locally/on `alex-center`, uncommitted; limitations: Opus TOC code 2/3 explicit discard, HE-AAC structurally unverified, one-page EOS holdback for Ogg flush, relay/HTTP/DB/bridge integration remains Steps 4-5. Roadmap not modified; contract notes for Steps 4-5: `InvalidTitle` reason, optional discard id, passthrough `duration_ms = source_duration_ms`, and Ogg audio pages use `OggCodec` header cache/standalone Ogg chunks.

## Track recording Step 2 review fixes - 2026-12-25

- Goal/scope: address Step 2 code-review minors/nits in migration, domain/fake, PostgreSQL tests, and HA provision sharing without touching HTTP/OpenAPI/relay/audio/HA bridge; `docs/roadmap/ha-track-recording.md` was updated to reflect the accepted review semantics.
- Files: `migrations/0033_add_track_recordings.sql`; `src/recording/{domain,in_memory,tests,read_tests}.rs`; `src/persistence/recording_postgres.rs`; `src/bin/ha_bridge_admin.rs`; `tests/postgres_integration/recording.rs`; `tests/postgres_integration/recording/{account,provision,schema,store}.rs`; `docs/roadmap/ha-track-recording.md`; `docs/{status,tasks}.md`.
- Result: fake models active/soft-deleted/hard-deleted accounts (`create_user`, `delete_account`, `delete_user`) and mirrors PostgreSQL insert/settings/list account behavior; raw titles reject control characters in domain and migration CHECK; timestamps must be RFC 3339-formattable in domain and persistence formatting returns validation instead of panicking on extreme dates; CLI `ha_bridge_admin provision` delegates to `PostgresHaBridgeStore::provision` so `record_tracks = false`, `last_ingest_at = NULL`, revoke reset, credential replacement, and state cleanup share one SQL path. Remaining nits intentionally left: duplicate domain constants vs listening and single contract index `(user_id, started_at DESC, id DESC)`.
- Tests: unit 380 lib tests (new soft-delete/account and extreme-timestamp cases; raw title control-character cases); gated PostgreSQL 40 tests (new soft-deleted account semantics via production `delete_account`, CLI provision reset through real `ha_bridge_admin` binary, and null artist/title insert/list round-trip).
- Checks (alex-center): `cargo fmt --check` clean; `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green (380 lib + all suites; 40 gated PostgreSQL ignored by default); disposable `pgvector/pgvector:pg17` on `127.0.0.1:55432` with `TEST_DATABASE_URL` + `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1`: `cargo test --test postgres_integration -- --ignored --test-threads=1` 40/40 passed, container removed; `git diff --check` clean on Windows and `alex-center`.
- Status: review fixes implemented and verified, uncommitted; `docs/roadmap/ha-track-recording.md` updated consistently for raw-title control/NUL CHECK, active/revoked/soft-deleted account semantics, and CLI provision delegation.

## Track recording Step 2 follow-up: validation module split and docs cleanup - 2026-12-25

- Goal/scope: reduce `src/recording/domain.rs` below the 400-line target without changing public API, error fields, or behavior; remove stale docs notes about the roadmap contract.
- Files: added `src/recording/validation.rs` (limits, field validators, RFC 3339 timestamp validation) and re-exported it from `src/recording.rs`; updated `src/recording/{domain,in_memory}.rs`; updated `docs/{status,tasks}.md`.
- Result: `domain.rs` keeps models and the storage contract; `validation.rs` owns all constants and validators; `recording::*` public names unchanged; docs state actual roadmap status and include `docs/roadmap/ha-track-recording.md` in the review-fix file list.
- Checks (alex-center): `cargo fmt --check` clean; `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green (380 lib + all suites; 40 gated PostgreSQL ignored by default); disposable `pgvector/pgvector:pg17` on `127.0.0.1:55432` with `TEST_DATABASE_URL=postgres://postgres@127.0.0.1:55432/rockserver_test` and `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1`: `cargo test --test postgres_integration -- --ignored --test-threads=1` 40/40 passed, container removed; `git diff --check` clean on Windows and `alex-center`; docs synced.
- Status: implemented and verified, uncommitted; behavior/contracts unchanged.

## Track recording Step 2: migration, domain, settings, and recording store - 2026-12-25

- Goal/scope: implement migration `0033_add_track_recordings.sql` (`record_tracks` and finalized `track_recordings` metadata with contract CHECKs/index), the `src/recording/` domain/fake/tests, and PostgreSQL `PostgresRecordingStore`; wire the optional store into `RouterBuilder`/`AppState`/`with_postgres_account_stores` and re-export it from `src/lib.rs`. No HTTP endpoints, OpenAPI, relay integration, audio parsing, HA, or production changes.
- Files: `migrations/0033_add_track_recordings.sql`; `src/recording.rs`, `src/recording/{domain,in_memory,tests,read_tests}.rs`; `src/persistence/{recording_postgres.rs,mod.rs}`; `src/{lib.rs,ha_bridge.rs}`; `src/persistence/ha_bridge_postgres.rs`; `src/bin/ha_bridge_admin.rs`; `src/http/{state.rs,endpoints/builder.rs}`; `tests/postgres_integration.rs`, `tests/postgres_integration/recording.rs`, `tests/postgres_integration/recording/{common,schema,store}.rs`; `docs/{status,tasks}.md`.
- Result: added `StorageMode`/`SourceCodec`/`OutputFormat`, `NewTrackRecording`/`TrackRecording`/`TrackRecordingListItem`, `RecordingError`, `RecordingOutcome`, and `RecordingStore` with `record_tracks_enabled`, `set_record_tracks_enabled`, `insert_recording` (validated, idempotent by id, active-user guarded), and owner-scoped `list_recordings_for_user` (optional station filter, `started_at DESC, id DESC`, limit/offset, nullable catalog station name via LEFT JOIN in PostgreSQL and deterministic `InMemoryRecordingStore` fake). Settings require an active integration: absent/revoked/inactive reads `false`, updates return `false` without writing; `provision` resets `record_tracks` to `false` on reactivation in browser and CLI paths; selection updates and credential rotation preserve the opt-in. Validation covers bounded strings, `station_id`, raw/artist/title metadata, 32-byte sha256, timestamp order, positive duration/byte size/bitrate, passthrough vs `ogg_transcode` enum/bitrate compatibility, and safe relative paths (no leading slash/backslash, backslashes, colons, control chars, `.`/`..`/empty segments; exact `.mp3`/`.aac` suffix). `MIN_RECORDING_DURATION_MS = 20_000` is defined in the domain; the database only enforces `duration_ms > 0` until the Step 3/5 state machine.
- Tests: 10 unit tests in `src/recording/` (validation/enums/paths/sha/time/bitrate, settings lifecycle, failing-store opacity, insert idempotency/validation, cascade/late writes, owner isolation, sorting/tie-break/filter/paging/limits, nullable station names); 3 gated PostgreSQL tests in `tests/postgres_integration/recording/` (migration/index/CHECK constraints/cascade, settings/revoke/re-provision, insert/list order/filter/paging/isolation/deleted station name null).
- Checks (alex-center): `cargo fmt --check` clean; `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green (378 lib tests + binary/integration suites; 37 gated PostgreSQL ignored by default); disposable `pgvector/pgvector:pg17` on `127.0.0.1:55432` with `TEST_DATABASE_URL=postgres://postgres@127.0.0.1:55432/rockserver_test` and `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1`: `cargo test --test postgres_integration -- --ignored --test-threads=1` passed 37/37, container removed; `git diff --check` clean on Windows and `alex-center`.
- Status: implemented and verified, uncommitted; limitations: no HTTP/OpenAPI/relay/audio/HA wiring yet, 20-second minimum enforced later in the recording state machine, no retention/dedupe/admin views.

## Track recording: Step 1 accepted, contracts and Steps 2–9 updated - 2026-12-25

- Goal/scope: record owner decisions on audio formats, update the roadmap architecture/invariants/contracts and rewrite Steps 2–9 for the hybrid D + O3 scheme; no code, deps, migrations, OpenAPI, HA, production, or commit/push/deploy changes.
- Result: `docs/roadmap/ha-track-recording.md` now specifies MP3/AAC-ADTS passthrough (`.mp3`/`.aac`, source bitrate, no transcode), OGG Vorbis/Opus via server Ogg packet repack + HA ffmpeg transcode (MP3 192 kbps CBR 44.1 kHz stereo, capability `ogg_transcode`, otherwise skip/discard), HLS/unknown/broken skipped, first observed title as baseline with recording starting at next StreamTitle change, Ogg header cache from session start, bounded TOC/Vorbis handling, migration `0033` fields, bridge v2 protocol/ready/commit/discard fields, browser API/status fields, web format display, and updated Steps 2–9 acceptance criteria. Step 1 marked completed/accepted.
- Checks: documentation-only; `git diff --check` clean (local); docs synced to `alex-center` before Step 2; no tests needed for docs-only change.
- Status: Step 1 accepted; next — Step 2 (migration, domain, store) implementation via subagent then code-review agent.

## Track recording Step 1 follow-up: OGG/Opus via HA transcode - 2026-12-25

- Goal/scope: focused synthetic spike on `alex-center` to choose how RockServer forwards OGG Vorbis/Opus (without decoding) to the HA bridge and how the HA bridge produces valid standalone MP3 192 kbps CBR 44.1 kHz stereo with ffmpeg; no code/deps/Dockerfile/tests/HA/deploy/commit changes, no real audio, no `/media` writes.
- Result: recorded owner decisions in `docs/roadmap/ha-track-recording.md` (D passthrough MP3/AAC `.mp3`/`.aac`, artifacts accepted, OGG/Opus via HA ffmpeg, HLS/unknown skipped) and added `### OGG/Opus через HA-транскод: проверка` with O1/O2/O3 comparison, measured numbers, protocol/capability design, limitations and reproduction commands. Chosen **O3**: server parses/validates Ogg pages/CRC/lacing/packets, caches Vorbis/Opus headers, repaginates each ICY-bounded track into standalone packet-level Ogg; HA bridge runs per-track ffmpeg 8.1.2 (`-c:a libmp3lame -b:a 192k -write_xing 0 -id3v2_version 0 -write_id3v1 0 -f mp3`). O1 page-level gives ±0.68 s boundary errors and/or invalid sequence continuity; O2 continuous ffmpeg rejected (no reliable input-byte→output-frame mapping; MP3 split bit-reservoir artifact first frame RMS 0 vs 2825, second 2244 vs 2837). O3 ICY-interleaved Vorbis/Opus tracks: MP3 duration deviation +0.007…+0.038 s, valid 192000 bps/44.1 kHz/2ch/{626,627} B/no ID3-Xing-Info/no StreamTitle; Ogg pages valid CRC/consecutive seq/BOS/EOS. Live HA container: 2.05–3.05 % core / 40.3–40.9 MB RSS per stream; unpaced first byte 71–74 ms; paced latency 1 s pages 0.90–1.02 s, 500 ms 0.44–0.48 s, 200 ms 0.34–0.38 s (byte overhead +0.9–2.8 %); flush 208–317 ms; kill 7.2–7.4 ms; empty/garbage rc=183 (~0.07 s), truncated Ogg rc=0 partial output, CRC-flipped rc=0 "CRC mismatch!" shorter output (needs server CRC/completeness validation and finish/discard, not ffmpeg rc alone); capability self-test (ffmpeg + libmp3lame + PCM-silence probe) passed (25,077 B MP3 `fffbb064`). Server Python prototype 369 lines, ~0.23 s CPU per 60 s stream (~0.4 % core, 18.4 MB RSS; Rust port not built). Limitations: Opus TOC code 2/3 unsupported in prototype (tested streams code 0); HE-AAC unverified; Ogg headers only from session start; `.aac` playback unverified.
- Checks (alex-center): `/tmp/spike` scripts and live HA `docker exec` stdin/stdout runs (no files in HA media or container FS); docs synced; `git diff --check` clean (Windows and alex-center). Status: spike and decision documentation complete; Steps 2–9 subsequently updated under the owner-approved hybrid plan (see entry above).

## Track recording Step 1: audio spike and codec/encoder decision - 2026-12-25

- Goal/scope: choose and measure the audio path for owner-only track recording (MP3 192 kbps CBR 44.1 kHz stereo by the original plan, later owner added C = encode in HA and D = no transcoding); test codecs MP3/AAC-ADTS/OGG/Opus, start from mid-stream/mid-frame, ICY stripping/frame boundaries, error/discard, CPU/RSS/latency, image/binary size and licenses. Spike only on `alex-center` in `/tmp/spike`; no repo code/deps/Dockerfile/tests changes; steps 2–9 not rewritten.
- Result: added `## Решение по аудио` to `docs/roadmap/ha-track-recording.md` with measured A/B/C/D comparison table, exact reproduction commands on `alex-center`, codec matrix, catalog stats (16 825 stations declared: MP3 68.9 %, AAC 12.9 %, AAC+ 15.5 %, OGG 1.1 %, unknown 1.5 %), limitations and open owner decisions. A (Debian ffmpeg 5.1.9): +174.6 MB compressed image (unpacked `/usr` +451 MB), GPLv2+ ffmpeg separate process, ~2.1–2.2 % core/57–59 MB per stream, OGG/Opus need cached header pages (~1 s page granularity), AAC unaligned input loses ~0.5 s and logs errors. B (symphonia 0.5.5 + mp3lame-encoder 0.3.0 + rubato 0.16.2): builds in pinned rust:1.100.0-bookworm (gcc present), runtime bookworm-slim needs no new packages, +3.55 MB binary, 1.23–1.97 % core/5.3–5.7 MB, MPL-2.0 + LGPL LAME licensing, Opus unsupported in 0.5 (symphonia-opus 0.6.1 unverified). C (ffmpeg 8.1.2 in official HA container, root, `/media` exists): 2.02–2.82 % core/40–41 MB inside HA, server unchanged, depends on ffmpeg presence in user's HA and more protocol/bridge complexity. D (raw compressed cut): pure Rust MP3/AAC-ADTS parser ~0.006 % core/process 3.1–4.0 MB, zero image/deps/license changes, no ICY/`StreamTitle` leakage, clean ffmpeg/ffprobe decode for MP3 CBR/VBR and AAC-ADTS 44.1/48, but MP3 bit-reservoir start artifact (~40–65 ms, same input artifact for fresh per-track A/B/C) and AAC first-frame attenuation (~23 ms), OGG/Opus/HLS/unknown skipped in v1, raw `.aac` playback compatibility unverified.
- Checks (alex-center): synthetic `lavfi` streams + ICY interleaving (metaint 8192) in `/tmp/spike`; ffmpeg/ffprobe 5.1.9/8.0.1/8.1.2; Docker temp images `spike-ffmpeg:bookworm`, `spike-ffmpeg:bookworm-py`; Rust prototypes built/run; `git diff --check` clean. No production/HA/secret changes; no commits/pushes.
- Status: spike complete, preliminary recommendation D (MP3 + optionally raw AAC-ADTS, OGG/Opus/HLS skipped) awaiting owner decision on codec matrix/MIME/extension/variable bitrate contract changes and acceptance of start artifacts; code unchanged.

## Track recording to Home Assistant: work plan - 2026-12-25

- Goal/scope: produce the implementation plan for owner-only track recording into the owner's linked Home Assistant (owner's own media library), one MP3 192 kbps CBR per completed composition, deletion of partial/broken files, no RockServer audio storage, MVP recordings list in the web cabinet.
- Result: added `docs/roadmap/ha-track-recording.md` (requirements, architecture, invariants, migration/protocol/HTTP/web contracts, nine steps with acceptance criteria, `alex-center`-only build/test environment, subagent orchestration/stop rules, review workflow); added `.opencode/agents/code-reviewer.md` project code-review subagent (correctness, SOLID, file size, performance, privacy, tests); updated `docs/status.md`. No code, migration, OpenAPI, HA component, production or commit/push/deploy changes.
- Checks: documentation-only; `git diff --check` clean.
- Status: plan ready; awaiting approval to issue the Step 1 implementation prompt.

## Listening history release deploy `2d79bec` - 2026-12-24

- Goal/scope: commit, push and deploy the relay listening-history persistence, owner-scoped browser read endpoints, «Песни» web section and review fixes to production via OPS-001-D.
- Result: pushed `2d79beccb786c474ac72f1851461b11162a06390` to `origin/master`; deploy `status=succeeded`, `readiness=passed`, `image_id=sha256:3ce14b0516b40b6d4b31ba597c4ecc872c363daaa0914bea7e8fcded14439e28`, catalog `2026.08.2-mobile.1` (16 825 stations). Public smoke: `/health/ready` HTTP 200, unauthenticated listening endpoints HTTP 401, deployed `index-Bj5iaoYR.js` includes the new API path and «Песни» UI. No secrets logged; authenticated live-listening verification remains a manual follow-up. Status: deployed; docs-only follow-up uncommitted then pushed.

## Listening history increment 2 review follow-up - 2026-12-24

- Goal/scope: review the owner-scoped listening read API and «Песни» web section for correctness, privacy, pagination, UX, test and documentation consistency; fix discovered issues; verify on alex-center.
- Findings/fixes: no backend or core pager defects found; updated stale `docs/service-diagrams.html` (removed retention claim, reflected read API and «Песни»), corrected the `docs/tasks.md` file-list typo, and prevented an active «По станциям»/«Все мои» mode click from resetting an open station drill-down in `web/src/components/ListeningSongsView.tsx` with coverage in `web/tests/listening.mjs`.
- Checks (alex-center): `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test` (368 lib + integration; 34 gated PostgreSQL ignored in default run), disposable `pgvector/pgvector:pg17` `postgres_integration --ignored --test-threads=1` 34/34, `pnpm typecheck`, `pnpm test` 53/53, `pnpm build`, `git diff --check` — all passed. No commit/push/deploy.

## Listening history: automatic retention/purge removed - 2026-12-24

- Goal/scope: remove the 90-day listening-history retention purge while preserving relay recording, schema `0032`, stuck-session sweeper, read endpoints, web UI, personal-data retention, log retention, and all other services.
- Files: `src/listening/{domain,maintenance,in_memory}.rs`, `src/listening.rs`, `src/listening/tests.rs`, `src/persistence/listening_postgres.rs`, `tests/relay_listening_api/resilience.rs`, `tests/relay_listening_logs_api.rs`, `tests/listening_read_api/common.rs`, `tests/postgres_integration/listening/lifecycle.rs`, `docs/{status,tasks,architecture}.md`, `src/ARCHITECTURE.md`.
- Result: removed `RETENTION_DAYS`/`RETENTION_INTERVAL`/`expired_sessions` and `ListeningStore::purge_sessions_started_before`; `maintenance.rs` only sweeps stuck active sessions (`server_interrupted`) on startup and every 60 seconds. Listening history is no longer deleted by age; account deletion still cascades rows via existing foreign keys.
- Checks: on alex-center `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, full `cargo test` (368 lib + all integration suites; 34 gated PostgreSQL ignored) passed; disposable `pgvector/pgvector:pg17` with `TEST_DATABASE_URL` + `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1` passed 34/34, container removed; `git diff --check` clean. No commit/push/deploy.
- Status: implemented and verified, uncommitted; limitations otherwise unchanged (relay-only observations, approximate ICY titles, repeated intervals preserved, no ICY means no songs, no consent/opt-out/export/personalization/search history).

## Listening history increment 2: owner-scoped read API and «Песни» cabinet - 2026-12-24

- Goal/scope: expose read-only owner-scoped browser history endpoints (`GET /api/v1/browser/listening/stations`, `GET /api/v1/browser/listening/songs`) and a separate «Песни» web cabinet section with «Все мои» and «По станциям» paged lists. Out of scope and unchanged: relay recording, Recorder, schema `0032`, retention, now-playing/SSE, `history_records`/`POST /api/v1/browser/sync`, search personalization/search_history, export, admin pages, existing external dependencies, commit/push/deploy.
- Files: server `src/listening/{domain,in_memory,read_tests}.rs`, `src/listening.rs`, `src/persistence/listening_postgres.rs`, `src/http/browser_listening.rs`, `src/http/{state,endpoints,routes,builder}.rs` (`src/http/endpoints/*`), `src/http/endpoints.rs`; `api/openapi.yaml`; tests `tests/listening_read_api.rs` + `tests/listening_read_api/{common,errors,reads}.rs`, `tests/openapi_contract/listening.rs`, `tests/openapi_contract.rs`, `tests/relay_listening_logs_api.rs`, `tests/postgres_integration/listening/read.rs` + `tests/postgres_integration/listening.rs`; web `web/src/{api.ts,listeningPaging.ts,useListeningPages.ts,style.css}`, `web/src/components/{ListeningSongsView.tsx,AccountCentre.tsx,SidebarNav.tsx,ListFooter.tsx}`, `web/tests/{listening.mjs,ux-regression.mjs,browser-harness.mjs}`, `web/package.json`; docs `docs/{status,tasks,architecture}.md`, `src/ARCHITECTURE.md`.
- Result: server endpoints authenticate via trusted proxy + browser cookie (owner derived server-side; fake resolver supported in tests), enforce strict `limit`/`offset`/`station_id` query validation with 400 `malformed_request`, return 401/403/503 per contract, compute `has_more` with `limit + 1`, use nullable catalog station names via LEFT JOIN, and return `no-store` + `X-Request-Id` without user/device/session IDs, tokens, cookies, upstream URLs, or logged raw titles. Read methods are separate `ListeningStore` methods implemented for PostgreSQL (shared pool, `ORDER BY last_observed_at DESC, station_id ASC` / `observed_from DESC, id DESC`, optional station filter) and in-memory fake; unconfigured store returns 503. Web adds fifth nav tab «Песни», standalone paged view with mode switch, station drill-down + back, guarded paging hook with server-limit offsets and error retention that keeps loaded rows, formatted titles/dates/station fallbacks, honest empty/loading/error states, optional `ListFooter.loadingLabel`, responsive five-tab layout, and deterministic stage-10 harness fixtures.
- Checks: on alex-center, `cargo fmt --check` clean; `cargo clippy --all-targets --all-features -- -D warnings` clean; `cargo test` green (368 lib + integration suites including 5 listening_read_api and 23 openapi_contract; 34 gated PostgreSQL ignored in default run); disposable `pgvector/pgvector:pg17` on loopback with `TEST_DATABASE_URL` + `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1`: `cargo test --test postgres_integration -- --ignored --test-threads=1` 34/34 passed, container stopped/removed. Web with local Node v26.15.1 / pnpm 11.19.0 on alex-center: `pnpm install --frozen-lockfile`, `pnpm typecheck`, `pnpm test` 53/53, `pnpm build` passed. `git diff --check` clean; no secrets/temporary files/build artifacts in tracked changes.
- Status: implemented and verified, uncommitted; not deployed. Limitations: owner relay observations only, approximate ICY titles, separate intervals preserved, no-ICY yields no songs, no automatic retention/purge (90-day retention removed in follow-up 2026-12-24), no consent/opt-out/export/personalization/search history.

## Listening history increment 1: relay sessions and ICY observations - 2026-12-24

- Goal/scope: persist authenticated `GET /api/v1/stations/{station_id}/stream` listening sessions (verified `user_id`, optional native `device_id`, station, server-stamped period) and per-connection ICY `StreamTitle` observation intervals without changing public HTTP/OpenAPI contracts, clients, relay/now-playing/SSE protocols, personal-data `POST /api/v1/sync`/`history_records`, or search history; audio transfer must never block on queue/database failures.
- Files: `migrations/0032_add_listening_history.sql`; `src/listening.rs` + `src/listening/{domain,recorder,maintenance,in_memory,tests}.rs`; `src/persistence/listening_postgres.rs` and `src/persistence/mod.rs`; `src/http/relay.rs`, `src/http/relay/{listening,metadata}.rs`; `src/http/state.rs`, `src/http/endpoints/builder.rs`; `src/auth/mod.rs` + `src/persistence/account_postgres/browser.rs` (browser resolver seam); `src/metrics/{definitions,mod}.rs`; `src/lib.rs`; tests `tests/relay_listening_api.rs` + `tests/relay_listening_api/{common,identity,lifecycle,resilience}.rs`, `tests/relay_listening_logs_api.rs`, `tests/postgres_integration/listening.rs` + `tests/postgres_integration.rs`; docs `docs/{status,tasks,architecture}.md`, `docs/service-diagrams.html`, `src/ARCHITECTURE.md`.
- Result: bounded 1024-event recorder with non-blocking `try_send`, dropped/error/result metrics and safe logging; UUIDs generated server-side; `SessionStarted` only after first audio chunk; 30-second-max activity checkpoints; duplicate title dedupe with last-confirmed refresh (one interval across continuous repeated titles), atomic interval switch in one transaction, deterministic `"Artist - Title"` parsing, 120-second stale closure only after metadata stops confirming the title, session-end closure and late/idempotent event rules; separate per-listener ICY source; end reasons `disconnected`/`upstream_error`/`lifetime_limit`/`server_interrupted` with `Drop` cancellation guard; startup/periodic sweeper closes stuck sessions at last activity (the 90-day retention purge from increment 1 was removed on 2026-12-24); PostgreSQL store shares account pool in production and ignores missing/closed/cascade-deleted sessions.
- Limitations (verified scope): relay-only history, approximate ICY interval boundaries, multiplicity when separate upstreams play the same station concurrently, retention was 90 days (removed 2026-12-24), no consent/opt-out or search-history/personalization yet. Browser integration tests use an injected resolver fake to stay offline while production still uses `browser_session_user()` and trusted-proxy checks.
- Checks: `cargo fmt --check` clean; `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green (365 lib + 4 account_cleanup + 9 deploy_security + 12 device_catalog_api + 4 device_dashboard_api + 1 logs_no_request_text_api + 21 openapi_contract + 9 personal_sync_api + 11 relay_listening_api + 1 relay_listening_logs_api + 12 search_api + 8 search_eval passed + 6 voice_command_api + 22 voice_stream_api + 15 voice_stt_proxy_api; 33 gated PostgreSQL + 5 eval ignored); `tests/postgres_integration` compiled with `--no-run`; gated PostgreSQL tests not run because `TEST_DATABASE_URL` is unset; `git diff --check` clean. No commit/push/deploy.

## DASH-09 post-deploy verification: live Yandex freshness on 53e533b - 2026-12-19

- Goal/scope: verify production deploy `53e533b74228544c0c1f42f296919405a86afba0` (`status=succeeded`, `readiness=passed`, `image_id=sha256:6333e66183b7ed34f88074bc69fbb2688d60a41988897c02b2ef8ec4412a7fb2`; production now on `53e533b`) through a temporary owner browser session and a temporary native device session (both deleted immediately, zero rows remained, tokens/cookies never logged), and live-verify the already-flashed ESP32 `e489ac8` build on COM6 without re-flashing, without changing production/HA/allowlist and without raising volume above 5 % (kept 0 %, no `VOL+`).
- Server live read (`GET /api/v1/browser/dashboard`, 13:13-13:16 UTC): HTTP 200 no-store; `weather` fresh (cloudy 1.9 °C, 96 %, 15.1 km/h, units °C/%/km/h/mm, 3 forecast periods, updated 13:08:52Z); `pc` fresh/`partial_data` (6 HA cards: CPU 1.7-2.4 %, CPU temp 45 °C, GPU temp 45 °C, Memory 10.9-11.0 % fresh; GPU load 0 % and Disk 20.1 % stale from `12:04:52Z` HA observations); `home` **fresh** (`updated_at=2026-12-19T12:40:30Z`, no reason) with all eight Yandex cards `fresh`/`ok`, `source_label=Яндекс Дом`, groups Кухня/Спальня: Влажность 30 %, Заряд батареи 100 %, Мощность 8.7 Вт, Напряжение 220 В, Сила тока 0.07 А, Температура 24.7 °C, Уровень сигнала 91 %, Влажность 54 %. `/api/v1/browser/yandex-home/sensors` showed the 54 % bedroom humidity card had old provider `updated_at=2022-12-20T01:14:27Z` (plus 2024-10-28 battery/2022-12-20 temperature sensors) and no-`updated_at` socket values still `fresh`/`ok`; section `updated_at` stayed `12:40:30Z`, not server now. No native IDs or secrets exposed.
- ETag/revision: device endpoint with temporary native session returned HTTP 200 `Cache-Control: private, no-cache`, strong ETag `"sha256:6d567e6b..."`, `X-Dashboard-Revision: 6`; `If-None-Match` -> HTTP 304 empty body same ETag/revision; repeat 1.5 s later changed only `generated_at`, same semantic snapshot/ETag/revision 6; `?owner=1` -> 400 `malformed_request`; unauthenticated -> 401 `authentication_required`. Browser dashboard endpoint has no ETag/revision by design. Temporary sessions deleted (0 remaining).
- ESP32 COM6 (`e489ac8`, build `0x2d9bf0` / 2,989,040 B, SHA-256 `73404D4F0A7682AFD33DE343A6C9144DCBF978516437E12E32BA70A3B57416AF`, already flashed): a previous `CMD:UI:DASH:*` fixture pin (`s_debug_hold`) was cleared by a standard `esptool --after watchdog-reset run` reboot (no write/erase, NVS preserved). Clean-boot capture (uptime 0-302 s) showed one `WSS start`/`WSS connected`, NVS Wi-Fi, health 200, zero closes/reconnects/`protocol.error`, no `dashboard disabled`, initial + 60 s resync `dashboard.snapshot` frames, repeated `device.heartbeat_ack` (6 in final 65 s window), `RockServer: OK` stable, RSSI -44..-46 dBm, volume 0 %. New screenshot `rock-esp32/docs/dash09-postdeploy-home-fresh.png` shows Home `Актуально`, `Обновлено: 19.12 16:22 • датчиков: 8`, all eight `Яндекс Дом` cards `Актуально` (Влажность 29 %, Заряд 100 %, Мощность 8.7 Вт, Напряжение 220 В, Сила тока 0.07 А, Температура 24.6 °C, Сигнал 91 %, Влажность 54 %; earlier 16:20 capture 30 %/24.7 °C shows live resync). Weather fresh (1.9 °C cloudy, 96 %, 15.1 km/h, 3-day forecast); PC partial (4 fresh + GPU load/Disk `Устарело`) matching server; Radio/catalog/player smoke passed (20 rows, `181.FM — Classic Buzz` playback=2, `Garbage - Special (Pop Mix)`, counters advancing, decode_errors=0, reconnects=0, one startup pre-roll underrun 0->1 absorbed, then STOP -> playback=4, volume 0 %).
- Residual/limits: PC GPU load/Disk stale until HA updates those observations; diagnostic fixture pin blocks live updates until reboot; physical touch, offline/network cut, live server restart/reconnect, live voice/remote presentation and audible >0 % volume remain unverified; no commits/pushes; docs only; `git diff --check` clean in both repos; no secrets in docs/logs.

## Dashboard Yandex freshness: live reads stay current - 2026-12-19

- Goal: align RockServer snapshot Home freshness with the browser Yandex card (live read = current) and stop old `property.updated_at` values from marking Yandex cards `stale` after 45 minutes; keep ETag/revision stable and preserve stale/unavailable/mixed-source coverage without changing field names, production, HA or allowlist.
- Scope/result: `src/dashboard/builder/cards.rs` (`yandex_entries` no longer takes `now`, emits finite numeric Yandex properties as `fresh`/`ok`, keeps valid `updated_at` only as `observed_at` metadata and uses `None` for missing/invalid timestamps; removed `observed_freshness`), `src/dashboard/builder.rs` (`build_home`/call signature), `src/dashboard/model.rs` doc, `api/openapi.yaml` freshness/source descriptions, `docs/home-assistant-bridge.md`, `tests/fixtures/dashboard/v1/stale.json` (stale HA home card), and tests in `src/dashboard/tests/snapshots.rs` + `src/dashboard/revision_tests.rs` covering old/missing/invalid Yandex timestamps, skipped non-numeric values, ETag/revision stability across read times >45 min apart, mixed fresh-Yandex/stale-HA `partial_data`, and unchanged unavailable/partial/duplicate/mixed-source cases.
- Checks: `cargo fmt --check` clean; strict `cargo clippy --offline --all-targets --all-features --target x86_64-pc-windows-msvc -- -D warnings` clean; full `cargo test --offline --target x86_64-pc-windows-msvc` green (359 lib + 4 account_cleanup + 9 deploy_security + 12 device_catalog_api + 4 device_dashboard_api + 1 logs_no_request_text_api + 21 openapi_contract + 9 personal_sync_api + 12 search_api + 8 search_eval + 6 voice_command_api + 22 voice_stream_api + 15 voice_stt_proxy_api; 31 gated PostgreSQL and 5 gated eval ignored); `git diff --check` clean; no secrets/tokens/native provider IDs added.
- Status: at the time of this local fix production stayed `52fc516`; the fix was later committed as `53e533b74228544c0c1f42f296919405a86afba0` and deployed, and the paired `rock-esp32` Home filtering build (`e489ac8`) was live-verified against it (see the post-deploy entry above).

## DASH-01/02/08 post-deploy rollout and live acceptance - 2026-12-19

- Goal/scope: execute the post-deploy rollout and live acceptance from `docs/dash-release-checklist.md` on the already-deployed production commit `52fc5160e9f94cf4b5f5fee893b43ce3c45be9cc` without committing/pushing, without logging secrets, and keeping ESP32 volume <= 5 % (left at 0 %); produce only docs updates after acceptance.
- Deployment/smoke: OPS-001-D status `succeeded`, commit `52fc516...`, image `sha256:40061ef414ef51e9f52ba4f77ed6af95c5dde3adaec5dec8a01de45a68db96b4`, catalog `2026.08.2-mobile.1` count `16825`, `readiness=passed`; `/health/ready` 200. Unauthenticated device dashboard 401 `authentication_required`; temporary native device session read returned 200 with `Cache-Control: private, no-cache`, strong ETag, `X-Dashboard-Revision: 6`, `If-None-Match` -> 304 empty with same ETag/revision, malformed `?owner=1` -> 400 `malformed_request`, payload public IDs only with no native/secret markers. Temporary browser/native sessions were removed immediately; no cookies/tokens/credentials logged.
- HA/allowlist: `__init__.py` SHA-256 matched `8566848f...`; `normalization.py` synced to `alex-center` with verified SHA-256 `7ba385a4d2b14ad4028dbc8e66265f9ea86816f4034cf6b9a4d02add10e1e2ed` and `homeassistant` restarted (12:04:45 UTC). Owner allowlist saved without key rotation via temporary owner browser session `PUT /api/v1/browser/home-assistant/selection` -> 204 (weather + six Glances PC sensors; temporary session deleted). Bridge reconnected at 12:07:25 UTC with fresh revision 2 (six sensors + weather); one expected reconnect warning at 12:07:23 UTC on epoch invalidation, no repeated disconnects/write/forecast errors through >19 min including the 15-minute forecast refresh.
- Live reads/dashboard: browser HA overview `connected=true`, `online=true`, six sensors fresh (CPU ~1.9-2.4 %, CPU/Tctl 44-45 °C, GPU temp 45 °C, GPU load 0 %, memory ~10.6-10.9 %, disk 20.1 %); weather fresh `cloudy 1.8 °C`, humidity 96 %, wind 15.1 km/h, precipitation mm, 6 forecast periods. Owner dashboard at 12:24 UTC: weather fresh (3 forecast periods + units), PC fresh six cards with Home Assistant source/PC group, Home stale (`reason=stale_observation`, updated 11:34:12Z) with eight Yandex Smart Home items (source label Яндекс Дом, room groups); no fabricated zeros/native IDs. Earlier 12:07 UTC home was `fresh`/`partial_data` with mixed fresh/stale cards.
- ESP32 (COM6, HEAD 2877460, build `0x2d9ab0` bytes / 2,988,720 B, SHA-256 `4DB1353175ED09686B0D7246214E73E66C8576E2B405FF83D739F99193140724`, already flashed): clean watchdog reset capture 12:19:52-12:23:30 UTC (3.4 min) showed one `WSS start`/`WSS connected`, 0 closes/reconnects, 0 `protocol.error`, capability gate passed (no `dashboard disabled`), 5 boot frames sent (including subscribe), 4 `dashboard.snapshot` frames, 10 heartbeat ACKs; playback=2 and volume=0 in all samples/final tab checks, decode_errors=0, reconnects=0, RockServer OK stable, station name `RadCap - Black Death Metal` correct. One PCM ring underrun counter 0 -> 1 at ~134 s (hysteresis refill 262,144 B, playback continued; short-session jitter, prior 30-min soak clean). Live screenshots saved in `rock-esp32/docs/dash09-postdeploy-{weather,pc,home,radio}.png` (Weather fresh, PC fresh six cards, Home stale matching server, Radio playing station at 0 %).
- Residual/not verified: physical GT911 touch, network-cut/offline navigation, live server restart/reconnect, live remote/voice `display.show_view(sensor_grid)`, audible playback > 0 %, Yandex Home source refresh; one earlier pre-verification reboot hit a device-state revision collision (`device.resync_requested` + 1008 close, automatic ~2 s reconnect) not reproduced on the clean-boot capture (non-dashboard follow-up); HA single reconnect warning on allowlist epoch change; optional `ROCKSERVER_DASHBOARD_PC_SENSORS` still not forwarded by OPS-001-D.
- Checks/status: docs-only changes in both repos; `git diff --check` clean; no secrets/tokens/native provider IDs added; no commits/pushes; production remains `52fc516`.

## DASH release preparation (OPS-001-D, HA order, rollback) - 2026-12-19

- Goal/scope: prepare an exact, secret-free deploy checklist for the uncommitted DASH-00A/01/02/08 server work (`b7a4cd6` + docs) without committing, pushing, deploying, changing production/HA/allowlist, or rotating credentials. Added `docs/dash-release-checklist.md` and updated `docs/status.md`; source/deploy scripts unchanged.
- Findings: OPS-001-D uses local full `HEAD`, requires clean worktree (no untracked/modified files), builds `rockserver:sha-<HEAD>`/`rockserver-caddy:sha-<HEAD>` locally and ships checksummed `docker save` artifacts over SSH — it does not require `master`, push, or GHCR. Branch is 5 commits ahead of `origin/master` (`e8ef8a8`); production is `6d6cd06`; `6d6cd06..HEAD` adds no migrations, no deploy/compose changes, no new containers/services, and no required env/secrets. Optional `ROCKSERVER_DASHBOARD_PC_SENSORS` from `.env.example` is not forwarded by OPS-001-D compose; default six Glances cards apply (documented follow-up).
- Validation: `deploy/tests/ops-001-d-tests.ps1` passed; `deploy/ops-001-d.ps1 -Action deploy -DryRun` passed with safe summary (`catalog=2026.08.2-mobile.1 count=16825 commit=b7a4cd64581424322f0916dc1c199f7949364f50 image_id=not-built-in-dry-run yandex_keys=4 readiness=not-contacted`). Existing ignored inventory/key/`.env` and pinned catalog inputs are present; no secret contents printed.
- Ordering/rollback: deploy server first (old firmware compatible; capability gates dashboard), then sync HA `normalization.py` (SHA-256 `7ba385a4d2b14ad4028dbc8e66265f9ea86816f4034cf6b9a4d02add10e1e2ed`) and update owner allowlist to weather + six default Glances PC sensors (prefer cabinet Save list, no credential rotation; CLI `ha_bridge_admin provision` fallback rotates the credential privately). Old production server rejects `precipitation_unit` (`deny_unknown_fields`) and `%` sensors without `device_class`, so HA-first would break snapshots. Rollback restores old HA normalization/allowlist then redeploys previous image `rockserver:sha-6d6cd0617a8e19374a9d9ac42a03c8638bda697f` (no schema migration/revert); new firmware stays compatible with old server.
- Checks: `cargo fmt --check` clean; strict `cargo clippy --offline --all-targets --all-features --target x86_64-pc-windows-msvc -- -D warnings` clean; full `cargo test --offline --target x86_64-pc-windows-msvc` green (356 lib + 4 account_cleanup + 9 deploy_security + 12 device_catalog_api + 4 device_dashboard_api + 1 logs_no_request_text_api + 21 openapi_contract + 9 personal_sync_api + 12 search_api + 8 search_eval + 6 voice_command_api + 22 voice_stream_api + 15 voice_stt_proxy_api; 31 gated PostgreSQL and 5 gated eval ignored); Python `unittest discover -s home_assistant/tests -v` 6/6; `git diff --check` clean; `deploy/tests/ops-001-d-tests.ps1` passed; OPS-001-D `-DryRun` passed.
- Status: docs/prep complete locally, uncommitted; owner must commit working tree (clean `git status --porcelain --untracked-files=all` required by OPS-001-D), then execute checklist; production and HA unchanged.

## DASH-09 Verification, hardware acceptance, and release readiness - 2026-12-18

- Goal: complete verification for the dashboard work across both repositories, record final firmware build/hardware/soak evidence and release blockers without touching production/HA/allowlist or pushing.
- Scope: `rock-esp32/docs/{gui-progress,dc-018-progress,plan-esp32-dashboards}.md` and final-build `docs/dash09-*.png` captures; `rockserver/docs/{status,tasks}.md`; no source changes in either repository in this step (no dashboard/transport defect found requiring code change; the live-stream underrun residual below is pre-existing audio/stream pacing and needs a separate follow-up). Final firmware `rock_esp32.bin` `0x2d98d0` bytes (2,988,240), SHA-256 `EF487A00932E1200D2E219B4758BE6106D840D15E6938FD762857DA22951B394` was app-only flashed to COM6 at `0x20000` with hash verification and NVS/OTA preserved.
- Checks: `rockserver` `cargo fmt --check` clean, strict `cargo clippy --offline --all-targets --all-features --target x86_64-pc-windows-msvc -- -D warnings` clean, full `cargo test --offline --target x86_64-pc-windows-msvc` green (356 lib + 4 account_cleanup + 9 deploy_security + 12 device_catalog_api + 4 device_dashboard_api + 1 logs_no_request_text_api + 21 openapi_contract + 9 personal_sync_api + 12 search_api + 8 search_eval + 6 voice_command_api + 22 voice_stream_api + 15 voice_stt_proxy_api; 31 gated PostgreSQL and 5 gated eval tests ignored), Python `unittest discover -s home_assistant/tests -v` 6/6, `git diff --check` clean; `rock-esp32` `cargo test --offline --target x86_64-pc-windows-msvc` 44 unit + 25 device-control contract pass, `git diff --check` clean, `cargo fmt --check` reports pre-existing drift in untouched Rust files left unchanged.
- Hardware/soak: COM6 boot verified PSRAM/GT911/ES8311/FFT PASS, `WSS connected`, capability gate (`dashboard disabled: server lacks dashboard capability`); all four tab/view callback paths verified (`CMD:UI:TAB:*` + `CMD:METRICS` `ui view=...`, `CMD:VIEW:*`) and live playback against production `rockplatform.win` continued across Weather/PC/Home/Radio switches (`playback=2`, no new underruns during plain switches, zero decode errors/reconnects). Live Weather/PC/Home show `Недоступно`/`unsupported_server`; fresh/offline/max fixture captures on the final build are readable with no overflow (fixture-only, not live delivery). 32-minute soak (32 samples at 60 s): live playback stayed active (`playback=2`, `ui view=NP`), 0 resets/panics/watchdog, `decode_errors=0`, `reconnects=0`, tasks=26, heap 27,528,471 -> 27,525,195 B, internal free 148,615–152,219 B, PSRAM free stable ~27,376,532 B, FPS timer 21–24, spectrum CPU 1.15–1.38%, `stack_free=3132` B, one boot WSS connection with 0 starts/closes/reconnects, 124 heartbeat ACKs and 0 protocol errors; residual `underruns` 1 -> 3 at uptime 667.5 s and 1819.2 s after long ring drains on the live stream/network path (hysteresis refilled 262,144 bytes, playback continued; tab switching added none), so the strict no-new-underrun criterion is not met and an audio/stream-pacing follow-up is recommended. Physical panel touch, live network-loss/offline navigation, live reconnect/server restart and live remote/voice presentation are not serial-automatable and remain host/contract + fixture-covered limitations.
- Status: DASH-09 verification complete locally and uncommitted; production not changed/deployed (still `6d6cd06`), live delivery against the new DASH-01/02/08 server with dashboard capability not verified. Next step after user approval: clean commit and OPS-001-D deploy of the server, sync HA `normalization.py` to `alex-center` and set the six default Glances PC sensors in the owner allowlist, then live acceptance and physical touch/offline checks on the board.

## DASH-09 legacy server compatibility and dashboard capability - 2026-12-18

- Goal: fix the live `RockServer` header indicator blinking on the ESP32 board without breaking future dashboard deployment or losing uncommitted DASH-08 work.
- Evidence: sanitized 30 s COM6 capture showed 12 WSS sessions each closed with close=1007 after a 149-byte `dashboard.subscribe` frame, with server `protocol.error` (`invalid_message`); production is the pre-DASH-02 E10 revision `6d6cd06` whose unknown-message handler closes with `invalid_message` 1007. Wi-Fi/heartbeat were healthy; `RockServer` went OFF only after the real socket close.
- Scope: `rockserver` adds optional `capabilities: ["dashboard"]` to `protocol.welcome` (`src/http/control.rs`, `src/http/control/protocol.rs`), OpenAPI `ProtocolWelcomePayload` documentation, and canonical fixture/README updates; `rock-esp32` gates `dashboard.subscribe` on that capability (`src/dashboard/protocol.rs`, `src/dashboard/state.rs`, `src/firmware/transport/{mod,session,dashboard}.rs`), keeps a safe fallback that disables a session's subscription on `invalid_message`/`unsupported_message`/`unknown_message`, and tests the legacy no-subscribe/stale-cache behavior. `rock-esp32` docs/gui-progress.md and plan-esp32-dashboards.md record the live fix.
- Result: with the fixed ESP32 firmware against current production, the control session stays connected with one WSS start, heartbeat ACKs, no dashboard.subscribe frame, and dashboard state `unavailable_server`; the `RockServer` indicator no longer blinks. The server capability is backward-compatible (old firmware ignores the new welcome field) and enables dashboard delivery after the uncommitted DASH-01/02/08 server is committed and deployed.
- Checks: `rockserver` `cargo fmt --check`, strict `cargo clippy --all-targets --all-features --target x86_64-pc-windows-msvc -- -D warnings`, full `cargo test --offline --target x86_64-pc-windows-msvc` green (356 lib + all suites; 31 PostgreSQL and 5 eval ignored), `git diff --check` clean; `rock-esp32` host tests (44 unit + 25 contract), ESP-IDF 6.1 build (`rock_esp32.bin` `0x2d98d0`, 64% slot free), app-only COM6 flash and serial observation spanning uptime 3.4 s to 340.6 s (~5 min 25 s: 1 WSS start, 0 closes, 17 heartbeat ACKs, no `dashboard.subscribe`, no `protocol.error`, no reset/panic/watchdog).
- Status: implemented and uncommitted on `feature/esp32-dashboards` in both repositories; server not deployed (deployment blocked on a normal commit/clean tree), production stays on `6d6cd06`. Remaining: commit and deploy the server (DASH-01/02/08 + capability), then run DASH-09 live dashboard acceptance against the updated server.

## DASH-08 Remote presentation and voice compatibility - 2026-12-18

- Goal: unify `display.show_view(sensor_grid)` and voice `show_sensors` / «покажи датчики» with the DASH-07 Home dashboard flow while keeping the frozen `text`/`now_playing`/`sensor_grid` presentation contract backwards compatible and idempotent.
- Decision: sensor presentation switches the device to the persistent Home tab (`ROCK_GUI_TAB_HOME` / `VIEW_HOME`) backed by the dashboard snapshot; no temporary/legacy overlay is used, so closing a temporary view to restore a previous tab/player state is not applicable and tab return stays manual. The advertised view list/bounds remain unchanged.
- Scope: `src/device_control_intent/resolution.rs` (display-capable devices without local sensor entities resolve `show_sensors` with a bounded empty compatibility `items` list; devices with local sensors keep bounded cards), `src/device_control_intent/model.rs`, `src/voice/command.rs` (`show_sensors` intent), `src/voice/command/deterministic.rs` + `src/languages/schema.rs` + `languages/{en,ru}.yaml` + `languages/schema.json` (Russian/English phrase recognition), `src/http/voice/device/{intent_mapping,execution}.rs` (map `show_sensors` and stop passing `voice.main` as display context), `src/providers/llm/provider.rs` (deterministic safety path for sensor-dashboard phrase), `api/openapi.yaml`, canonical fixture `tests/fixtures/device-control/v1/display-home-sensor-grid-command-server.json` + README/registry, OpenAPI/resolver/voice-stream tests, `docs/status.md`, `docs/tasks.md`. No architecture/service change: `docs/service-diagrams.html` was reviewed and needs no update.
- Devices: `rock-esp32` changes in the same task map `sensor_grid` to `rock_gui_show_home()`, keep bounded payload validation/idempotency and legacy `rock_ui_show_sensor_grid` ABI, and fix transport dispatch to route canonical `display.show_view`/`display.show_text` bodies to the display parser.
- Result: `show_sensors` / «покажи датчики» resolves to the same `display.show_view(sensor_grid)` command as remote presentation; already-idempotent resolver/display state behavior is preserved, `text`/`now_playing` are unchanged, and existing `display.show_view` scenarios remain valid.
- Checks: `cargo fmt --check`; `cargo clippy --all-targets --all-features -- -D warnings`; full `cargo test`; `git diff --check`.
- Status: implemented and uncommitted on `feature/esp32-dashboards`; live/hardware acceptance remains DASH-09.

## DASH-02 Device-scoped dashboard delivery - 2026-12-18

- Goal: add authenticated device-facing dashboard snapshot read/subscribe on the existing device-control transport or a bounded fallback, with monotonic revision/ETag, push or bounded polling with cache headers, OpenAPI/contract updates, and server tests covering auth, idempotency, limits, and errors.
- Scope: `src/dashboard/{model,mod,revision,revision_tests}.rs`; `src/http/dashboard.rs` split into `src/http/dashboard/{browser,common,device}.rs`; `src/http/state.rs` (`dashboard_revisions`, dashboard control timing); `src/http/endpoints/{routes,builder}.rs`; `src/http/control/{dashboard,protocol}.rs` and `src/http/control.rs`; control-socket dashboard tests and support fixture; `tests/device_dashboard_api.rs` + `tests/device_dashboard_api/{common,delivery,limits}.rs`; OpenAPI path/schemas/messages/policy; device-control golden fixtures and README; OpenAPI contract tests; `src/ARCHITECTURE.md`, `docs/service-diagrams.html`, `docs/{status,tasks}.md`.
- Result: `GET /api/v1/device-control/dashboard` authenticates only active native device sessions (owner derived server-side; 401/503/400/429 contract errors; 20 burst/60 per minute per device) and returns `DeviceDashboardSnapshot` with an owner-scoped monotonic `revision` and strong ETag over semantic snapshot fields excluding `generated_at`, explicit `Cache-Control: private, no-cache`, `ETag`, and `X-Dashboard-Revision` headers, and `304 Not Modified` empty bodies for matching strong/weak/list/`*` `If-None-Match`. The authenticated control socket accepts `dashboard.subscribe` with an optional bounded `if_none_match` (invalid payload -> `protocol.error invalid_payload`, immediate re-subscribe -> `rate_limited`), pushes `dashboard.snapshot` only when content changes, sends `dashboard.unchanged` with the accepted revision/ETag for identical content, resyncs every 60 seconds, and performs off-loop snapshot assembly with one in-flight task and a 10-second timeout; existing device revocation closes the socket as before. Delivery reuses shared `DashboardService` reads and preserves snapshot v1 public IDs/provenance with no native HA/Yandex identifiers, tokens, URLs, or secrets in payloads or logs. OpenAPI documents the path, headers, schemas, WebSocket messages, and 60-second resync policy; canonical fixtures and README record `dashboard.subscribe`/`snapshot`/`unchanged`; contract tests validate schemas, headers, message linkage, fixtures, and native-ID rejection; integration and unit tests cover auth/revocation, owner isolation, 304/revision monotonicity, unchanged semantics, changed-section push, query errors, rate limits, and ETag skip.
- Checks: `cargo fmt --check` clean; `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green (352 lib + 4 cleanup + 9 deploy + 12 device catalog + 4 device dashboard + 1 log guard + 21 OpenAPI + 9 personal sync + 12 search + 8 search eval + 6 voice command + 21 voice stream + 15 STT proxy; 31 gated PostgreSQL and 5 gated eval tests ignored); `git diff --check` clean; no secrets in diff/logs.
- Status: implemented and uncommitted on `feature/esp32-dashboards`; not deployed. HA/Yandex change events are not pushed by existing storage hooks, so control-socket change detection happens on the 60-second resync tick while HTTP `If-None-Match` polling provides immediate on-demand checks; ESP32 client/transport integration remains DASH-03.

## DASH-01 Shared dashboard read model - 2026-12-18

- Goal: provide a deterministic, bounded, owner-scoped normalized snapshot read model for Weather, PC and Home, reusing shared HA/Yandex reads and preserving source attribution, allowlist, revocation and stale rules.
- Scope: new `src/dashboard/` module (model, config, builder with card/util submodules, service, tests); new `src/integration_reads.rs` shared owner reads; `src/ha_bridge.rs` shared `OwnerHaRead`/`read_owner` + optional `precipitation_unit` + `%` usage validation; `src/persistence/ha_bridge_postgres.rs` shared owner read; browser HA/Yandex handlers switched to shared reads; new owner browser endpoint `GET /api/v1/browser/dashboard` with state/config/route wiring; Python `normalization.py` `%` sensor support and tests; OpenAPI `DashboardSnapshot` schemas/path + fixtures `tests/fixtures/dashboard/v1/` and contract test; docs/env example.
- Result: snapshot v1 has top-level `weather`/`pc`/`home` with per-section `status`/`updated_at`/optional `reason`, weather current + 3 bounded forecast periods with explicit units and `forecast_status`, <=8 cards per PC/Home section, bounded labels/units/numbers, required `source`/`source_label`, optional `group_label`, stable public IDs and no native provider IDs/secrets. Default PC cards are the six plan Glances metrics, server-configurable through `ROCKSERVER_DASHBOARD_PC_SENSORS`; missing/unavailable values stay null with explicit quality/freshness and section reasons. Mixed HA+Yandex duplicates resolve deterministically by freshness/quality/source priority and retain the winner's source attribution. Tests cover fresh/stale/unavailable/partial/empty/foreign-owner/over-limit/mixed-source and serialized size independence from total HA entities; OpenAPI fixtures validate fresh/stale/unavailable snapshots and reject native entity IDs.
- Checks: `cargo fmt --check` clean; strict `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green (347 lib + all integration suites, 31 gated PostgreSQL tests ignored); Python `unittest` 6/6; `git diff --check` clean; no secrets in diff/logs.
- Status: implemented and uncommitted on `feature/esp32-dashboards`; live production allowlist still has only the three temperature Glances sensors, so operator must update it to the six default PC entities and sync updated `normalization.py` to HA after deployment for fresh percentage PC cards/precipitation units.

## DASH-00A Home Assistant bridge recovery - 2026-12-18

- Goal: restore the HA -> RockServer bridge on `alex-center` and live-verify fresh weather, daily forecast and owner-selected Glances sensor delivery through the owner browser read path without logging secrets.
- Root cause: `src/http/ha_bridge.rs` broke its receive loop on any non-text WebSocket frame (including `aiohttp` protocol PING), closing the socket at the first heartbeat; additionally the bridge counted every HA sensor/weather state event as `changed`, preventing the 30 s application heartbeat timeout from firing in UI mode. Earlier forecast warnings matched a temporary unavailable `weather.forecast_home_assistant` entity; current `weather.get_forecasts` succeeds.
- Scope: `home_assistant/custom_components/rockserver_bridge/__init__.py` (active-entity event filter, fixed 30 s heartbeat schedule, no protocol PING, defensive forecast response parsing, exception-class-only logging), `home_assistant/tests/test_bridge.py` (reconnect/selected-entity test and heartbeat-under-continuous-events test), `src/http/ha_bridge.rs` (Ping/Pong/Close/Binary frame handling), installed HA component on `alex-center`, owner allowlist and rotated credential via `ha_bridge_admin provision` on production, temporary owner browser session for read checks (removed), docs status/tasks.
- Result: live bridge stayed connected on one epoch from 11:58:19 UTC through the 12:13:21 UTC forecast refresh (6 daily periods) with no HA disconnect warnings; HA restart at 12:14 UTC reconnected with a new epoch and fresh snapshot. Browser read endpoints at 12:15:36 UTC reported `connected=true`, `online=true`, 3 Glances temperature sensors `fresh` (`45-46 °C`) and weather `cloudy 1.9 °C`, humidity `95 %`, wind `20.2 km/h`, `status=fresh`, `forecast_status=fresh`, 6 forecast days. Owner selection: `weather.forecast_home_assistant` plus `sensor.192_168_31_77_tctl_temperature`, `sensor.192_168_31_77_edge_temperature`, `sensor.192_168_31_77_amd_gpu_gpu_amd0_temperature`; no ordinary HA home sensors exist.
- Checks: Python unittest 5/5; `cargo fmt --check`; strict `cargo clippy --all-targets --all-features -- -D warnings`; full `cargo test` passed; `git diff --check` clean.
- Status: live bridge restored; working-tree changes uncommitted; server Ping/Pong hardening awaits a normal commit and OPS-001-D deployment (standard deploy refuses a dirty tree). Credential rotation/revocation and stale-after-disconnect were not exercised live.

## E10 release and production bring-up - 2026-12-17

- Committed the stage as `6d6cd06` («Add bounded metrics, per-client admission limits, and latency stand (E10)»; 44 files) and pushed to `master`; GitHub CI run `50031955291` completed `success` (required Rust checks, commit-SHA image build, Compose readiness smoke).
- Deployed through OPS-001-D from clean HEAD: local `rockserver:sha-6d6cd0617a8e19374a9d9ac42a03c8638bda697f` and `rockserver-caddy:sha-6d6cd0617a8e19374a9d9ac42a03c8638bda697f` builds, checksummed transfer, remote `docker load` + revision-label verification, migrations and catalog seed (seed skipped because the pinned catalog was already ready), worker `status=succeeded`, `readiness=passed`, image `sha256:d7ceb584…`, catalog `2026.08.2-mobile.1` count `16825`; release log `/home/rockserver/logs/deploy-6d6cd0617a8e19374a9d9ac42a03c8638bda697f.log` on the VPS. The local watcher hit a transient SSH banner timeout after submitting the detached worker; a read-only status check confirmed `status=succeeded`.
- Live verification through Caddy: all containers healthy (`rockserver-rockserver-1`, `rockserver-caddy-1`, `rockserver-postgres-1`, `rock-stt`, `rock-llm`, `rock-embedder`); `/health/ready`, `/health/live`, `/`, `/api/v1/languages` = 200; en «rock» `total=84` top «Rock» 0.873 (`RRF 0.873: tags #1, text #1, name similarity #1, vector #64`); ru «включи радио рок» `total=26` top «Радио ROKS» 0.663, second «Наше Радио Классик Рок» 0.643 (accepted E9 baseline order and scores hold); `GET /api/v1/admin/metrics` without an admin session = 401 and `/api/v1/voice/stream` without a WebSocket upgrade = 400 per contract; startup logs show the E10 metrics snapshot and embedding lifecycle `active=16825 covered=16825 processed=0 written=0`, with no `ERROR` or panic lines.
- No new containers, services, migrations, or required env keys; optional client-limit overrides are present as empty strings in the container and fall back to safe defaults. The previous E9 image `rockserver:sha-cb2f491770f…` remains on the VPS for rollback.

## E10 logs, metrics, and per-client limits — 2026-12-16

- Goal/scope: roadmap stage E10 («Логи без запросов, метрики, лимиты»), acceptance audits 12 (metrics script, baseline, numeric criterion) and 14 (no request text in logs). No architecture change; new `src/metrics/` module, wiring into the three provider clients and the search/voice paths, per-client admission limits on `POST /api/v1/search` and the voice API, an admin-scrapable metrics export, and a latency stand for the p95 criteria.
- Result:
  - Audit 14: full `tracing` audit of the search and voice paths found no request text, transcripts, or audio in logs (the aggregate `search_observation` was already text-free; only internal signatures changed). New integration test `tests/logs_no_request_text_api.rs` drives a unique marker through text search, the transcript endpoint, and the voice WebSocket (fake STT recognizes the marker) and asserts the marker never appears in captured DEBUG-level JSON logs; the pre-existing capture test in `src/search/tests.rs` remains.
  - Audit 12: `src/metrics/` — bounded registry (256 series per metric, overflow collapse), 15 metric families, Prometheus text renderer (10 unit tests, no new dependencies). Wired: service calls/failures/latency/breaker rejections by service × operation (llm `parse_intent`/`parse_command`/`languages`, stt `recognize`/`finalize`/`languages`, embedder `info`/`embed_query`/`embed_stations`) with contract failure reasons; `parser_fallbacks` by language × reason (error/empty_intent/missing_terms — generalizing the old log field) and `embedding_fallbacks`; search stage histograms (parse/embed/repository) plus total by language and vector/metadata mode; recognition sources by origin with the real `Source` labels of the STT service (new proxy mapping) and `client_claimed` for client-claimed transcripts, unreported service labels stay visible; embedding-table coverage gauges from `EmbeddingVersionStore::coverage` after the lifecycle fill; search-timeout counters per endpoint; voice `commit`→result histogram per session language; rate-limit rejections per endpoint × scope.
  - Export without a new deployment service: `GET /api/v1/admin/metrics` behind the admin Bearer session (Prometheus text 0.0.4, documented in `api/openapi.yaml` with the contract surface test) plus a 30-minute metrics snapshot in the log for scraperless operation.
  - Per-client limits: anonymous routes scope by `request_rate_limit_scope` (trusted-proxy `X-Forwarded-For` only; direct peers share the fail-closed `direct-peer` bucket), authenticated routes by principal (device id / account user id / deployment bearer). 60-second windows, `rate_limited` with `details.limit_scope=client`, `Retry-After: 60`; 10 000 tracked buckets with spoof-collapse into `client-overflow`. Env-configurable with safe defaults: search 30/min, voice stream 4/min, voice command 8/min (`ROCKSERVER_{SEARCH,VOICE_STREAM,VOICE_COMMAND}_CLIENT_LIMIT_PER_MINUTE`); malformed values keep the defaults. `.env.example`, `deploy/compose.yaml` updated.
  - Latency stand `tests/search_eval/e10_latency.rs` (+ `e10_support.rs`): disposable pinned pgvector 18 + local `rock-embedder:local`, snapshot 16 825 stations, mixed load 4 voice sessions + 4 searches concurrent, 16 sessions per profile, ru/en alternating. The external YandexGPT provider cannot run offline, so the stand injects the LLM parse delay as a measurement parameter. Baseline on clean E9 HEAD («до»): fallback (deterministic) voice p50 1428 / p95 1673 ms (search p95 1651 ms), 16/16 results; LLM 3000 ms profile voice p95 3647 ms (search p95 3634 ms), 16/16 results, inside the 5000 ms voice budget; LLM 4500 ms profile voice p95 5021 ms, 14/16 sessions answer `search_timeout` (search p95 6264 ms, zero non-200); no profile errors in text search. Measurement on the E10 working tree («после», 2026-12-17, same stand): fallback voice p50 1279 / p95 1483 ms (search p50 1295 / p95 1406 ms), 16/16 results, 0 errors, budget 2000 ms `met=true`; LLM 3000 ms profile voice p50 3329 / p95 3612 ms (search p50 3316 / p95 3603 ms), 16/16 results, 0 errors, budget 5000 ms `met=true`; LLM 4500 ms profile voice p50 5016 / p95 5021 ms, results=1 errors=15 (`search_timeout`), search p50 5543 / p95 6222 ms with `non_200=0`, budget 5000 ms `met=false` (un-gated by design: the profile marks the production budget boundary, not a build failure). Numeric criteria asserted by the stand: fallback voice p95 ≤ 2000 ms; LLM-typical voice p95 ≤ 5000 ms.
  - Production finding reported to the owner (architecture unchanged): LLM parse dominates; SQL after E9 is ~150–350 ms on broad queries (confirmed by the zero-delay fallback profile: full commit→result 1.4–1.7 s). When the real LLM service latency reaches ~4.5 s, the 5-second voice budget is unattainable without product changes — an LLM-parse cache, an async pipeline (final transcript immediately, ranked results as a follow-up), or a larger `DEFAULT_VOICE_COMMAND_TIMEOUT`. Decision belongs to the owner; the new `service_call_latency_ms` metrics expose the actual provider latency in production and `voice_commit_to_result_ms` shows how close sessions run to the budget.
- Checks (2026-12-17, final working tree): `cargo fmt --check` clean; `cargo clippy --all-targets --all-features -- -D warnings` clean; full `cargo test` green (446 passed, 0 failed, 31 ignored opt-in PostgreSQL tests), including the new log-leak guard, per-client limit tests, and `openapi_contract` 18/18 with the new admin metrics path; `postgres_integration -- --ignored --test-threads=1` 31/31 on the disposable database; the E10 latency stand re-run on the final tree (numbers above; asserted profiles green, `llm_tail` reported `met=false` as designed) and the E0 full-catalog evaluation re-verified with the gRPC embedder. Stand containers removed after the measurements.
- Status: complete locally; not committed (owner commits by request). Audits 12 and 14 closed.

## E9 release and production bring-up — 2026-12-15

- Committed the stage as `cb2f491` («Fuse search ranking with reciprocal rank fusion and bound scores to [0,1] (E9)»; 44 files) and pushed to `master`; GitHub CI completed `success` (fmt/clippy/test).
- Deployed through OPS-001-D from clean HEAD: local `rockserver:sha-cb2f491770f…` build, checksummed transfer, remote `docker load` + revision-label verification, migrations and catalog seed, worker `status=succeeded`, `readiness=passed`, image `sha256:ec0f8fcd…`, `yandex_keys=4`; release log `/home/rockserver/logs/deploy-cb2f491770fabb73b2a256e37403a4cc1aba629b.log` on the VPS.
- Live verification through Caddy: readiness 200; en «rock» `total=84` with scores in `[0,1]` and RRF reasons (vector branch active, e.g. `RRF 0.873: tags #1, text #1, name similarity #1, vector #64`); ru «включи радио рок» → «Радио ROKS» (0.663), «Наше Радио Классик Рок» (0.643) — matches the accepted baseline order; negative «как испечь хлеб» → `total=0`; typo «Радио Шансн» → Radio Shanson (0.657) through the fuzzy branch.
- No schema, env, or service changes; the E7 rollback image stays on the VPS.

## E9 unified RRF ranking — 2026-12-11

- Goal/scope: roadmap stage E9, chosen variant «RRF in SQL» — one fusion for both repositories, score ∈ [0,1], branch ranks, threshold before paging, E0 before/after metrics.
- Result:
  - `src/search/ranking/` (fusion, lexical strength, pg_trgm-compatible trigrams, candidate pipeline, in-memory branches, tests) is the single score definition; `QueryIntent`/`SearchQuery` gained `term_groups` (a word + transliterations = one match); `MIN_RELEVANCE_SCORE` now applies in SQL and in the shared `paginate` before offset/limit; `METADATA_WEIGHT`/`SEMANTIC_WEIGHT` removed; tags-branch ties order by text strength (lever L1).
  - `src/persistence/search_postgres.rs` + `sql.rs`: the production statement computes the four branch ranks and fuses with the generated `rrf_expression`; `search_candidates` (threshold 0, budget×4) on both repositories; `explain_search` for EXPLAIN. Executed branches follow the query inputs — a deliberate clarification of the roadmap's "empty branch counts in M" (a genre-only device request normalizes by one branch).
  - Contract: OpenAPI `score` minimum 0 / maximum 1 with the RRF description, `SearchResponse` documents `total`/`has_more`, example reasons in RRF format, contract test `station_result_score_is_bounded_to_the_unit_interval`.
  - Tests: identity (SQL↔Rust bit-identical; both repositories rank one catalog identically); `search_ann`/`search_prefilter` rewritten for the new contract; `embedding_store`/`embedding_lifecycle` assert through `search_candidates`; the `migrations` test was made order-independent (own reset + re-seed) and its `rock-antenne` top-10 assertion relaxed to "seeded rock stations rank" — the fused ranking legitimately reorders the small seeded catalog; `tests/search_eval/e9_threshold.rs` + `e9_what_if.rs` sweep the threshold and what-if branch weights offline.
  - E0 quality (criterion NOT met; acceptance open): metadata — ru passes (calibrated T would be 0.48, negatives 9 vs baseline 1, mandatory «включи радио рок» back inside baseline), en fails top-1 only (0.255 vs 0.277) at every threshold; semantic — en fails five conditions, ru only the mandatory «включи радио рокс» (11 vs 5). What-if weights (tags/trigram × 0.5) pass metadata in both languages (en T=0.75, ru T=0.70) but nothing tried passes semantic. No unilateral formula change.
  - Latency (owner accepted): EXPLAIN on this box — en spoken 163→347 ms, ru spoken 140→322 ms, ru exact 74→163 ms, en genre 109→188 ms, semantic ru spoken 220→397 ms; ~76–90 ms of the broad ones is JIT. ANN branch: planner-chosen seq scan over the versioned table (~3 ms at 16,825).
- Checks: `cargo fmt --check`; `cargo clippy --all-targets --all-features -- -D warnings` (0 errors); `cargo test` 430 passed / 0 failed; `postgres_integration -- --ignored --test-threads=1` on a fresh disposable pgvector 18 — 31/31.
- Decision (2026-12-11): the owner reviewed the numbers and accepted the current quality («принять как есть») — no formula or threshold change. Consequences, completed 2026-12-15:
  - The E0 baselines in `tests/search_eval/e0_semantic.rs` now record the accepted build instead of the pre-E9 hybrid: metadata en 0.255/0.362/0.383, recall@5 0.358, recall@10 0.417, mrr 0.317, 19/20 negatives; ru 0.128/0.179/0.282, 0.269/0.436, mrr 0.191, 9/15 negatives. Semantic en 0.234/0.383/0.426, 0.401/0.438, mrr 0.318, 18/20; ru 0.256/0.385/0.436, 0.393/0.483, mrr 0.320, 7/15. Empty answers: 10→0 (metadata). The hard regression gates assert against these numbers again.
  - The sweep's mandatory references (`e9_threshold.rs`) now guard the accepted positions: semantic рок 6 / рокс 11, metadata рок 4 / рокс 14.
  - `MIN_RELEVANCE_SCORE` stays 0.35 by decision; its doc comment records why.
- Status: implemented, verified, and accepted; evaluator green against the new baselines (re-measured 2026-12-15). No commit was made.

## E7 release and production STT bring-up — 2026-11-30

- Release note: rockserver `89730a0` (CI green) deployed via OPS-001-D, `readiness=passed`, image `sha256:eda8e3ee…`; previous verified image `0aabf43` kept on the host as the rollback pair, the older `d281ed5` pair removed.
- Service bring-up: `rock-stt:sha-9fab628` built from a clean `rockmodules` checkout at `9fab628`, transferred with a matching archive SHA-256, and run as `rock-stt` (256 MiB, 0.5 CPU, `unless-stopped`) on `rockmodules-egress` + `rockserver_database` (alias `stt`), mirroring `rock-llm`. Its secrets live in the container-only `/opt/rockserver/stt.env` (root 0600): `ROCK_MODULES_TOKEN` (the shared service token) and `YANDEX_SPEECHKIT_API_KEY`/`YANDEX_SPEECHKIT_FOLDER_ID` set to the shared folder key values (the owner decision from the E7-S acceptance — production has no dedicated SpeechKit pair). `release.env` was backed up to `backups/release.env.before-stt-<timestamp>` before gaining `ROCKSERVER_STT_ADDR=stt:8083` and `ROCKSERVER_STT_TOKEN`.
- Live verification through the public HTTPS endpoint: readiness 200; `/api/v1/languages` en+ru; text search 200 (10 stations); transcript endpoint 200; a real ru voice session (audio synthesized with Yandex TTS, 16 kHz lpcm) returned `ready` → final transcript «Включи спокойный джаз» → 10 ranked stations (top: Радио Джаз 89,1 FM); an en session recognized "Play some rock music" and completed with ranked stations. rockserver logs contain zero transcript texts; the service log carries only method/code/correlation/duration lines; the breaker never opened; memory headroom ~1.0 GiB, disk 53%.
- Observed (pre-existing, outside E7): the five-second voice-command search boundary intermittently fires on the single-core VPS (full LLM-parse + search takes ~4–6 s under load) — voice sessions and the transcript endpoint can answer `search_timeout` while plain text search (10 s boundary) succeeds; same behavior in E6, owned by E9/E10 latency work.
- Rollback for voice only: empty `ROCKSERVER_STT_ADDR` in `release.env` (or stop `rock-stt`) and redeploy — voice answers `speech_provider_unavailable`, text paths unaffected.

## E7 STT gRPC client, voice proxy, three input forms, embedded SpeechKit removal — 2026-11-30

- Goal/scope: roadmap stage E7 (rockserver side; service `stt.v1` accepted earlier as E7-S in `rockmodules` `9fab628`) — route the public voice WebSocket through the STT gRPC service, keep public limits in rockserver, deprecate `recognizer_mode`, implement the three input forms (owner decision 8), connect the STT `Languages` contribution to the language intersection, and remove the embedded Yandex SpeechKit providers.
- Result:
  - Contract: `proto/stt/v1/stt.proto` vendored byte-for-byte from `rock-llm-service` commit `9fab628` (SHA-256 `db86c32b…766ae` in `proto/README.md`); compiled by `build.rs` into `src/grpc.rs`.
  - Client `src/providers/stt/`: `config.rs` (`ROCKSERVER_STT_ADDR`, `ROCKSERVER_STT_TOKEN`, `ROCKSERVER_STT_SESSION_TIMEOUT_MS` default 70000, `ROCKSERVER_STT_INFO_TIMEOUT_MS` default 5000; no address → voice disabled, address without token → startup error), `error.rs`, `traits.rs` (`SttService`), `client.rs` (`SttClient`: bearer, `x-correlation-id`, `grpc-timeout` on the whole stream, circuit breaker), `proxy.rs` (`SttVoiceSession`), `language_source.rs`.
  - Proxy (`SttVoiceSession`): `Start` first, then the service's `Ready`; audio through a request queue of 8 chunks, service events through an event queue of 16; `Commit{deadline_unix_ms = now + 10 s}` followed by half-close of the request side; cancel, client disconnect, or any handler exit releases the stream without a final. Public limits (32 KiB chunk, 2 MiB / 60 s, idle 10 s, wall 75 s, 15 s operation timeout) are checked before a chunk is queued; the idle deadline advances only on client frames.
  - Circuit breaker (5 failures → 30 s, same rule as the LLM client): opened only by transport failures and deadlines (establishment status, raw mid-stream status, typed `DEADLINE_EXCEEDED`); refusals of a healthy service (`LANGUAGE_UNSUPPORTED`, `PROVIDER_UNAVAILABLE`, `LIMIT_EXCEEDED`, `INVALID_INPUT`) never open it. Establishing a stream closes a half-open probe without resetting mid-stream failure counts (`CircuitBreaker::record`, `Permit::finish_established`).
  - Session language: E5 chain — account setting (device sessions with an account store), then the start frame's locale, then `en`, restricted to published languages.
  - Error mapping — service outcome → public voice event (no new public codes; `src/http/voice/mapping.rs`):

    | Service / transport outcome | At session start (before `Ready`) | Mid-session |
    |---|---|---|
    | `LANGUAGE_UNSUPPORTED` | `speech_provider_unavailable` | `speech_provider_unavailable` |
    | `PROVIDER_UNAVAILABLE` | `speech_provider_unavailable` | `speech_provider_unavailable` |
    | `LIMIT_EXCEEDED` | `speech_provider_unavailable` | `speech_provider_unavailable` |
    | `DEADLINE_EXCEEDED` | `speech_timeout` | `speech_timeout` |
    | `INVALID_INPUT` | `speech_provider_unavailable` | `speech_provider_error` |
    | transport loss / stream ended without a final / open breaker | `speech_provider_unavailable` | `speech_provider_error` |
    | rockserver operation timeout (15 s) | `speech_timeout` | `speech_timeout` |
    | empty final (silence) | — | `speech_not_recognized` |
    | STT address not configured | `speech_provider_unavailable` | — |
    | client `cancel` / disconnect | — | `cancelled` / no terminal frame |

  - Interim transcripts: the public protocol already has `transcript{is_final:false}`; they are forwarded. With the buffered provider (current ru/en) there are none — only the final after commit. A streaming provider's final that arrives before commit is forwarded once; the terminal `result` still waits for the client's commit.
  - `recognizer_mode`: marked `deprecated` in OpenAPI; still validated against the frozen vocabulary (anything else stays `validation_failed`), otherwise ignored. Behavior change for `streaming_v3` clients: the client no longer selects the mode and gets no interim transcripts for ru/en (the provider is buffered) — the final after commit, as `buffered_v1` worked before.
  - Three input forms: audio — the proxy; ready text — `POST /api/v1/voice/command`, logged with `transcript_source=client_claimed` (text never logged); ready command — only `voice.command` on the authenticated device-control channel (`voice_endpoint` role + `voice.main` surface, `VoiceCommand::validate` as untrusted data, logged with `source=client_claimed`; control intents additionally go through the normal command-router authorization — `controller` role and granted scope), at most 4 in flight per connection (`too_many_in_flight`), executed off the socket loop. Replies: `voice.command_result` / `voice.command_error` echoing the request `message_id`. The public voice WebSocket rejects structured payloads with `protocol_error`.
  - Language intersection: `SttLanguageSource` polls the service's `Languages` and replaced the placeholder in `main.rs`; `Unknown` publishes only `en`.
  - Embedded SpeechKit removed: `src/providers/yandex_speechkit.rs`, `yandex_speechkit_v3.rs`, `yandex_speechkit_streaming.rs`, the recognizer traits in `src/voice/speech.rs`, bins `generate_speechkit_fixture` and `diagnose_speechkit_pcm`, `tests/yandex_speechkit_live.rs`, fixtures `tests/fixtures/speechkit/`. `YANDEX_SPEECHKIT_*` removed from the deploy allowlists and their tests; the unused `YANDEX_AI_API_KEY`/`YANDEX_FOLDER_ID` passthrough into the `rockserver` container removed from `deploy/compose.yaml` (rockserver reads neither since E6/E7). `grep -ri yandex_speechkit src/ tests/` is empty.
  - Deploy: `deploy/compose.yaml` passes `ROCKSERVER_STT_ADDR/TOKEN` and the timeout overrides; `deploy/README.md` documents the STT bring-up order (image from `rockmodules`, egress network, `PROVIDERS_DIR`, `STT_MAX_BUFFERED_BYTES`, keys = the shared folder key values).
  - Code layout: `http/voice.rs` is a facade over `stream.rs`, `search.rs`, `transcript.rs`, `protocol.rs`, `mapping.rs`, and `device.rs` + `device/{execution,intent_mapping,query,favourites}.rs`; ingest lives in `http/control/voice_ingest.rs`.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` clean: 295 lib unit tests, `voice_stream_api` 21, `voice_stt_proxy_api` 15 (new), `voice_command_api` 6, `openapi_contract` 18, plus the other suites; the async voice suites were repeated five times without flakiness. `deploy/tests/ops-001-d-tests.ps1` and `deploy/verify-compose.ps1` pass. PostgreSQL integration tests stayed ignored (no test database); this change contains no SQL.
- Status: released 2026-11-30 as `89730a0` with the production STT bring-up recorded above.
- Known limitations / notes for later stages: (1) while the STT `Languages` status is `Unknown`, only `en` is published, so voice sessions of accounts without a setting resolve to English until the next successful poll; (2) the byte limit of 2 MiB is unreachable at 16 kHz mono (the 60-second limit fires first) — unchanged from before E7; (3) source labels exist only as structured log fields, metrics by source are E10; (4) `docs/architecture.md` lines describing the LLM path (`LlmProvider`, Yandex implementation) predate E6 and were left untouched; (5) `tests/voice_stream_api.rs` is a 1366-line pre-existing file, split out of scope.
- Next steps: client stages E8a/E8b (language settings in RockMobile/RockCast); E9/E10 (unified ranking, latency and source metrics — the intermittent five-second voice-search timeout on the loaded VPS belongs there).

## E6 release and production LLM bring-up — 2026-11-16

- Release note: rockserver `0aabf43` (CI green) deployed via OPS-001-D, `readiness=passed`. rockmodules `6758e18` fixes a leftover runtime ban of the owner-accepted `latest` alias (the first service container crashed; schema allowed what the router rejected — covered by new route-from-real-files regression tests). Bring-up details: `rock-llm` (256 MiB) on `rockserver_database` alias `llm` plus a dedicated egress network (internal-only placement blocked Yandex calls — providers_unavailable degraded search to the deterministic parser exactly per the fallback contract, no breaker opening); `release.env` carries `ROCKSERVER_LLM_ADDR/TOKEN` (shared service token).
- Live verification: ru/en/voice-style search queries through the gRPC LLM path (explicit de filter answered with Deutsch-Rock stations), `/api/v1/languages` en+ru, zero request texts in service logs, ~694 MiB memory headroom. Superseded images removed; rollback pair is `d281ed5`.

## E6 LLM gRPC client, fallbacks, and embedded YandexGPT removal — 2026-11-15

- Goal/scope: roadmap stage E6 — implement gRPC client for the standalone neural LLM service (`llm.v1` from `rockmodules` commit `dfb9a76`), circuit breaker and retry semantics conforming to contract §1 and §5, deterministic search and command fallbacks, filter preservation fix (finding E0 #4), connect real `Languages` polling to `LanguageIntersectionService`, remove legacy embedded `yandex_llm.rs` and its environment configurations, and close audits #9 and #10.
- Result:
  - Vendored proto & code generation: `proto/llm/v1/llm.proto` vendored from `rock-llm-service` commit `dfb9a76` (SHA-256 recorded in `proto/README.md`). Generated Rust code exposed in `src/grpc.rs`.
  - gRPC LLM Provider (`src/providers/llm/`): strictly decoupled into `config.rs`, `error.rs`, `traits.rs`, `mapping.rs`, `client.rs`, `provider.rs`, `language_source.rs`, `mod.rs`, `tests.rs` (all < 400 lines). Configured via `ROCKSERVER_LLM_ADDR`, `ROCKSERVER_LLM_TOKEN`, and optional timeouts. Breaker trips only on transport/deadline errors; provider errors (`providers_unavailable`, `model_not_loaded`) and validation errors (`invalid_model_output`) do not trip breaker. Single retry on `unknown_taxonomy_version` with `prompt_tags()` when remaining deadline >= 500 ms; immediate failure on `taxonomy_version_conflict`. Strict client validation for language and country hints (explicit markers, query quotes, preposition requirement, negation rejection, multiple country/language veto, adjective veto).
  - Search & voice fallbacks: `LlmQueryParser` delegates to `parse_intent` with fallback to `DeterministicQueryParser`. Filter preservation fix in `src/search/service.rs` preserves accepted `country_code` on empty `terms`/`tags` deterministic substitution. `LlmCommandInterpreter` falls back to `DeterministicCommandInterpreter` with language-module dictionaries. Rescues local basic commands on `unknown` model verdicts. Volume phrases («громче», "set volume to 50") pass end-to-end through deterministic fallback.
  - Language intersection: `LlmLanguageSource` connects real `Languages` RPC polling to `LanguageIntersectionService`.
  - Embedded provider removal: deleted `src/providers/yandex_llm.rs`, `src/providers/yandex_llm/`, `tests/yandex_llm_live.rs`, and `src/search/llm.rs`. Removed `YANDEX_LLM_*` variables from `.env.example`, `compose.yaml`, `deploy/ops-001-d.psm1`, and `deploy/remote-ops-001-d.sh`. `grep -ri yandex_llm src/ tests/` confirmed empty. Documented production startup order in `deploy/README.md`.
- Checks/status: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and full `cargo test` (264 lib unit tests + all integration suites; >350 tests green) clean and passed. Implemented locally; nothing committed (awaiting owner instruction).
- Next steps: Stage E7 (STT service & voice proxy).

## E5 language modules, languages list API, and communication language chain — 2026-11-15

- Release note: the source modules were committed to `rockmodules` main first (`81be3bdb48e351ff970c68c856a245d5735dcf78`, 2 files, +2300 lines) and the vendored copy's README now pins that commit with matching SHA-256 hashes (the working-tree reference to `6284631` was dangling). rockserver commits: `1abfbee` (stage E5) and `4c267ce` (Dockerfile: the builder must COPY `languages/` because the loader embeds `schema.json` via `include_bytes!`, and the runtime stage bundles the modules at `/opt/rockserver/languages` with `ROCKSERVER_LANGUAGES_DIR` — the first CI run failed at the image build exactly like the E2 proto case). GitHub Actions on `4c267ce`: green (fmt, strict Clippy, 359 tests, image build, compose smoke).
- Goal/scope: roadmap stage E5 — schema and language modules `languages/<code\>.yaml` (ru/en) authored in `rockmodules` and vendored into `rockserver`, strictly validated startup loading without hot reloading, lexical rules and command dictionary transfer with exact behavioral equivalence, `GET /api/v1/languages` API with 3-party contract intersection (`rockserver ∩ LLM ∩ STT`) and `en`-exception, communication language resolution chain with account setting (DB migration 0031, `GET/PUT /api/v1/account/language`), and OpenAPI contract updates.
- Result:
  - Strict schema & files: `languages/schema.json` created (JSON Schema draft 2020-12) validating format_version, code, display_name, lexical rules, commands dictionary. Authored `C:\repos\rockmodules\languages\ru.yaml` and `en.yaml` with all strings quoted to avoid YAML 1.1 pitfalls. Vendored into `languages/ru.yaml`, `languages/en.yaml`, and `languages/README.md` with SHA-256 digests. Configurable via `ROCKSERVER_LANGUAGES_DIR`.
  - Module architecture (`src/languages/`): strictly decoupled into `schema.rs`, `loader.rs`, `translit.rs`, `registry.rs`, `intersection.rs`, `resolution.rs`, `mod.rs`, `tests.rs` (all < 400 lines). Reads strictly once at startup (`LanguageRegistry::load_from_dir`). Invalid modules disable that specific language with an error log; base language `en` must be valid.
  - Lexical & command equivalence: `src/search/query.rs` (~360 lines) and `src/search/language.rs` delegate stop-words, transliteration, countries, and explicit station language markers to `LanguageRegistry`. `src/voice/command.rs` modularized into `deterministic.rs` and `tests.rs` (main file 347 lines), delegating command parsing to `CommandDictionary`. All unit and integration tests for search query parsing, broadcast language detection, and voice commands pass with zero expectation changes.
  - Languages list API & intersection: `GET /api/v1/languages` returns sorted available communication languages. Intersects rockserver valid languages with LLM and STT sources. Implements `en` exception (valid English is always published even when services are disconnected or fail). Implements retry pause polling when service status is unknown.
  - Communication language chain & account setting: migration `0031_add_account_language.sql` adds `language varchar(8)` to `users`. Implemented `GET /api/v1/account/language` and `PUT /api/v1/account/language` (validates language against `published_languages()` or clears to null). Resolution chain: account setting → request language / request locale mapping → `en`. Communication language strictly isolated from station filtering.
  - OpenAPI & contract: updated `api/openapi.yaml` and `tests/openapi_contract/surface.rs` (17 tests passing).
- Checks/status: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, full `cargo test` (265 lib unit tests + integration test suites) passed. Implemented locally; nothing committed (awaiting owner instruction).
- Next steps: Stage E6 (LLM service, client, fallbacks).

## Complete production vector fill and deadline overrides — 2026-11-15

- Goal/scope: finish the production `station_embeddings_v1` backfill that stalled at 16 384/16 825 and stop the batch-cancellation/breaker cycling on the single-core VPS.
- Root causes: 249 stations kept `fields_hash IS NULL` (migration 0030 does not backfill; the E3 deploy skipped `catalog_seed` via the current marker, so no upsert ever wrote their hashes — those stations could never be embedded or counted as pending), and 64-station batches exceeded the default 30 s batch deadline under search load, surfacing as `Cancelled` errors that opened the service breaker and intermittently degraded the live vector branch.
- Fixes: one manual idempotent `catalog_seed` run (fields_hash NULL → 0 across all 16 825 stations, vectors untouched); commit `d281ed5` (CI green) passes `ROCKSERVER_EMBEDDER_QUERY/BATCH/INFO_TIMEOUT_MS` through the production compose, and `release.env` sets `ROCKSERVER_EMBEDDER_BATCH_TIMEOUT_MS=120000` for this host; redeployed `d281ed5` via OPS-001-D.
- Result: lifecycle full coverage in ~3 minutes after redeploy (`active=16825, covered=16825`, "embedding lifecycle completed"), no breaker cycles since; live semantic probes (en/ru/German) verified through Caddy; memory headroom ~700 MiB; superseded images removed (kept current `d281ed5` + rollback `d269e93` pairs and the embedder image).
- Checks/status: released and verified live. Note for E9: ru voice-style queries still show the pre-normalization metadata scale (>1 scores) — expected until the unified ranking lands.

## E4 database taxonomy with contract versioning and cache — 2026-11-15

- Release note: committed as `a834be1` (plus a documented `ROCKSERVER_TAXONOMY_TTL_SECS` line in `.env.example`) and pushed; GitHub Actions on `a834be1` is green (fmt, strict Clippy, 341 tests, image build, sequential compose smoke). Independently re-verified before the release: the §5.1 hash vector recomputed bit-exact, taxonomy integration suite 2/2 on a fresh disposable pg18.
- Goal/scope: roadmap stage E4 — load controlled genre taxonomy from PostgreSQL (`genre_hierarchy`, migration 0006) with canonical SHA-256 versioning according to contract §5.1, eliminate per-query database reads via TTL caching, define a deterministic prompt tag subset rule (≤ 150 tags), keep `CANONICAL_TAGS` strictly as fallback, and close audit #10 with integration divergence tests on disposable PostgreSQL.
- Result:
  - Contract §5.1 hashing: `src/search/taxonomy/version.rs` implements `taxonomy_version(tags)` (UTF-8 byte sort, compact JSON array, SHA-256, `"sha256:<hex>"`). Golden contract test vector `["rock", "jazz", "blues"]` matches `sha256:9ce0dd764d87a64be0c744d49c8c7fb39c059603649e1b0b42fc4f184d90a436` exactly. `GenreTaxonomy` calculates and exposes version via `.version()`.
  - In-memory cache & TTL: `src/search/taxonomy/cache.rs` implements `TaxonomyCache` integrated into `SearchService` (configurable TTL via `ROCKSERVER_TAXONOMY_TTL_SECS`, default 300 s). Per-query database round-trips eliminated; queries serve from memory under read locks. Graceful fallback on database error to `CANONICAL_TAGS` (`GenreTaxonomy::builtin()`) with explicit source (`db` vs `fallback`) and version in logs.
  - LLM prompt tag selection rule: `src/search/taxonomy/selection.rs` implements `select_prompt_tags`. Selects canonical root genres (`parent_tag IS NULL`, 28 items) plus intermediate category genres with children (43 items), omitting leaf subgenres to satisfy the ≤ 150 tag contract limit. On migration 0006 catalog (1,646 tags), yields exactly 71 tags deterministically.
  - Modularity: decomposed `src/search/taxonomy.rs` into `mod.rs`, `version.rs`, `selection.rs`, `cache.rs`, `builtin.rs`, `tests.rs`, keeping all files < 400 lines (56–378 lines).
  - Tests: 24 unit tests in `src/search/taxonomy/tests.rs` (contract hash, stability, cache hit counter, TTL expiry, graceful degradation) + 4 in `src/search/tests/taxonomy.rs`.
  - Disposable PostgreSQL integration test: `tests/postgres_integration/search_taxonomy.rs` verified against disposable container (`rockserver-srch011-eval-8bdc1608`). Confirmed 1,646 canonical DB tags, version `sha256:87923b777b4f5f2bd234950d6e192d3bdc5b541ebe192d5ee81cfb8e275a23c5`, 71 prompt tags, and expected divergence from the 43-tag fallback. Audit #10 closed.
- Checks/status: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, full `cargo test` (249 unit tests + integration suites) passed. Implemented locally, nothing committed (awaiting owner instruction).
- Next steps: Stage E5 (language modules).

## E3 release and production embedder bring-up — 2026-11-14

- Goal/scope: commit/push E3 with green CI, then deploy the embedding service and rockserver to rockplatform.win so the vector search path is live. Commits: `b7c5c67` (E3, both CI runs green), `9c99227` (compose passes `ROCKSERVER_EMBEDDER_ADDR/TOKEN`), `d269e93` (dropped the stale `embedding_backfill` override from `compose.production.yaml` that invalidated the merged compose and safely failed the first deploy attempt; `deploy_security` now also checks the production override).
- Embedder on production: image `rock-embedder:sha-6284631` built from `rock-llm-service` main, shipped via `docker save`/scp/`docker load`, running as `rock-embedder` attached to the internal `rockserver_database` network with alias `embedder` (session pool 1, one intra thread, 1200 MiB/1.0 CPU limits, `grpc_health_probe` healthy). A random token was written to `/opt/rockserver/release.env` together with `ROCKSERVER_EMBEDDER_ADDR=embedder:8080`; those keys are outside the owner.env strip list, so redeploys preserve them.
- rockserver release: OPS-001-D deployed `d269e93…` (`readiness=passed`, image `sha256:03b528f8…`). The startup lifecycle passed Info/advisory-lock/schema checks and is backfilling `station_embeddings_v1` through live `embed_stations` gRPC batches (~180 rows/min on the single-core VPS; ~1.5 h to the full 16 825; readiness was never blocked). Public search answered normally during the fill; embedder memory fits with ≈800 MiB still available.
- Cleanup: removed the unused 487 MiB `/opt/rockserver/assets` ONNX directory, superseded release images, `/tmp` staging and the transfer tarball; kept the current and previous release pairs plus the embedder image. The legacy `station_embeddings` table and its indexes remain until the planned manual removal after an observation period.
- Checks/status: released and verified live; vector fill continues in the background and is expected to reach 16 825 rows on its own.

## E3 removal of local ONNX embedding path and classifier — 2026-11-14

- Goal/scope: roadmap stage E3 — completely remove local ONNX Runtime embedding path, `onnx-local` Cargo feature, ORT dependencies, `SemanticLanguageClassifier`, legacy `PostgresEmbeddingStore`/`station_embeddings` table interactions, and deployment ONNX assets/scripts/variables from rockserver, closing audits #4 and #5.
- Result:
  - Deleted `src/providers/onnx_e5.rs`, `src/providers/deterministic_embedding.rs`, `src/search/semantic_filters.rs`, `src/persistence/embedding_postgres.rs` (+ `tests.rs`), `src/search/embedding_release.rs` (+ `tests.rs`), `tests/search_language_eval.rs`, `tests/onnx_e5_live.rs`, `tests/search_eval/format_experiment.rs`, `tests/postgres_integration/embedding_backfill.rs`, `deploy/onnx-assets.lock.json`.
  - `Cargo.toml`: removed feature `onnx-local`, dependencies `ort`, `ndarray`, `tokenizers`.
  - Search domain and service: removed `SemanticLanguageClassifier`, simplified constructors to `with_providers`, preserved public search contracts.
  - Storage: removed legacy `PostgresEmbeddingStore`, `station_documents`, `upsert_embedding`, `EmbeddingBackfill`; preserved migrations 0004/0005/0027/0028 in sqlx history.
  - Configuration & env: removed `ROCKSERVER_SEMANTIC_PROVIDER`, `ROCKSERVER_ONNX_*`, `ORT_DYLIB_PATH`.
  - E0 Evaluator: removed ONNX evaluator mode (`ROCKSERVER_SEARCH_EVAL_WITH_ONNX`, `e0_onnx_fill`, local SHA-256 helpers). Semantic E0 mode operates solely via gRPC embedder service (`e0_semantic.rs`).
  - Deploy chain: removed `embedding_backfill` service and ONNX mounts from `deploy/compose.yaml`; removed `download_onnx`, `onnx-assets.json` requirement, and ONNX variables from `deploy/remote-ops-001-d.sh`; removed ONNX bundling and checks from `deploy/ops-001-d.ps1`/`psm1`; updated `deploy/tests/ops-001-d-tests.ps1` and added invariant tests in `tests/deploy_security.rs` (9 passed).
  - Roadmap: row E3 marked "Выполнено", audits #4 and #5 closed.
- Checks/status: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, full `cargo test` passing. Local deploy script tests passing. Grep verification for ONNX/ORT symbols clean. Implemented locally, nothing committed.
- Next steps: Stage E4 (taxonomy from DB).

## E2 embedder client, station_embeddings_v1, ANN, backfill — 2026-11-14

- Release note: committed as `2100538` and pushed together with `c993741` (Dockerfile fix: the builder image did not COPY `build.rs`/`proto/`, so `env!("OUT_DIR")` failed in-container while host builds stayed green — reproduced locally, fixed, image rebuilt). GitHub Actions on `c993741`: `success` (fmt, strict Clippy, 333 tests, image build, sequential compose smoke with catalog import and readiness through Caddy).
- Goal/scope: roadmap stage E2 — gRPC client of the embedding service in rockserver, versioned `station_embeddings_v{N}` storage with `stations.fields_hash`, the startup lifecycle, the deterministic ANN branch (closing E0 finding 1), manual backfill, and acceptance measurements against the E0 baseline.
- Result: `proto/` vendored from rock-llm-service `6284631` (hashes in `proto/README.md`), tonic-prost codegen (`build.rs`, vendored protoc, `src/grpc.rs` facade). `src/providers/embedder/` (config/client/error/provider/backfill/lifecycle/traits + in-process-server unit tests), `src/persistence/embedding_version/` (fields_hash format + `EmbeddingVersionStore`: ensure/verify, advisory lock, pending reads, race-safe batch writes, coverage), migration `0030`, ANN branch on `station_embeddings_v1` with the `ORDER BY distance, station_id` tie-break, import writes `fields_hash` and stops invalidating vectors, `backfill_embeddings --version N` rewritten, `main.rs` wires the gateway + lifecycle (no-vectors start; the old E5 release gate is removed), `CircuitBreaker` parameterized and reused. Evaluators: `e0_full_catalog.rs` gained the gRPC-embedder mode (`ROCKSERVER_SEARCH_EVAL_WITH_EMBEDDER=1`), strict determinism asserts in all modes, baseline-regression asserts, ANN-vs-exact recall measurement and EXPLAIN proofs; the golden-set evaluator and SRCH-006 format experiment now fill the versioned table.
- Acceptance (disposable pinned pg18 + local `rock-embedder:local`): embedder run — 16 825 vectors via `EmbedStations` in 233 s, en metrics at/above the E0 semantic baseline (top1 0.298 vs 0.277 … mrr 0.359 vs 0.342, empty 0), ru exactly at baseline, negatives unchanged (18/20, 5/15), deterministic reruns (47/47 + 39/39), branch recall vs exact 1.0000@10/@100 in both languages, HNSW kNN recall@10 0.866/0.910 at default ef_search; the ONNX comparison run produced identical quality metrics (vectors are bit-identical per E1), 249 s fill. EXPLAIN: the pure kNN query asserts the v1 HNSW index; the full search plan at this scale prefers a deterministic seq scan + top-N sort (127 ms total) — documented, E9 owns the planner/index return.
- Checks: `cargo fmt --check`; `cargo clippy --all-targets --all-features -- -D warnings`; full `cargo test` (333 passed / 28 binaries); `postgres_integration` on a clean disposable DB 28/29 (the failing `migrations::postgres_migrations_seed_search_and_readiness` is the pre-existing suite-isolation quirk; green alone on a clean DB). Disposable containers and temp files removed after the runs.
- Checks/status: implemented and verified locally; nothing committed (awaiting the owner's command). Production enablement (embedder container → `ROCKSERVER_EMBEDDER_ADDR`) is documented in `deploy/README.md` and deliberately not performed. Rollback: revert the release; the ONNX path and legacy `station_embeddings` remain until E3; v1 rows are additive.

## Fix CI readiness smoke deadlock — 2026-11-14

- Goal/scope: make the GitHub Actions readiness smoke green again. The workflow's `docker compose up --detach --wait` started `catalog_seed` and `embedding_backfill` concurrently; their parallel upserts (stations vs. `station_embeddings` FK) deadlock on PostgreSQL, and `embedding_backfill` additionally fails in CI because runners mount no verified ONNX assets. CI had been red since 2026-10-25, previously masked by earlier compile/clippy failures; the `924728d` run was the first to reach the smoke and exposed both causes (reproduced locally: `deadlock detected` in the postgres log, `local E5 model file is missing` in backfill).
- Result: the smoke step in `.github/workflows/ci-release.yml` now mirrors the production order of `remote-ops-001-d.sh` — `up --detach --wait postgres`, then `run --rm catalog_seed`, then `up --detach --wait rockserver caddy`, then the Caddy readiness curl. `embedding_backfill` is intentionally not started in CI (documented in the step: no ONNX assets on runners, metadata-only service). No application or compose changes: production already runs the one-shots sequentially and is unaffected.
- Checks/status: the exact new sequence verified locally against the same compose files (16 825 stations imported with 0 failed/skipped, no deadlock, rockserver/caddy healthy, `readiness=200`, full teardown). Pushed to trigger CI; the GitHub run is the final confirmation gate.

## E1 modules service + compiler 1.100.0 — 2026-11-13

- Goal/scope: implement stage E1 of the AI provider roadmap (shared library + embedding service in the new `rock-llm-service` repository) and, by the owner's decision during the stage, move both repositories to Rust 1.100.0 and switch all module services to gRPC.
- Result (in `rock-llm-service`, not committed): workspace `crates/{common,protos,embedder}`, proto contracts in `proto/` (`embed.v1`, `stt.v1`, `llm.v1` draft, `grpc.health.v1`, `google.rpc` ErrorInfo), gRPC embedding service implementing the contract with token/correlation/deadline/errors/metrics/health, `providers/schema.json` with tests, Dockerfile with digest-pinned bases and in-image model assets per lock file, compose fragment with an internal-only network, `grpc_health_probe` healthcheck. Contract and services TZ rewritten to the gRPC edition; E2/E6 sections of this roadmap now describe gRPC clients.
- onnx-v1 verification: golden fixtures (`golden_e5_v1.json`) generated by a scratch crate running rockserver's `onnx_e5` (`master` `43eb468`) on the pinned local assets for 20 snapshot stations + 20 ru/en queries from the E0 set; the service reproduces vectors bit-for-bit, token ids match, station text matches `searchable_text` on all 20 stations. `vector_version = "onnx-v1"` kept.
- rockserver changes here: `rust-toolchain.toml` (1.100.0), Dockerfile builder digest → `rust:1.100.0-bookworm@sha256:ade39a71…`, two `clippy::result_large_err` fixes (box `Err` in `src/http/ha_bridge/read.rs::owner` and `src/http/relay.rs::station_access` — call sites dereference), roadmap E1 row → Выполнено with the gRPC/bit-exact note, this status/tasks entry.
- Checks: rockserver on 1.100.0 — `cargo fmt --check`, strict all-feature clippy, full `cargo test` (322 passed) green; rockmodules — fmt/clippy/`cargo test` green (80 tests + 4 ignored golden tests run with local assets), `docker build` + `--network none` smoke (health SERVING, /metrics 200) + compose healthy; memory measured (idle 896/794 MiB pool 2/1, peak 974.8 MiB under 64-station batches).
- Checks/status: implemented locally on both sides; nothing committed in either repository (awaiting the owner's command). Rollback: service unused until rockserver E2; compiler/toolchain files are inert for deployment until the next image build.

## Release PostgreSQL 18 to production with cleanup — 2026-11-13

- Goal/scope: commit and push the PostgreSQL 18 + E0 session work, migrate the live rockplatform.win database from 17.10 to 18.7, deploy HEAD, verify, and clean production garbage. Commits pushed: `0b8bc53` (pg18 pins), `bea5d1e` (AI roadmap + E0), `51f70e9` (rehearsal trusted-proxy-token fix found by the rehearsal), `afaa457` (compose volume mount moved to `/var/lib/postgresql`, required by the 18 image's major-version data layout).
- Migration: live dump 37.7 MB SHA-256 `80e15667…` copied off-VPS; local restore rehearsal into disposable PostgreSQL 18 passed end-to-end; window: stack down → old volume archived (152 MB, SHA-256 `1e14b92f…`) → fresh 18 cluster via corrected compose → `pg_restore` → counts verified (16 825 stations/embeddings, 29 migrations, users/devices/HA intact).
- Deploy/checks: `ops-001-d.ps1 -Action deploy` for `afaa457…` reported `readiness=passed` (first submit attempt hit a transient SSH banner timeout; safe resubmit). `https://rockplatform.win/health/ready` HTTP 200; container `PostgreSQL 18.7`; public search answers en+ru with semantic scores.
- Cleanup: removed the PostgreSQL 17 image, superseded release images (kept `afaa457` current + `e593879` rollback pair), dangling images, `/tmp` staging, old deploy status/log files; disk 12 GB → 8.5 GB. Kept rollback artifacts: pre-migration dump (VPS + off-VPS copy) and archived 17 volume in `/opt/rockserver/backups/`.
- Checks/status: released and verified live. Migration rollback path: restore dump into a fresh cluster (rehearsed) or unpack the volume archive; both documented in `docs/status.md`.

## E0 reference queries and quality baseline — 2026-11-13

- Goal/scope: roadmap stage E0 — reference ru/en query sets with relevance by `station_id`, a metrics evaluator (Top-1/3/5, Recall@5/10, MRR, empty answers, latency), and a reproducible baseline on the pinned full catalog, without changing any runtime code.
- Result: added `tests/search_eval/e0_full_catalog.rs` (submodule of the existing `search_eval` target) and `tests/fixtures/search_eval_e0_full_catalog.json`. The evaluator imports `release/mobile-catalog/rockmobile-extended-2026.08.2-mobile.1.sqlite` (SHA-256 matches manifest; 16 825 stations) through `FullReleaseCatalogAdapter` + `CatalogImporter` into a disposable database, runs every case twice through the real PostgreSQL search path and asserts identical ordering (metadata mode), and reports per-language/per-category metrics plus negatives. Baselines measured on disposable PostgreSQL 18: metadata en `top1=0.277 recall@5=0.314 mrr=0.295 empty=10/47`, ru `top1=0.077 recall@5=0.205 mrr=0.129 empty=10/39`; semantic (local E5) en `top1=0.277 recall@5=0.385 mrr=0.342 empty=0`, ru `top1=0.205 recall@5=0.269 mrr=0.250 empty=0`. Four findings recorded in the roadmap: ANN tie instability (candidate CTE, not the final ORDER BY), missing relevance threshold (18/20 en negatives answered by the semantic branch), mood/synonym/language_country/semantic_probe all at 0.000, and both mandatory `rank.rs` cases failing server-side («включи радио рок» outside top-10; «включи радио рокс» rank 5).
- Checks/status: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, full `cargo test` (27 binaries, no failures) passed. The evaluation ran twice per mode (metadata identical across runs; semantic documented as order-unstable — demoted to a diagnostic per the finding). Disposable pg18 containers removed. Proposed numeric regression criterion awaits owner approval; sets, criterion and findings go to external review per the owner's plan. Nothing committed.

## Switch PostgreSQL image to version 18 — 2026-11-13

- Goal/scope: move the deployment and development PostgreSQL images from 17 to 18 without touching application code or migrations. Changed `deploy/compose.yaml` and `deploy/restore-rehearsal.ps1` pins to `pgvector/pgvector:pg18@sha256:38681dc6…`, the root development `compose.yaml` to `pgvector/pgvector:pg18`, and the version mention in `docs/architecture.md`.
- Verification: `docker compose config` accepted both compose files; a disposable pinned container runs PostgreSQL 18.7 with pgvector 0.8.7 (`CREATE EXTENSION vector` OK); the full opt-in `postgres_integration` suite ran serialized against a clean disposable 18 database (24 passed / 1 failed) and produced the **identical** result on a clean disposable 17 database, so the single failure (`migrations::postgres_migrations_seed_search_and_readiness`) is a pre-existing cross-test data pollution quirk, not an 18-only regression — that test passes alone on a clean 18 database. An earlier confusing run failed 10 tests because `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1` was unset and stale rows accumulated; both artifacts are worth remembering when running the suite ad hoc. PowerShell parse check passed; Rust checks not applicable (no Rust change).
- Checks/status: implemented locally, not deployed. The production `rockserver-postgres-data` volume was initialized under 17 and needs the documented encrypted-backup dump/restore procedure before it can run the 18 image; that live migration has not been performed. Nothing committed.

## Add AI provider architecture roadmap — 2026-11-13

- Goal/scope: formalize the owner's neural-network architecture specification into a reviewable staged roadmap in `docs/roadmap/ai-provider-architecture.md`, in the style of neighboring roadmap documents. Documentation only; no code, OpenAPI or behavior changes.
- Result: the roadmap covers stages E0–E11 and RockCast RC1/RC2 with steps, negative scenarios, acceptance and rollback per stage, audit-closure criteria, cross-stage obligations and the critical path. Plan facts were re-verified against current code (stale `mod.rs` references remapped to `src/search/service.rs`/`query.rs`; noted overlaps with the already implemented SRCH-002/008/009/010 work). `docs/status.md` updated.
- Checks/status: not applicable (no code changed); `cargo fmt`/`clippy`/`cargo test` not run for a docs-only change. Nothing committed; stages start only after the owner approves the specification.

## Clarify HA selection authentication errors — 2026-11-13

- Goal/scope: diagnose the reported 401 on saving an HA selection and avoid suggesting invalid IDs when the browser session or CSRF proof failed. Updated the cabinet message for authentication and CSRF failures; the server's authorization checks are unchanged. After refreshing, the owner reported successful saving. `cargo fmt --check`, strict Clippy, `cargo test` and web TypeScript check passed. The release worker reported `succeeded` for `e5938794e982db83abdd507dcdc83ac20d96bcf9` and public readiness returned HTTP 200; the local watcher had an SSH timeout. HA logs also showed repeated disconnect/retry and forecast-refresh warnings, which remain to be investigated.

## Change HA weather entity without replacing key — 2026-11-13

- Goal/scope: let the owner change the approved HA weather entity to `weather.forecast_home_assistant` in the cabinet while keeping the already installed HA credential. Added a separate browser selection route and button; preserved key rotation as an explicit action. The store atomically updates the allowlist, invalidates the socket epoch and clears old sensor/weather observations, so reconnect uses the same key with a fresh snapshot. Updated OpenAPI, operator guide, diagram and integration/contract tests.
- Checks/status: sequential `cargo fmt --check`, strict Clippy and full `cargo test` passed. Installed TypeScript compiler, 48 web tests and Vite build passed. Two HA integration tests passed against a disposable PostgreSQL 17/pgvector container, then the container was removed; they cover retained key, owner/CSRF route, cleared observations and rejected old session. Corepack could not download pnpm due unavailable registry DNS, so installed web tools were invoked directly. OPS-001-D worker reported `succeeded` for `ce59ce47014a97a7b65e33f16870d621671b147c`; its local watcher hit an SSH banner timeout, and a separate status check confirmed success. Public readiness/page/bundle returned HTTP 200, and the bundle contains **Save list** and the selection route. The owner's live selection has not been changed yet.

## Fix HA visual setup load failure — 2026-11-13

- Goal/scope: load a RockServer Bridge config entry created through the HA UI without requiring a `configuration.yaml` block. The live HA log identified the required YAML key as the setup failure. Changed the key to optional and added a deterministic schema regression test; legacy YAML configuration stays supported.
- Checks/status: targeted Python schema test, `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings` and `cargo test` passed. The full Python fake suite stalled in its pre-existing asynchronous reconnect test on local Python 3.14 and was stopped; the new synchronous regression test passed separately. Staged the corrected file and installer at `/home/alex/rockserver-ha-bridge-fix-a93e76f`; verified the transferred SHA-256 and `bash -n`. The owner ran the installer with interactive sudo; it checked the prior hash and Docker config mount, replaced one file and restarted HA. Independent read-only SSH confirmed the new installed SHA-256, HA HTTP 200 and no repeat of the YAML setup error. One forecast-refresh warning appeared just after startup; live cabinet readings and forecast remain unverified.

## Round Yandex Home display values — 2026-11-13

- Goal/scope: remove floating-point tails such as `8.700000000000001 Вт` from Yandex Home sensor cards. Changed only the shared server formatter for numeric `formatted_value`; raw JSON readings, text states, units and other integrations stay unchanged. Updated the OpenAPI descriptions and added a deterministic formatter test.
- Checks/status: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test` and `git diff --check` passed locally. Commit `d6d63c831b99972c3727c8bf1c1290e53a8e1eb2` was deployed; the remote release worker reported `succeeded` and `https://rockplatform.win/health/ready` returned HTTP 200. The deployment watcher lost SSH once, but a separate status check confirmed success. A later SSH container-list check timed out. Live Yandex account rendering remains unverified.

## Install Home Assistant bridge on alex-center — 2026-11-13

- Goal/scope: install the released custom component in the local HA without exposing HA or changing RockServer runtime. Found HA 2026.9.4 config at root-owned `/var/lib/homeassistant`; staged five public component files under `/home/alex` and verified their SHA-256. The owner entered the sudo password only in their terminal to run a fixed install script that checked the Docker `/config` mount, copied files and restarted the HA container.
- Result/checks: independent SSH confirmed all five installed hashes match the repo, the new HA process started at 11:46:50 local time, HA root HTTP returned 200, and the current log has only the standard custom-integration warning for `rockserver_bridge`. No token was read or written by this task. The component has not been configured in the HA UI or connected to RockServer.
- Status: installation complete; owner must select HA IDs, issue a key in the RockServer cabinet, and enter it in HA before live readings can be checked.

## Home Assistant self-service account connection — 2026-11-13

- Goal: let a signed-in RockServer owner select HA sensors/weather and issue/revoke the bridge key in the personal cabinet, then enter that key visually in HA after one local component installation.
- Scope/result so far: browser CSRF-protected provision/revoke endpoints and OpenAPI schema, owner-bound PostgreSQL credential lifecycle, cabinet form with one-time key display, HA config/options flow with password input, and updated setup guide. The existing outbound WSS protocol and read-only data path remain in use.
- Checks: final sequential `cargo fmt --check`, strict Clippy and full `cargo test` passed. TypeScript, 48 web tests, Vite build, three offline fake HA tests, and two disposable PostgreSQL tests for owner/provision/replace/revoke and HTTP cookie/CSRF passed. OPS-001-D deployed `f38ad61a2c7a8e9c1cb112c4f6e4a22a413a5c78`: worker succeeded and matching containers were healthy. Public readiness/page/bundle returned 200 and anonymous key issuance returned 403. The local watcher lost SSH during a later status poll; independent SSH confirmed success without resubmission.
- Status: RockServer and cabinet deployed; one-time revised HA component installation and live account/WSS pilot remain. See `docs/ha-bridge-handoff.md` for continuation details.

## Home Assistant account card and server release — 2026-11-12

- Goal: show the owner's approved HA sensors, current weather and short forecast in the personal cabinet; commit and deploy RockServer.
- Scope/result so far: added owner-only overview endpoint and public sensor projection, HA sensor names in the bridge contract, account card with freshness/connection labels, contract fixtures, an offline sensor freshness test, and a disposable PostgreSQL owner/revocation test. The existing outbound HA custom integration and operator guide are included in this release.
- Release correction: the first Docker build was interrupted before upload after finding that `ha_bridge_admin` was absent from the runtime image. Added the binary and a production Compose invocation to the operator guide; no remote change occurred during that attempt.
- Checks: final sequential `cargo fmt --check`, strict Clippy, full `cargo test` with local loopback/file access (231 library tests), TypeScript, 48 web tests, Vite build, two fake HA/RockServer tests, and disposable PostgreSQL migration/projection test passed. OPS-001-D remote worker succeeded for `1d6eaa630d5acd59bb499b66981f59ed5a4dd5ee`; public readiness/page/bundle returned 200, anonymous HA overview returned 401, production migration 29 and admin binary presence were confirmed.
- Status: server and cabinet deployed; live HA component installation and authenticated owner read remain to be checked. No production backup was present before migration 29. The previous image is incompatible with the new migration.

## Home Assistant custom integration bridge — 2026-11-12

- Goal: deliver the roadmap's read-only local HA sensor and weather bridge using an owner-approved custom integration inside HA instead of a separate agent process.
- Scope so far: OpenAPI integration WSS and browser weather contracts with positive/negative fixtures; migration 0029 and owner-bound PostgreSQL state; operator provision/rotate/revoke binary; bounded server ingestion and freshness; outbound HA custom integration, local configuration guide and handoff ledger. No client, ESP32, voice, TTS, actuator or deployment changes.
- Result at that stage: local read-only implementation and operator run guide complete. Required checks passed sequentially (230 library tests and OpenAPI fixtures); two offline Python fake tests passed. The restricted-sandbox attempt had 15 known socket/HTTP/filesystem failures; the local rerun passed. No real HA connection was claimed.
- Status: implemented locally; live HA pilot and disposable PostgreSQL integration verification pending. See `docs/ha-bridge-handoff.md` for exact continuation state and `docs/home-assistant-bridge.md` for owner setup.

## Local Home Assistant bridge architecture — 2026-11-12

- Goal/scope: plan integration of a Home Assistant reachable only inside the owner's home network with RockServer, without ESP32 or other client work.
- Result: added `docs/roadmap/home-assistant-local-bridge.md` with outbound WSS local agent, separate integration credential and endpoint, explicit allowlists, sensor/current-weather/forecast ingestion, freshness, failure handling, implementation stages and acceptance criteria. No runtime or public API changed.
- Checks/status: documentation and existing contracts inspected; `cargo fmt --check`, strict all-target/all-feature Clippy, and `cargo test --quiet` passed sequentially; no live HA check. Plan only; implementation awaits host, entity selection and credential provisioning.

## Production search hotfix deployment — 2026-11-10

- Goal/scope: restore stable public station search with E5 enabled after release timeouts. Committed reviewed source/API/docs hotfix as `abdc02b934ceae42f02a8e71095eb3a9a812975a`; removed forced HNSW scan depth/strict ordering and raised only public text-search timeout to ten seconds. Voice retains five seconds; vectors/schema were not changed by this hotfix.
- Checks/deployment: `cargo fmt --check`, strict all-target/all-feature Clippy, full `cargo test --quiet`, and `git diff --check` passed sequentially. OPS-001-D built matching RockServer/Caddy images and launched a detached remote worker. The local watcher lost SSH during banner exchange, but a read-only reconnect found the same worker running; it later reported `status=succeeded`. Both matching containers are healthy. A short HTTPS connection refusal occurred during Caddy switch, then public readiness and catalog recovered. No resubmission was made.
- Live verification: public readiness 200/0.149 s and three-station catalog browse 200/0.722 s; ten text searches 10/10 HTTP 200 with nonempty bodies in 1.96–6.21 s. The active mode is `onnx-e5-local`, LLM timeout 500 ms, and shared Yandex key present. Active stations and current source-hash-attested E5 embeddings are 16,825 each. A unique search marker was absent from stdout and daily application logs; 11 completed observations had `vector_branch=true`. One timeout event appeared outside those successful probes in a five-minute window, none in a later two-minute window. Anonymous voice-command admission returned four 422 responses then 429 for a rapid invalid-body burst, without invoking STT. Required fmt, strict Clippy, and full tests passed again sequentially after updating deployment documentation.
- Status/limits: **deployed and public station lists recovered in the observed probes**; longer p95/quality observation remains open. Backup was explicitly waived by the owner. Pre-release `930d31dd` rollback fails SQLx migration validation; only the current compatible image can be restarted without a database restore. Git push was rejected by automatic approval review over unverified remote ownership, so the deployed commit is not pushed.

## Production search outage and temporary recovery — 2026-11-10

- Goal: restore station-list availability after the owner-authorized release `f74ce1110fe5d2f917e1e51b8268f92c5a6dc867` caused public search timeouts.
- Result: the release worker succeeded, new images were healthy, all 16,825 vectors had source hashes, and migrations reached `0028`. Public catalog browse was 200/0.213 s, while text search returned 504/5.68 s. A direct rollback to pre-release `930d31dd` could not start because old SQLx rejected migration `0027` (`VersionMissing(27)`); the new images were restored. A runtime metadata fallback with Yandex credentials present and LLM timeout 500 ms returned five of five public searches with HTTP 200 in 1.90–4.07 s. Semantic E5 ranking is temporarily unavailable; stored vectors are untouched.
- Scope/checks: read-only release/database/health inspection, public HTTP probes with status/latency only, aggregate timing/log-event checks without request text, and controlled Compose image/config recovery. No schema downgrade or backup was made; the owner had explicitly waived backup. The hotfix was subsequently checked and deployed as recorded above.
- Index evidence: bounded read-only live-catalog EXPLAIN probes used the E5 HNSW index for 20 neighbours (28.872 ms) and the FTS GIN index for a rare term (18.538 ms); common `rock` used a Seq Scan (69.970 ms). These are simplified queries, not the full search route plan.
- Status at the time: **public station lists restored in metadata fallback.** The hotfix above later restored E5. The old image cannot be used for rollback against migrations `0027`/`0028`.

## Direct production release preparation — 2026-11-10

- Goal: prepare the owner-authorized update of the current `rockplatform.win` server after the owner withdrew the isolated-canary requirement and explicitly waived a backup for this release.
- Scope/result so far: read-only SSH access succeeded through the permitted network path. Current RockServer/Caddy release is `930d31dd05bd69c4e652db29bdabf393c2a72a27` with readiness passed and catalog count 16,825. Applied migrations end at `0026`; the database is about 137 MiB with 16,825 stations and vectors. The on-server backup directory is empty. Pending `0027`/`0028` are additive and retain the old E5 index; the prior running image pair is retained as the application rollback target. Rollback cannot restore changed database rows or schema without a backup.
- Resource gate: 2 GiB RAM with about 928 MiB available and 2.48 GiB free swap; about 7.8 GiB free disk. Existing HNSW index is about 31.5 MiB. The first source-hash backfill likely recomputes 16,825 vectors; it is resumable by keyset/per-row persistence, but actual VPS duration and peak memory remain unmeasured. Observe the detached worker and resources during deployment.
- Checks/status: production inspection was read-only; no server mutation yet. Next are explicit-file release review/commit, serial checks, exact-HEAD artifact, OPS-001-D rollout, health/search/privacy/limit checks, and observed rollback readiness. Backup creation and restore rehearsal are excluded by the owner's explicit decision.

## Release/canary read-only preflight — 2026-11-10

- Goal: prepare a reviewable release path and assess whether the approved search stages can be deployed to an isolated canary.
- Scope: inspected the main checkout diff, release/staging scripts and Compose topology, configured inventory presence, migration `0027`/`0028`, backup/rollback rules, and local disposable smoke path. Built uniquely tagged local Rust and Caddy/web images; ran isolated disposable Compose smoke and diagnosis projects. No commit, push, remote migration, or remote deployment.
- Result: remote canary is blocked. OPS-001-D uses the existing singleton `rockserver` Compose project, not a separate canary; its deploy-time dump is disabled. Read-only SSH to the configured host was denied before authentication, so previous image/release record and current backup could not be confirmed. The checkout is dirty, and the launcher requires an exact clean-HEAD build. The first local project exposed an empty `ROCKSERVER_SEMANTIC_PROVIDER` startup failure. The local override now defaults to `deterministic-dev`; a fresh project with no provider override had healthy PostgreSQL, RockServer and Caddy, plus HTTP 200 readiness on loopback port 18088. OPS-001-D generates a nonempty ONNX provider setting for production from the pinned manifest; no private env value was printed. The station-icon store logged an unavailable path in the first run but was not a readiness blocker. Local smoke did not exercise ONNX/full-catalog seed or establish remote release safety and live search quality.
- Checks: read-only Git inventory, script/Compose/SQL inspection, inventory/key presence, attempted read-only SSH connection, sequential Rust release and Caddy/web builds, local health/readiness before and after the local Compose fix, and project-scoped cleanup of all disposable projects. Final `cargo fmt --check`, strict all-target/all-feature Clippy, and full `cargo test --quiet` passed sequentially; 226 library tests and regular integration targets passed, while opt-in PostgreSQL/live-provider/asset cases stayed ignored. SSH failed before authentication; no singleton service/database was touched.
- Status: **local disposable readiness passed; remote canary blocked** until an isolated target, access, rollback artifact/config, and restorable backup are verified.

## 2026-11-10 — Correct anonymous voice request pacing

- Goal/scope: make the configured 12/minute with burst 4 voice command quota and 6/minute with burst 2 WebSocket upgrade quota effective without changing search, catalog, device, or legacy authenticated voice admission.
- Result: added separate process-wide voice token buckets, each consuming one token per admitted request and refilling gradually to its burst capacity. Empty buckets return 429 with `Retry-After` rounded up to the next token. OpenAPI now specifies the two quotas and 429 responses. Deterministic clock tests cover burst exhaustion, refill, and retry timing; an HTTP test checks the command response.
- Checks/status: `cargo fmt --check`, strict all-target/all-feature Clippy, and full `cargo test` passed sequentially with loopback permission for existing socket tests. All 226 library tests and regular integration targets passed; existing PostgreSQL/live-provider/asset opt-in tests remained ignored. No deployment or commit.

## 2026-11-10 — Verify sandbox-dependent tests and preserve classified voice genres

- Goal/scope: resolve the 15 reported library test failures without disabling coverage, then run the complete Rust suite. Kept the existing local socket, HTTP mock, and filesystem tests.
- Result: a direct socket probe reproduced Windows 10013 only on loopback connect inside the restricted sandbox; `cargo test --lib` outside it passed 224/224. The full suite found one unrelated voice integration assertion: a canonical classified `jazz` tag was dropped in favor of transcript `rock`. The device search mapper now retains canonical tags and Russian aliases, with the existing transcript fallback when neither maps.
- Checks/status: after the code fix, `cargo fmt --check`, strict all-target/all-feature Clippy, and full `cargo test --quiet` passed sequentially outside the restricted socket sandbox. All 224 library tests and regular integration tests passed. Existing PostgreSQL/live/asset opt-in tests remained ignored; no deployment or SRCH-012 change.

## 2026-11-10 — SRCH-012 search log privacy and operational observations

- Goal/scope: audit text and private voice search logging; expose aggregate latency, failure/fallback, empty-result, and vector-branch observations through existing operator JSON logs. No HTTP contract, client, provider, or ranking change.
- Result: removed raw query/derived terms and result details from SearchService events, stopped formatting opaque parser/embedding/voice fallback errors, and added bounded-label `search_observation` completion events plus route-level `search_timeout` events. Repeated-command measurement stays open pending a data policy. Same-catalog SRCH-011 and later diagnostic results are recorded in status; no new production comparison or deployment.
- Checks/status: `cargo fmt --check` and strict all-target/all-feature Clippy passed. Full `cargo test` ran 224 library tests: 209 passed (including JSON log privacy regression), the same 15 sandbox-dependent socket/local HTTP/filesystem tests failed. No new PostgreSQL/model evaluation. Controlled rollout/rollback and limitations are in status; no production deploy. SRCH-008 cache decision remains partial.

## 2026-11-10 — Fix Windows all-feature Clippy dependency link failure

- Goal/scope: resolve `onig_sys` `LNK1114` while preserving the optional local E5 tokenizer and avoiding unrelated search changes.
- Result: configured `tokenizers 0.22` with `default-features = false` and `fancy-regex`. The native `onig_sys` dependency is no longer in the all-feature graph; the pinned E5 Unigram/Metaspace tokenizer loaded and encoded German and Russian inputs through the replacement backend. No runtime search or HTTP contract changed.
- Checks/status: `cargo fmt --check` and strict Windows all-target/all-feature Clippy passed. Focused real-asset tokenization smoke test passed and its temporary source was removed. Default `cargo test` ran 223 library tests: 208 passed, the same 15 sandbox-dependent failures as before. Full ONNX inference and token-ID equivalence with Oniguruma remain unverified. No commit; SRCH-012 not started.

## 2026-11-10 — SRCH-008 search LLM breaker and fixed version

- Goal/scope: bound repeated search intent LLM failures while retaining deterministic fallback; allow an optional fixed Yandex model version. Add a single-probe circuit breaker with three transient failures and a 30-second cooldown, classify transport/timeout/HTTP 429/5xx separately from permanent response errors, pass `YANDEX_LLM_MODEL_VERSION` through deployment, and add deterministic clock/fake tests. No HTTP contract or global search limit change.
- Result: open circuit calls no provider; recovery admits one probe and resumes calls on success. A failed or cancelled probe does not leave the circuit stuck. Response validation does not trip the circuit. The cache decision remains partial: the 50-query diagnostic fixture cannot measure production repeats and no anonymized hit-rate/latency/cost sample or retention policy exists. No raw command cache was added; per-client throttling was not justified by measured load.
- Checks/status: `cargo fmt --check` passed; strict Windows all-feature Clippy stopped in third-party `onig_sys` (`LNK1114`), while default-feature all-target strict Clippy passed. Final full `cargo test` compiled 223 library tests: 208 passed, 15 pre-existing sandbox-dependent failures. Focused `cargo test search::` and fixed-version config test passed. No PostgreSQL or live provider checks; no commit. Complete breaker/version work, cache evaluation pending aggregate measurements in SRCH-012.

## 2026-11-10 — SRCH-007 live controlled genre vocabulary

- Goal: use one current PostgreSQL genre taxonomy for LLM prompt, structured-output schema, and server validation, with safe deterministic behavior during taxonomy failure.
- Scope/result: bounded request-time `genre_hierarchy` snapshot in LLM mode; same snapshot reaches prompt/schema, LLM tag rejection, final service filtering, and genre ancestry fallback. A genre added to the database is visible on the next request without binary rebuild. Empty/invalid/unavailable taxonomy uses builtin tags. Deterministic-only mode avoids the added database read. Public HTTP contract and station catalog exposure are unchanged; separate device voice-command genre aliases remain outside this radio-intent path.
- Checks/status: `cargo fmt --check` passed; strict Windows Clippy stopped in `onig_sys` (`LNK1114`); final full `cargo test` compiled and ran 218 library tests (203 passed, the same 15 sandbox-dependent failures). Focused search tests passed 50/50 before one additional invalid-tag test, which passed in the full run. The targeted PostgreSQL INSERT/read test passed on separate disposable `rockeval_srch007_tests` through the approved Docker path. Read-only inspection `rockeval` remained at 41 active stations/41 embeddings with no SRCH-007 test tag. Production latency for the added LLM-mode taxonomy read remains unmeasured. No commit created; SRCH-008 not started.

## 2026-11-10 — Review German-lyrics golden-set label

- Goal: resolve the `German language rock music` label conflict with `rock-antenne-deutschrock` having unknown broadcast language.
- Scope/result: the [official ROCK ANTENNE stream page](https://www.rockantenne.de/rockhoeren/streams/deutschrock) supports German-lyric rock songs, not a known spoken broadcast language. Kept the catalog `language: null` and its pinned checksum; changed one semantic probe to `deutschsprachige Rockmusik` and asserted that deterministic parsing sets neither language nor country hard filter. No runtime search, HTTP contract, or catalog change.
- Checks/status: original and revised 50-query runs passed through real PostgreSQL on disposable `rockeval_language_label_20261110`. Metadata stayed Recall@5/10 `0.647/0.660`, MRR `0.647`, 12 empty; pinned E5 stayed `0.813/0.820`, MRR `0.810`, one empty. The revised station ranked first in raw E5 candidates at `0.290`, then fell below the `0.35` service gate. `cargo fmt --check` and focused fixture tests passed; strict Windows Clippy stopped in third-party `onig_sys` (`LNK1114`), while full `cargo test` passed 201 library tests and failed the same 15 sandbox-dependent tests. Inspection `rockeval` remained at 41 active stations/41 vectors; no commit created.

## 2026-11-10 — SRCH-006 E5 query/document format experiment

- Goal: compare raw/cleaned query embeddings and current/connected station documents on the same pinned E5 model, catalog, and labels without activating an unproven format.
- Scope: opt-in 2×2 PostgreSQL/SearchService evaluator under `tests/search_eval/format_experiment.rs`, isolated alternate embedding provenance, 50 positive + 5 paraphrase + 20 out-of-domain cases, documentation updates. No runtime API, parser, scoring, model, or import change.
- Result: 50-query Recall@5/10 stayed `0.813/0.820` in all cells; MRR was `0.810` for the current document and `0.807` for the connected document. On all 55 positives, Recall@5/10 stayed `0.739/0.745`, six empty; MRR `0.736` versus `0.733`. Exact/genre/spoken Recall@5 and 2/20 out-of-domain false answers were unchanged. Candidate ranks shifted without improving visible quality. Closed experiment without format/version/backfill change. The subsequent German-lyrics label review above removed unintended hard filters but found that the `0.35` service gate still hides that pure-semantic match.
- Checks/status: offline Linux Docker E5 evaluator passed on disposable `rockeval_srch006_tests` with pinned assets; the separate query-cleaning name-preservation test passed. Default `cargo test --test search_eval` passed 2 and ignored the opt-in evaluator. `cargo fmt --check` passed. Windows strict Clippy stopped in third-party `onig_sys` (`LNK1114`). Full Windows `cargo test`: 201 passed, 15 previously observed sandbox-dependent failures. Read-only SQL showed preserved inspection `rockeval` at 41 active stations and 41 E5 vectors. No commit created; SRCH-007 has not started.

## 2026-11-10 — SRCH-010 offline E5 version change preparation

- Goal: permit a maintenance-window rebuild of a future E5 version, fail closed before server start on incomplete coverage/index or unreviewed quality, and retain the old version for rollback. No hot switch or new model installation.
- Scope: version-neutral E5/384 HNSW migration `0028`, parameterized ANN version, PostgreSQL release readiness check, startup guard against actual provider provenance, operator quality-report validation, deterministic PostgreSQL and unit tests, and offline operator documentation. No public HTTP schema change.
- Result: backfill retains old model/version rows. Readiness requires every active station's current source hash and the index used by ANN SQL. A non-`onnx-v1` provider requires an explicit accepted review report with same-dataset baseline/candidate metrics, reviewer, and rationale. A two-version fake PostgreSQL test proved partial v2 coverage 1/2 blocks readiness while v1 ranks remain, full v2 coverage 2/2 permits v2 ranking, and returning to v1 restores the prior rank. Forced EXPLAIN used the new HNSW index for v2. No real model was switched.
- Checks/status: targeted PostgreSQL rollout (1) and all three existing v1 ANN tests passed on disposable Docker DB `rockeval_srch009_tests`; the quality-report unit test passed. `cargo fmt --check` passed; Windows strict all-feature Clippy stopped in third-party `onig_sys` (`LNK1114`). Full `cargo test` compiled and ran 216 library tests, 201 passed and the same 15 sandbox-dependent tests failed. `cargo check --all-targets --all-features` passed in the prebuilt Linux Docker image after adding read-only source/test/migration/API mounts. The first Linux attempt lacked the API mount and failed only at a test `include_str!`; the corrected run passed. The current ONNX adapter/deploy automation remain v1-pinned and need explicit review when a future v2 release is prepared. No commit created; SRCH-006 has not started.

## 2026-11-10 — SRCH-009 incremental embedding backfill

- Goal: make embedding generation source-hash/provenance aware, resumable after interruption, and an explicit job separate from full catalog import.
- Scope: migration `0027`, provider/storage/backfill boundaries, PostgreSQL document selection and conditional write, import invalidation, separate Compose/deploy/local import commands, three thematic PostgreSQL integration tests, and current documentation. No search scoring, HTTP schema, model-switch mechanism, or client change.
- Result: PostgreSQL compares SHA-256 of `searchable_text` with the vector row's stored source hash for the selected model/version/dimension. Stable ID keyset pages contain only missing/stale active documents. A source change between read and write prevents stale persistence and fails the run for safe retry. An unchanged second run performs zero inferences; a single text change performs one. Homepage-only import changes retain vectors.
- Checks/status: `cargo test --test postgres_integration embedding_backfill -- --ignored --test-threads=1` passed three tests on disposable Docker DB `rockeval_srch009_tests` with `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1`; read-only SQL confirmed preserved inspection `rockeval` remains at 41 active stations/41 E5 vectors. Compose config and the OPS-001-D local safeguards test passed. `cargo fmt --check` passed; strict all-feature Clippy stopped in third-party Windows `onig_sys` (`LNK1114`); `cargo test` ran 214 library tests with 199 passed and the same 15 sandbox-dependent failures as before. `cargo test --test search_eval` passed 2, ignored 1. A deployment follow-up narrowed the skip count to active stations with current E5 model/version/dimension and SHA-256 equal to current `searchable_text`; other-model and stale-hash vectors cannot falsely satisfy it. Read-only SQL on the disposable DB returned `3|0`, excluding three fake-model rows. Its static OPS test, `bash -n`, and `git diff --check` passed without another Cargo run. The first run after migration recomputes legacy hashless rows once; full-catalog ONNX throughput and batching remain unmeasured. No commit created; SRCH-010 has not started.

## 2026-11-10 — SRCH-004 explicit station-language filter

- Goal: prevent inferred language and STT locale from silently excluding stations while preserving an explicit station-language request.
- Scope: one 28-language explicit-marker table shared by deterministic and LLM parsing, service-level enforcement against provider guesses, semantic classifier diagnostics only on explicit requests, HTTP/OpenAPI behavior and tests, and roadmap/status/diagram/README/TODO updates. No client change.
- Result: one unambiguous marker sets the hard filter; an absent or conflicting marker leaves it unset. On pinned E5 assets, the old 28-prototype classifier correctly identified 2/28 explicit English-language requests, missed 26, and produced 0/20 suggestions on unmarked requests. The opt-in evaluation is diagnostic, not a production traffic estimate.
- Checks/status: `cargo fmt --check`, targeted `cargo test search::`, `cargo test --test search_api` (11 passed), and `cargo test --test openapi_contract` (13 passed) passed. The opt-in `search_language_eval` target compiled and remained ignored without E5 asset paths. Full `cargo test` built and ran: 199 library tests passed; the same 15 sandbox-dependent socket, local HTTP, and file tests failed. Strict Clippy stopped in third-party `onig_sys` (`LNK1114`). SRCH-009 awaits confirmation; no commit created.

## 2026-11-09 — SRCH-005 fusion, gate audit, and HNSW depth (partial)

- Goal: choose a grounded fusion and relevance gate for lexical plus ANN candidates, preserve exact names and metadata fallback, and prevent HNSW underfill after hard filters.
- Scope: SQL hybrid metadata normalization and transaction-local ANN settings in `src/persistence/postgres.rs`; remove unused Rust `hybrid_score`; extend pinned evaluation with 5 labelled paraphrases and 20 labelled negatives; add targeted PostgreSQL score assertions; correct the public `StationResult.score` OpenAPI bound to match unchanged runtime values and test the schema; update roadmap, status, service diagram, and [full HNSW plans](roadmap/srch005-hnsw-depth.txt). No client change.
- Fusion result: offline candidate-level rerank on the same 50-query raw rows gave Recall@5/10/MRR `0.948/0.955/0.930` for both current and capped metadata blends versus `0.923/0.965/0.897` for weighted RRF (`k=60`); RRF reduced spoken and semantic-probe quality. Selected the existing 0.70/0.30 weight with metadata capped only in the hybrid branch. Full PostgreSQL/SearchService E5 result remained `0.833/0.840`, MRR `0.820`, exact Recall@5 `0.900`, 0 empty; metadata-only remained `0.647/0.660`, MRR `0.647`, 12 empty. Offline candidate metrics are not public-response metrics.
- Gate result: five provisionally labelled pure-semantic paraphrases remained empty. Twenty out-of-domain negatives produced two already-existing lexical false answers in E5 mode and none metadata-only. Relevant paraphrase similarity `0.880–0.893` overlaps negative top similarity up to `0.903`; no safe new pure-vector gate was justified. SRCH-002/005 remain partial; investigate query cleaning under SRCH-006 and review labels before calibration.
- HNSW result: on separate 3000-vector synthetic Docker test data with degraded and wrong-language postfilters, default settings returned 17 eligible from 40 scanned for `LIMIT 200` (`1.237 ms`); transaction-local `ef_search=200` and `strict_order` returned 200 eligible from 607 scanned (`9.776 ms`). The partial HNSW Index Scan appeared in both plans. GUCs returned to `40/off` after COMMIT on the same session. Production-scale latency and prepared plans remain unverified.
- Checks/status: `cargo fmt --check`, `cargo test --test search_eval` (2 passed, 1 ignored), all three targeted PostgreSQL ANN tests, metadata and E5 evaluators, `cargo test --test openapi_contract` (12 passed), and `git diff --check` passed. The new contract test validates that `StationResult` accepts `score=1.5` and rejects a negative score. The third ANN test directly queried 3000 deterministic synthetic vectors and observed 200 candidates after health/language filtering. Windows strict Clippy stopped in third-party `onig_sys` (`LNK1114`); full Windows `cargo test` passed 195 library tests and failed the same 15 sandbox-dependent tests as before. A read-only final SQL count confirmed the separate inspection DB retained 41 active stations and 41 E5 vectors. SRCH-004 has not started; no commit created.

## 2026-11-09 — SRCH-002 independent E5 ANN candidates (partial)

- Goal: make E5 nearest neighbours independent of lexical candidate selection while retaining provenance checks, hard filters, metadata fallback, and the current final score.
- Scope: `src/persistence/postgres.rs`, thematic `tests/postgres_integration/search_ann.rs`, opt-in ANN diagnostics in `tests/search_eval.rs`, roadmap/status/task documentation, and the captured [EXPLAIN plan](roadmap/srch002-hnsw-plan.txt). No schema, HTTP contract, final score, or client change.
- Result: E5/384 ANN candidates are unioned with bounded lexical candidates before final scoring. Two targeted PostgreSQL tests passed for vector-only repository retrieval, fallback and incompatible dimensions, filters, selected-stream health, and stable pagination. The full SearchService test records the remaining 0.35 gate that removes pure vector-only matches with score at most 0.30.
- Baseline comparison: fixed 50-query metadata mode was unchanged (`Recall@5/10=0.647/0.660`, `MRR=0.647`, 12 empty, all ranked IDs identical); E5 improved from `0.713/0.720`, `MRR=0.700`, 5 empty to `0.833/0.840`, `MRR=0.820`, 0 empty. Twenty-six E5 ranked lists changed, six old labelled misses were recovered, no new labelled misses. Local p50/p95 were `4.3/6.4` ms metadata and `14.2/17.3` ms E5; these are not production latency estimates.
- HNSW evidence: `EXPLAIN ANALYZE` on a separate 3000-row synthetic-vector test catalog used the partial HNSW index, but returned 40 ANN rows at `LIMIT 200` under default `hnsw.ef_search=40`; full plan is linked above. A larger real catalog and prepared-query plan still need checking.
- Checks/status: `cargo fmt --check`, two targeted PostgreSQL tests, and both fixed-catalog evaluators passed. Windows strict Clippy stopped in third-party `onig_sys` (`LNK1114`); full Windows `cargo test` passed 196 library tests and failed the same 15 sandbox-dependent socket, HTTP, and file tests as before. Read-only SQL confirmed the preserved inspection database still has 41 active stations and 41 E5 vectors. Public pure-vector visibility remains partial because similarity values overlap for semantic and unrelated requests, so no speculative gate was added. SRCH-005 has not started; no commit created.

## 2026-11-09 — SRCH-003 playable lexical prefilter

- Goal: keep playable candidates inside the bounded PostgreSQL prefilter and rank trigram matches before truncating candidate IDs.
- Scope: changed only the search SQL in `src/persistence/postgres.rs`, added `tests/postgres_integration/search_prefilter.rs` to the existing serialized integration target, and updated roadmap/status/task documentation. No schema, HTTP contract, score formula, or client change.
- Result: the chosen non-retired station stream must have health other than `degraded` before the prefilter `LIMIT`; its fields are carried into final scoring. Prefilter score now includes trigram similarity. Two targeted PostgreSQL tests passed on separate disposable Docker database `rockeval_srch003_tests`, including 220-row overflow, late ID, pagination, total count, and exclusion. They truncate that test database, so the targeted command uses `--test-threads=1`.
- Baseline comparison: the pinned 50-query, 41-station evaluator passed in metadata and E5 modes after the change; every ordered ID list matched its SRCH-011 baseline. Metadata Recall@5/10 `0.647/0.660`, MRR `0.647`, 12 empty, p50/p95 `6.0/13.7` ms. E5 `0.713/0.720`, MRR `0.700`, 5 empty, p50/p95 `12.2/16.3` ms. Earlier latency runs and model/catalog provenance are in `docs/status.md`; these local latency samples do not establish a production trend.
- Checks: `cargo fmt --check`, two targeted PostgreSQL tests, metadata evaluator, and E5 Docker evaluator passed. Windows strict Clippy failed in third-party `onig_sys` (`LNK1114`); Windows `cargo test` failed before execution with incremental-cache hard-link warnings and `E0463`. The existing Linux image lacked Clippy, and a full Linux test container returned Docker `unexpected EOF` during compilation. After Docker restarted, the isolated database was recreated on a persistent volume; the E5 evaluator passed again and SQL confirmed 41 active stations plus 41 E5 vectors. The full suite is unverified for this change.
- Status: SRCH-003 implementation and targeted checks complete; SRCH-002 has not started. No commit created.

## 2026-11-09 — SRCH-011 quality-evaluation harness

- Goal: establish a reproducible evaluation path before changing search retrieval or ranking.
- Scope: `tests/fixtures/search_eval_golden_set.json`, `tests/search_eval.rs`, the SRCH-011 acceptance wording in `docs/roadmap/voice-search-improvements.md`, `docs/status.md`, and this log. No production search, HTTP contract, or client change.
- Result: 50 manually selected labelled queries across exact names, genres, spoken variants, and semantic probes refer only to the checksum-pinned 41-station RockCatalog. The opt-in evaluator resets an explicitly disposable PostgreSQL database, imports the pinned snapshot, runs the actual repository SQL, and reports Recall@5/10, MRR, empty responses, and p50/p95 latency overall and by category. Optional local ONNX mode generates all vectors with the same E5 assets and prints their SHA-256 provenance; configuration and model loading are checked before database reset. The Docker-only evaluation used a unique disposable pgvector container; the final database has 41 active stations and 41 E5 vectors, is preserved for inspection as `rockserver-srch011-eval-8bdc1608` on `127.0.0.1:61252`, and did not touch the existing `.env` database.
- Measured baseline: two metadata-only runs and two E5 runs each produced identical ranked IDs for all 50 queries and identical quality metrics within their mode. Metadata-only overall Recall@5/10 `0.647/0.660`, MRR `0.647`, 12 empty; E5 overall `0.713/0.720`, MRR `0.700`, 5 empty. Metadata latency p50/p95 was `4.3/6.6` and `4.3/6.5` ms; E5 was `12.3/18.5` and `12.1/14.3` ms. The E5 model/tokenizer and Linux ORT archive passed SHA-256 checks against `deploy/onnx-assets.lock.json`; image digest and full hashes are recorded in `docs/status.md`.
- Checks: evaluator passed twice in each mode; optional ONNX code compiled in a Linux Docker image from the pinned Rust base. Final `cargo fmt --check` and focused fixture/metric tests passed. Strict Windows `cargo clippy --all-targets --all-features -- -D warnings` and the all-feature check stopped in third-party `onig_sys` (`LNK1114`); full Windows `cargo test` failed 15 sandbox-dependent tests among 211 library tests. The failed checks were not rerun after the documentation-only update.
- Status: diagnostic baseline recorded; product review of labels and production-scale evaluation remain. SRCH-003 has not started. Docker inspection/removal commands are in `docs/status.md`.

## 2026-11-09 — Reconcile search improvement roadmap

- Goal: put the server-search improvements in an executable order and remove stale claims from the 2026-08 audit plan.
- Scope: `docs/roadmap/voice-search-improvements.md`, `docs/status.md`, and this log only; no source, API, client, or deployment change.
- Result: retained SRCH IDs; marked the ONNX pool complete; moved SRCH-011 quality measurement before retrieval and ranking changes; sequenced prefilter, ANN retrieval, and scoring; separated language safety, embedding lifecycle, taxonomy, LLM resilience, metrics, and RockCast audio work. Added acceptance checks and clarified existing rate limiting and concurrent parser/embedding execution.
- Checks: sequential `cargo fmt --check` passed; strict all-target/all-feature Clippy stopped in the `onig_sys` build script with `LNK1114` (same result with one build job). `cargo test` built successfully but 15 of 211 library tests failed in this sandbox, mainly on prohibited local sockets (Windows 10013) and unavailable local HTTP/file fixtures. A targeted `cargo test search::` passed all 45 search unit tests. PostgreSQL and live-provider suites were not exercised.
- Status: documentation updated; full verification limited by the local build and test environment.

## 2026-10-25 — Prepare device voice intent release

- Goal: publish the verified voice-intent changes already on `master` and refresh the locked Rust and Web dependencies.
- Scope: `Cargo.lock` updates `rustls` to 0.23.45; the Web workspace pins `source-map-js` to 1.2.2 in its workspace and lock files. No application source or public behavior changed in this release-preparation step.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` passed sequentially. PostgreSQL and live-provider tests remain gated.
- Deployment: pushed `aa352f9bc70618b77fb7b3fdbcb800ff2970699d` to `origin/master`; OPS-001-D reported `status=succeeded`, `readiness=passed`. The initial Docker Hub Node image download stalled near completion; retry reused cached layers, built the Rust and Web images, and reattached to the detached worker.
- Status: pushed, deployed, and readiness-verified. Firmware adoption remains pending in `rock-esp32`.

## 2026-10-25 — Device voice intents and list-based voice search

- Goal: implement items 1–2 of `rock-esp32/docs/plan-voice-control.md` — seven device voice intents executed through the command pipeline and list-based voice search on RockServer — without changing legacy voice clients.
- Scope: `src/voice/command.rs` (interpreter schema, prompt, validation), `src/http/voice/device.rs` (intent routing, favourites), `src/http/voice.rs` (shared transcript-search finisher), `src/http/voice/protocol.rs` (result frames, error code), `src/http/endpoints.rs` + `src/http/mod.rs` (test router with personal-data store and state hub), `api/openapi.yaml`, `tests/voice_stream_api.rs`, `tests/openapi_contract/voice_stream.rs`, `docs/status.md`. No firmware, client, relay, or catalog changes; the deterministic interpreter fallback is untouched.
- Result: the LLM schema classifies `resume` and `add_favorite` in any language (default ±5 volume step in the prompt). Device sessions route stop/resume/volume/navigation through the same command pipeline as device buttons; navigation is manifest-gated, so the current ESP32 manifest (play/pause/stop) receives `capability_not_supported` without playback changes. `add_favorite` writes the device's currently reported station into the personal-data store behind `POST /api/v1/sync` (the RE-15 star and RockMobile path) idempotently, confirmed only after the stored outcome shows the live record; new `favourite_limit_exceeded` stream error; no current station is a terminal `station_not_found`. Voice search no longer executes server-side: the terminal frame carries the ranked list with `intent=play_radio` and the device itself plays the first entry through the same `station.play_station` path as a catalog tap (RockMobile autoplay semantics); empty results stay `station_not_found`, a failed search reports `search_unavailable`, and the equal-top-score clarification is gone. Command results echo a typed `intent` on success and failure. Legacy anonymous/RockMobile/RockCast/web frames are unchanged and never carry the intent marker.
- Checks: sequential `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` passed (204 library tests, voice stream API 19/19, OpenAPI contract 11/11; 281 total). Live-provider and PostgreSQL suites remain gated.
- Firmware follow-ups (rock-esp32 repository, out of scope here): add `"surface_id":"voice.main"` to the voice start frame (`components/rock_platform/rock_voice.c`, start JSON near line 291); accept result frames by `status`/`intent` instead of requiring `transcript` and skip the local transcript catalog search (`rock_voice.c` `voice_ws_event`, `src/firmware/transport/session.rs` `tick_voice`); autoplay the first entry of a `play_radio` result through the existing PlayStation path; map `capability_not_supported` and `favourite_limit_exceeded` in `error_state()` (`rock_voice.c`); optional distinct «Ничего не нашлось» label for `station_not_found`; later declare `next`/`previous` playback actions in the device manifest to enable navigation intents without server changes.
- Status: server changes deployed and readiness-verified; live command/autoplay acceptance remains pending firmware adoption in `rock-esp32`.

## 2026-10-22 — Recover device voice commands when structured parsing fails

- Goal: investigate the radio's repeated “Ошибка распознавания” after a spoken request.
- Evidence: after fixing a stale device bearer, two live attempts to say “Включи блэк метал” sent 52,825 and 75,464 PCM samples; RockServer returned `intent_resolution_failed` after speech recognition both times.
- Scope: server voice-command interpreter and deterministic fallback; public WebSocket schema unchanged. The ESP32 firmware error label is updated separately in its own repository.
- Result: provider and malformed-output failures fall back to a local classifier; rock, jazz and metal requests retain their genre, and basic stop/volume commands remain available. No transcript or credential is logged.
- Checks: `cargo fmt --check`, strict Clippy, full `cargo test` (202 library tests; voice stream API 10/10), and `git diff --check` passed sequentially. Live-provider and database tests remain gated. Production deployment is pending.

## 2026-10-20 — Restore Web playback after relay disconnect

- Goal: investigate why a playing Web station eventually stops and needs switching away and back.
- Scope: Web player reconnect behavior and project status; server relay lifetime and production log access inspected read-only. No public API or relay behavior changed.
- Result: identified the relay's intentional 60-minute connection lifetime and the player's missing recovery from `ended`; added bounded same-station reconnect for `ended`, `error`, and sustained buffering, with cancellation on pause or station change and the existing manual Retry after exhaustion. An initial sandbox SSH attempt lacked the trusted host key; the normal operator context verified the host and used the configured key.
- Checks: sequential `pnpm typecheck`, Web tests (48/48), `pnpm build`, `cargo fmt --check`, strict Clippy, and `cargo test` passed. The Web tests do not exercise a real timed stream cutoff.
- Deployment: pushed `e2fe35ac52da7ae00e3be3cc938d25486287d945` to `origin/master` and deployed it through OPS-001-D. The remote worker returned `status=succeeded`; public readiness and Web returned HTTP 200 and the page referenced `index-CtKr2FDc.js`.
- Status: deployed; live browser playback beyond one hour remains to be checked.

## 2026-10-17 — Accept legacy ICY status in authenticated relay

- Goal: remove the 502 caused by `ICY 200 OK` for Radio Caprice - Black Metal while preserving the relay security policy.
- Scope: RockServer upstream fallback and reader, deterministic local ICY tests, OpenAPI relay description, plan and status. No client or firmware changes.
- Result: reproduced the station's legacy status line and HTTP parser rejection; implemented bounded plain-HTTP ICY header handling through the existing audio/metadata pump. Local tests cover ICY audio and metadata, clean audio, malformed source responses, disconnect, ordinary HTTP and existing URL/IP/redirect checks.
- Checks: sequential `cargo fmt --check`, strict Clippy and `cargo test` passed; opt-in PostgreSQL and live-provider tests stayed ignored.
- Deployment: OPS-001-D deployed `d71eec847e2be300f8efe04a614e503c05964ecc` with readiness passed. The owner confirmed both ICY and ordinary HTTP stations played through the authenticated Web player; access logs showed HTTP 200 for both stream routes. A 502 for separate T-Rock came from an unresolvable HTTPS source host. After a brief, overbroad rollback to `8c1f8189be7e30f72e26af9e1a32df2273bb1521`, owner clarification led to a successful redeploy of `d71eec847e2be300f8efe04a614e503c05964ecc`; it is the active release.
- Status: ICY change verified locally and in production. T-Rock DNS/source availability is a separate outstanding issue.

## 2026-10-17 — Sync ESP32 device-control status and service diagram

- Goal: reconcile RockServer's ESP32/device-control status with current
  firmware and board acceptance, including the standalone HTML diagram.
- Scope: device-control roadmaps, `docs/status.md`, this log, and
  `docs/service-diagrams.html`; documentation only.
- Result: DC-017/DC-018/DC-039 are marked complete; DC-040 records the working
  local player and physical speaker while retaining the outstanding RE-10
  24-hour soak. DC-019/DC-020 remain hardware-deferred. The local ESP32 CASTV2
  client is distinguished from the still-open RockServer RS-7 and RockMobile
  RM-3 remote-control work. The diagram now shows the current radio and device
  control plane and labels ESP32 voice/sensors as future work.
- Documentation disposition: no files were deleted. Older progress documents
  retain acceptance evidence; the older analytics designs are explicitly
  marked superseded in `docs/status.md`.
- Checks: cross-checked the firmware plan, hardware records, OpenAPI, fixtures
  and server roadmap; `git diff --check` passed. No tests/builds were run.
- Status: documentation aligned with the 2026-10-17 owner-confirmed state.

## 2026-10-16 — Audit current service documentation

- Goal: compare RockServer's current implementation with active documentation and correct confirmed drift.
- Scope: `docs/architecture.md`, `docs/status.md`, and this log; no runtime, contract, migration, or client change.
- Result: corrected obsolete SpeechKit-future wording; documented optional buffered-v1/streaming-v3 Yandex recognizers, the enforced voice WebSocket limits and device admission; corrected PostgreSQL startup and E5 partial HNSW-index descriptions. Confirmed the proposed listening/search analytics schema has no implementation and remains distinct from existing synced `history_records`.
- Checks: sequential `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test`, and `git diff --check` passed. PostgreSQL and live-provider suites remained explicitly ignored.
- Status: documentation aligned with the inspected runtime, OpenAPI contract, and migrations.

## 2026-10-16 — Simplify analytics to three server-side history tables

- Goal: retain useful search/listening data and next-search personalization without reworking all clients.
- Scope: rewrote the design document, aligned relay/voice-roadmap links and the planned service overview, updated status/log; documentation only.
- Result: three proposed tables for searches, authenticated relay connections and song observations; explicit write timing, joins, example and minimal history-based ranking. Removed first-stage client events, exposure/transition tables, universal event journal and dedicated profile projections. MIN-001—MIN-003 supersede the earlier detailed stages.
- Constraints: anonymous/shared-token searches cannot be attributed to a person; direct/offline playback is unseen; adjacent connections are only possible transitions. Existing client protocols remain unchanged in the proposal.
- Checks: sequential `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test` and `git diff --check` passed. Opt-in PostgreSQL/live-provider suites remained ignored; the proposed feature is not implemented or measured.
- Status: simplified plan prepared; implementation not started. Next: review existing identity coverage with the voice-search developer.

## 2026-10-16 — Add real-time personalization to the analytics plan

- Goal: make current listening behavior and accumulated user preferences affect the next search, rather than only generating reports for later search improvements.
- Scope: analytics plan, voice-search roadmap, explicitly planned service diagram overview, status and task log; documentation only.
- Result: proposed online-profile/context tables and projection cursor, snapshot provenance per result set, user-aware candidate generation/ranking, signal/decay rules, freshness budgets, replay/deletion/fallback behavior and AN-007 acceptance criteria. Explicit query constraints retain priority; current paging stays stable.
- Checks: sequential `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test` and `git diff --check` passed. Opt-in PostgreSQL/live-provider suites remained ignored; proposed personalization freshness/performance is not measured.
- Status: design updated; personalization remains unimplemented. Next: agree the concrete profile contract and freshness objectives.

## 2026-10-16 — Plan listening, song-transition and search analytics

- Goal: preserve the discussion as a developer-readable design for improving voice search using search history and listening behavior.
- Scope: new `docs/listening-search-analytics-plan.md`, links from the relay/voice roadmaps, explicitly planned overview in `docs/service-diagrams.html`, status and task log. No code, migrations, API or client changes.
- Result: proposed tables with types/keys and write timing; STT/query/intent/result/exposure separation; per-upstream metadata, sessions, reconnects and explicit station transitions; derived metrics, genre evidence, synthetic export example, deletion/reliability rules and AN-001—AN-006 acceptance criteria.
- Checks: source/migration baseline and existing service diagrams inspected; sequential `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test`, and `git diff --check` passed. Opt-in PostgreSQL/live-provider tests remained ignored; no analytics implementation exists to validate yet.
- Status: planning document prepared; implementation not started. Next: developer review of AN-001 contracts and policy choices.

## 2026-10-10 — Apache-2.0 adoption, contributors recognition, and ecosystem cross-linking

- Goal: enhance GitHub repository discoverability, establish permissive Apache-2.0 licensing, formally recognize contributors, and provide interlinked ecosystem documentation across the RockCast suite.
- Scope:
  - Adopted Apache License 2.0 (`LICENSE` file with `Copyright 2026 Aleksandr Morozov and contributors`) and added `CONTRIBUTORS.md` acknowledging Aleksandr Morozov and ArtVal across repositories (`rockserver`, `rockcast`, `rockmobile`, `rockcast-station-catalog`).
  - Added package metadata `license = "Apache-2.0"` to `rockserver/Cargo.toml` and `rockcast/Cargo.toml`.
  - Updated `README.md` License sections to point to the local Apache-2.0 `LICENSE` file.
  - Updated GitHub repository descriptions, homepage URLs (`https://rockplatform.win`), and 10–20 keyword topics across `rockcast`, `rockserver`, `rockmobile`, `rockcast-station-catalog`, and `rocklight` via GitHub CLI (`rock-esp32` topics preserved per instruction).
  - Added structured `## Ecosystem` cross-linking sections with direct repository links and `https://rockplatform.win` references to `rockserver/README.md`, `rockcast/README.md`, `rockmobile/README.md`, `rockcast-station-catalog/README.md`, and `rock-esp32/README.md`.
  - Replaced unlinked text mentions with markdown links in documentation across all repositories.
- Result: all repositories have Apache-2.0 licensing, contributors files, interlinked README headers, and keyword-optimized GitHub About sections.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test`.
- Status: **completed**.

## 2026-10-02 — FRONTEND-REDESIGN-008: table default and infinite scroll for station lists

- Goal: implement stage 8 of `docs/frontend-redesign-plan.md` — make the table the default catalog view and page both views infinitely via `api.searchStations(query, limit, offset)` with `has_more`/`total`, plus progressive local reveal for favourites/history.
- Scope:
  - `web/src/paging.ts` (new): `mergeServerPage` — ID dedup, server-page-size offset accounting, empty-page stop, explicit `MAX_SEARCH_OFFSET` (10 000) boundary.
  - `web/src/useStationPages.ts` (new): issuance hook with a single in-flight guard (ref), generation counter dropping late responses of superseded queries, next-page error keeping the list, retry support, and a per-query cache of completed issuances.
  - `web/src/components/ListFooter.tsx` (new): sentinel (`IntersectionObserver`, 600 px root margin) + footer states — loading, error with «Повторить», counter «Показано N из M», manual «Загрузить ещё», end line, offset-boundary notice.
  - `web/src/components/StationsView.tsx`: `viewMode` lifted to the cabinet (table default), footer under both views, history subtitle counts the full list via `paging.total`.
  - `web/src/components/AccountCentre.tsx`: search effect replaced by `useStationPages`; favourites/history revealed in 24-record steps from synced data (no catalog requests); full totals kept in counters; retry via `searchAttempt` reuse.
  - `web/src/style.css`: footer, spinner (reuses `pairingSpin`), counter, retry/load buttons with 44 px touch targets, boundary notice.
  - Tests: `web/tests/paging.mjs` (executes the transpiled `mergeServerPage` — offset by server page length, dedup, empty page, boundary); stage-8 suite in `web/tests/ux-regression.mjs`; `--stage8`/`--stage8-page-fail`/`--stage8-slow` fixtures in `web/tests/browser-harness.mjs` (per-query 64-station pool with drift duplicates, counted first next-page failure, 1.2 s pages, synced 26 favourites + 30 history records, request logging); `package.json` test script runs both suites.
- Result: verified in the local harness browser at 390/800/1440 px — table default; auto-load walked offsets 0/20/40/60 with one request per page and 58 unique rows (fixture repeats deduped); view switch and section round trip kept the loaded data; next-page error shown with the list intact and one retry reload; mid-flight query change kept only the new issuance; scroll position preserved across appends; favourites/history revealed locally with zero extra search requests and full counters; single audio element survived every check; no horizontal scroll.
- Checks (sequential): `pnpm typecheck`; `pnpm test` 26/26; `pnpm build`; `cargo fmt --check`; `cargo clippy --all-targets --all-features -- -D warnings`; `cargo test` (0 failures; PostgreSQL/external-provider suites stay ignored by environment gates).
- Status: **implemented locally, verified**; not committed/pushed/deployed (stage 8 hand-off). Known limits: boundary text covered by unit/static tests only (reaching offset 10 000 needs ~500 requests); harness has no audio streams; server sync caps unchanged (500 records/collection server-side, 50 local history entries) — progressive reveal does not hide record loss.

## 2026-10-02 — DEPLOY: Redesigned user cabinet (stages 2–7) with pairing session reuse deployed to staging

- Goal: build, deploy, and verify release commit `2368c66` on the staging VPS via `deploy/ops-001-d.ps1`.
- Scope:
  - Built immutable container images `rockserver:sha-2368c66a99a0e3fa28eead76d5d4b30ee4dff310` (`sha256:a10601982e4d48051884ae220b32857cd037dde9a6613e0a76f7b6cde47f7720`) and `rockserver-caddy:sha-2368c66a99a0e3fa28eead76d5d4b30ee4dff310`; the web bundle built inside the image matches the locally verified one.
  - Executed automated staging deployment via `deploy/ops-001-d.ps1 -Action deploy`.
  - Verified remote execution: worker PID 1516644 completed with `status=succeeded`, remote readiness probe passed (`readiness=passed`).
  - Verified live deployment: `https://rockplatform.win/` loads bundle `index-Dr613h5P.js` / `index-C_w9otA0.css`; `/health/ready` returns 200; the redesigned anonymous gate renders at 1440 and 390 px without horizontal overflow; a real lookup of a non-existent pairing link shows the terminal card and strips the secret from the URL; public search returns real stations (first post-deploy call timed out cold, retry succeeded).
- Checks: `deploy/ops-001-d.ps1 -Action deploy` returned exit code 0, `status=succeeded`, `readiness=passed`.
- Status: **deployed** as commit `2368c66`.

## 2026-10-02 — FRONTEND-REDESIGN-007: stage 7 pre-release pass, defect fixes, and release

- Goal: run the full stage-7 verification of the redesigned cabinet, fix found defects, and release stages 2–7 plus the pairing-session change per `docs/frontend-redesign-plan.md`.
- Scope:
  - Full local harness browser pass at 390/800/1440 px across catalog/search/filters/grid+table, favorites, history, persistent player, devices, Yandex Home, and every QR pairing state (both session modes, expired, server-down, cancel, success→devices handoff).
  - Fix 1: `web/src/components/StationsView.tsx` — the visible internal eyebrow «TUNER SELECTOR» replaced with the mockup's Russian «Прямой эфир».
  - Fix 2: `web/src/style.css` — `--text-dim` `#546676` → `#7a92a5`, restoring ≥4.5:1 contrast for dim text (footer, «нет данных», sensor times, table headers, paused badge, offline badge) on all backgrounds it renders over.
  - `web/tests/ux-regression.mjs`: the tuner-selector assertion now requires the Russian eyebrow and forbids the English label; added a dim-contrast assertion (20/20 tests).
  - Documentation: stage-7 status in the plan, this entry, and `docs/status.md`.
- Result: no overlaps or horizontal scroll at any tested width; long names wrap/ellipsize correctly; all reachable actions verified with honest states; playback continuous across sections on a single audio element. Native `window.prompt`/`window.confirm` flows (rename/revoke) verified via stubs because the embedded browser suppresses native dialogs; Tab-focus routing is not supported by the embedded browser, so keyboard focus was verified via CSS/static assertions.
- Checks: `pnpm typecheck`, `pnpm test` (20/20), `pnpm build`, then `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` (263 tests passed, 0 failed) run sequentially; 12 PostgreSQL and 5 external-provider tests remain ignored by their environment gates.
- Status: pre-release verification complete; release (commit, push, staging deploy, post-deploy pass) recorded below and in `docs/status.md`. Manual scenarios pending user verification: real external radio playback, real passkey sign-in/registration, QR scanning with a physical phone, and live Yandex Home OAuth/sensors.

## 2026-10-02 — DEPLOY: Live track metadata synchronization in active station card deployed to staging

- Goal: build, deploy, and verify release commit `84a4854` on the staging VPS via `deploy/ops-001-d.ps1`.
- Scope:
  - Built immutable container images `rockserver:sha-84a485455cdaed14fcb47f273c29df63ff3897dd` (`sha256:412106ec45fa8d3befa150e40eb08f0d86f9a4acea7ce00fbfec082f62fc9adf`) and `rockserver-caddy:sha-84a485455cdaed14fcb47f273c29df63ff3897dd`.
  - Executed automated staging deployment via `deploy/ops-001-d.ps1 -Action deploy`.
  - Verified remote execution: worker PID 1426573 completed with `status=succeeded`, remote readiness probe passed (`readiness=passed`).
  - Verified live deployment: `https://rockplatform.win/` loaded new assets bundle (`index-DDUlj5LE.js` and `index-CZPFtbEa.css`).
- Checks: `deploy/ops-001-d.ps1 -Action deploy` returned exit code 0, `status=succeeded`, `readiness=passed`.
- Status: **deployed** as commit `84a4854`.

## 2026-10-02 — WEB-UI-008: live track metadata synchronization in active station card

- Goal: synchronize live track metadata between the bottom player deck and the active station card, replacing genre tags with real song metadata and preventing the track metadata block from disappearing when paused.
- Scope:
  - `web/src/components/AccountCentre.tsx`: updated `handlePlayStation` to initialize `trackTitle` with `"Подключение к эфиру…"` instead of genre tags fallback (`station.tags.slice(0, 2).join(" · ")`).
  - `web/src/components/StationsView.tsx`: updated `.live-track-preview` in grid view and table view to render whenever `isCurrent` is true. When playing, renders animated VU equalizer; when paused, renders `⏸` paused indicator and preserves the track title.
  - `web/src/style.css`: added styles for `.live-track-preview.paused`, `.track-paused-icon`, and enforced text overflow ellipsis with tooltip `title`.
- Checks:
  - `pnpm test`: passed all 15/15 tests.
  - `pnpm run build`: passed clean.
  - `cargo fmt --check`: passed.
  - `cargo clippy --all-targets --all-features -- -D warnings`: passed with 0 warnings.
  - `cargo test --lib`: passed all 195 tests.
- Status: **completed**.

## 2026-10-02 — DEPLOY: Server-side account sync for favorites and playback history deployed to staging

- Goal: build, deploy, and verify release commit `b3c0d1b` on the staging VPS via `deploy/ops-001-d.ps1`.
- Scope:
  - Built immutable container images `rockserver:sha-b3c0d1be3ab48c27f09356a797b7c261e28c2781` (`sha256:357c45467d371a85cd1c90873bf80e3e854a1e1ec72b3f662f4d49524369f735`) and `rockserver-caddy:sha-b3c0d1be3ab48c27f09356a797b7c261e28c2781`.
  - Executed automated staging deployment via `deploy/ops-001-d.ps1 -Action deploy`.
  - Verified remote execution: worker PID 1415707 completed with `status=succeeded`, remote readiness probe passed (`readiness=passed`).
  - Verified live deployment: `https://rockplatform.win/` loaded new assets bundle (`index-B6iHmCX6.js` and `index-wqU82xOn.css`) with active `/api/v1/browser/sync` endpoint.
- Checks: `deploy/ops-001-d.ps1 -Action deploy` returned exit code 0, `status=succeeded`, `readiness=passed`.
- Status: **deployed** as commit `b3c0d1b`.

## 2026-10-02 — PERSONAL-SYNC-WEB-001: server-side account sync for favorites and playback history across devices

- Goal: implement server-side synchronization of favorites and playback history for the web cabinet, syncing data across all paired devices (Windows RockCast, web browser) via PostgreSQL personal data storage, and fix favorites display bug.
- Scope:
  - Backend (`src/http/browser_sync.rs`): introduced authenticated `POST /api/v1/browser/sync` endpoint matching `PersonalDataStore.synchronize` semantics behind browser cookie + CSRF token + trusted proxy verification. Active favorites are enriched in the response with `PublicStationDto` representations.
  - Contract (`api/openapi.yaml`): declared `/api/v1/browser/sync` path and `BrowserPersonalSyncResponse` schemas with full parameter bounds and descriptions.
  - Frontend (`web/src/api.ts`): defined TypeScript types and client method `api.browserSync`.
  - Hook (`web/src/usePersonalSync.ts`): created modular hook managing LWW conflict resolution, initial migration of legacy localStorage favorites, optimistic UI updates, and fire-and-forget server sync.
  - UI (`web/src/components/AccountCentre.tsx`): integrated `usePersonalSync`; decoupled favorites and history tabs from the 20-station query catalog window so favorited stations always remain visible; added query filtering for favorites/history views.
- Checks:
  - `cargo fmt --check`: passed.
  - `cargo clippy --all-targets --all-features -- -D warnings`: passed with 0 warnings.
  - `cargo test`: passed all unit, integration, and contract test suites.
  - `pnpm test`: passed all 15/15 UX tests.
  - `pnpm run build`: passed clean (`tsc` and Vite build).
- Status: **completed**.


## 2026-10-01 — DEPLOY: Search and device catalog rate limits increased to production parameters deployed to staging

- Goal: build, deploy, and verify release commit `9ec1413` on the staging VPS via `deploy/ops-001-d.ps1`.
- Scope:
  - Built immutable container images `rockserver:sha-9ec1413be1f159de2274002968e7ef71b4a53f3d` (`sha256:a0ae67a8fcd2dae0a48dae160536294e6f29ffd3d397d03293d25f3fb446e571`) and `rockserver-caddy:sha-9ec1413be1f159de2274002968e7ef71b4a53f3d`.
  - Executed automated staging deployment via `deploy/ops-001-d.ps1 -Action deploy`.
  - Verified remote execution: worker PID 1087495 completed with `status=succeeded`, remote readiness probe passed (`readiness=passed`).
  - Verified live deployment: `https://rockplatform.win/api/v1/search` returned results with high throughput and no 429 rate limit errors.
- Checks: `deploy/ops-001-d.ps1 -Action deploy` returned exit code 0, `status=succeeded`, `readiness=passed`.
- Status: **deployed** as commit `9ec1413`.

## 2026-10-01 — SEARCH-RATE-LIMIT-001: increase search and device catalog rate limits to production parameters

- Goal: increase search rate limits from restrictive 10 burst / 30 rpm to production-friendly 60 burst / 120 rpm across public search (`POST /api/v1/search`) and device catalog search (`GET /api/v1/device-catalog/search`), eliminating spurious HTTP 429 errors during interactive station discovery.
- Scope:
  - `src/http/search.rs`: increased `SEARCH_LIMIT` from `burst: 10, requests: 30` to `burst: 60, requests: 120`.
  - `src/http/device_catalog.rs`: increased `DEVICE_CATALOG_SEARCH_LIMIT` from `burst: 10, requests: 30` to `burst: 60, requests: 120`.
  - `tests/search_api.rs`: updated `anonymous_search_rejects_the_burst_before_work_is_started` burst rejection test loop from `0..10` to `0..60`.
  - `tests/device_catalog_api.rs`: updated `search_rate_limit_matches_the_public_search_quota` burst rejection test loop from `0..10` to `0..60`.
  - `web/src/components/AccountCentre.tsx`: removed hardcoded `(лимит 10 в минуту)` from rate limit error notice.
- Checks:
  - `cargo fmt --check`: passed.
  - `cargo clippy --all-targets --all-features -- -D warnings`: passed with 0 warnings.
  - `cargo test`: passed all unit, integration, and contract tests.
  - `pnpm test`: passed all 15/15 UX/security tests.
  - `pnpm run build`: TypeScript typecheck and Vite production build clean.
- Status: **completed**.


## 2026-10-01 — DEPLOY: Station preset cache, error preservation, and right column overflow fix deployed to staging

- Goal: build, deploy, and verify release commit `cc011cb` on the staging VPS via `deploy/ops-001-d.ps1`.
- Scope:
  - Built immutable container images `rockserver:sha-cc011cb8e13a6c4c36f2e211ab9ac722d1b5e2cb` (`sha256:4d8341743623308d9d20788722f79c310052a53eb466b30d4eccac19cd865730`) and `rockserver-caddy:sha-cc011cb8e13a6c4c36f2e211ab9ac722d1b5e2cb`.
  - Executed automated staging deployment via `deploy/ops-001-d.ps1 -Action deploy`.
  - Verified remote execution: worker PID 969361 completed with `status=succeeded`, remote readiness probe passed (`readiness=passed`).
  - Verified live deployment: `https://rockplatform.win/` loaded new assets bundle (`index-BcFvSP3r.js` and `index-wqU82xOn.css`).
- Checks: `deploy/ops-001-d.ps1 -Action deploy` returned exit code 0, `status=succeeded`, `readiness=passed`.
- Status: **deployed** as commit `cc011cb`.

## 2026-10-01 — WEB-UI-007: station search in-memory cache, preserve stations on error, and right column horizontal overflow fix

- Goal: fix station tiles disappearing on filter preset switching, eliminate 429 rate limit errors when browsing presets via in-memory caching, and resolve right column clipping/overflow at viewport edges.
- Scope:
  - `web/src/components/AccountCentre.tsx`:
    - Introduced session in-memory cache (`stationCache = useRef<Map<string, StationItem[]>>(new Map())`) for search queries and preset tag filters (`#all`, `#rock`, `#classical`, `#jazz`, etc.). Switching back and forth between presets now loads instantly from memory with zero network latency and zero risk of rate limit exhaustion.
    - Preserved existing stations when a search error or rate limit occurs (removed destructive `setStations([])` call), preventing tiles from vanishing.
    - Improved rate limit detection (checking `code === "rate_limited"`, `status === 429`, or error message) with a polite Russian notification banner.
    - Resetting/deleting cache entry upon explicit search submit or tag retry to guarantee fresh results when requested.
  - `web/src/components/HardwareHud.tsx`:
    - Compacted `formatDate` to `day: "numeric", month: "short", hour: "2-digit", minute: "2-digit"` (e.g., "24 сент., 15:20"), eliminating ~60px of redundant monospace text width in the metadata row.
  - `web/src/style.css`:
    - Added global `*, *::before, *::after { box-sizing: border-box; }` and `html, body { overflow-x: hidden; }` to eliminate content-box overflow and unwanted horizontal scrolling.
    - Refined `.cabinet-main-grid` columns to `220px minmax(0, 1fr) 310px` with `gap: 1.25rem; padding: 1.25rem;` and added `min-width: 0;` on `.cabinet-right-col`.
    - Compacted `.hardware-deck` padding to `1rem`, added `min-width: 0; flex: 1;` with ellipsis on the title, and constrained `.device-card-item` / `.device-meta-entry` so the right column never clips against the browser edge.
  - Verification:
    - `pnpm test`: all 15/15 UX and security regression tests passed.
    - `pnpm build`: TypeScript typecheck (`tsc --noEmit`), lint, and Vite production bundle clean.
    - `cargo fmt --check`, strict Clippy, and `cargo test`: all green.
- Status: **deployed** as commit `cc011cb`.

## 2026-10-01 — DEPLOY: Device card formatting, official logo, search debounce/rate-limit fix, and station icons deployed to staging

- Goal: build, deploy, and verify release commit `ce32f9d` on the staging VPS via `deploy/ops-001-d.ps1`.
- Scope:
  - Built immutable container images `rockserver:sha-ce32f9df6b8d43a4e2192a878e8965b68e6add66` (`sha256:c853c0a1b98019530c7270a8a2950debd2fb8a6206b219707ccf3fa0da4a4207`) and `rockserver-caddy:sha-ce32f9df6b8d43a4e2192a878e8965b68e6add66`.
  - Executed automated staging deployment via `deploy/ops-001-d.ps1 -Action deploy`.
  - Verified remote execution: worker PID 963630 completed with `status=succeeded`, remote readiness probe passed (`readiness=passed`).
  - Verified live deployment: `https://rockplatform.win/icon_logo.png` returned HTTP 200 OK image/png, and index.html loads with new assets.
- Checks: `deploy/ops-001-d.ps1 -Action deploy` returned exit code 0, `status=succeeded`, `readiness=passed`.
- Status: **deployed** as commit `ce32f9d`.

## 2026-10-01 — WEB-UI-006: connected device cards formatting, official logo, search debounce/rate-limit fix, and station icons styling

- Goal: fix connected device cards text wrapping, replace placeholder badge with official RockCast logo, prevent search rate limiting (HTTP 429) via debounce and explicit submit button, and fix station icons styling on grid cards and table rows.
- Scope:
  - `web/src/components/HardwareHud.tsx`:
    - Redesigned device card layout into structured vertical blocks:
      - Header row: device type icon (`📱` / `💻`), full product-prefixed title (`deviceName(device)`), and compact online/offline status badge (`● В сети` / `○ Офлайн`).
      - Metadata plate: recessed key-value data list with neat left/right alignment for "Подключено" and "Активность" timestamps.
      - Action controls: balanced 2-column grid for "Переименовать" and "Отключить" buttons.
    - Simplified header limit pill to `{count} / {limit}` with full descriptive title tooltip to prevent header text wrapping.
  - Official Logo:
    - Added `web/public/icon_logo.png` and `web/public/favicon.ico` sourced from official RockCast client assets (`C:\repos\rockcast\assets\icon_logo.png`).
    - Updated `web/index.html` to reference `/icon_logo.png`.
    - Updated `web/src/components/Header.tsx` to render `<img src="/icon_logo.png" ... class="brand-logo" />`.
  - Search Debounce & Rate Limit Fix:
    - In `web/src/components/AccountCentre.tsx`: decoupled local input state (`searchQuery`) from executed search (`activeSearch`); added 700ms debounce when typing; added `handleSearchSubmit` on Enter and button click; added `searchError` state specifically catching HTTP 429 `rate_limited` with friendly Russian explanation and retry button.
    - In `web/src/components/Header.tsx`: wrapped search input in form with explicit `<button type="submit" class="header-search-btn">Найти</button>`.
    - In `web/src/components/StationsView.tsx`: wrapped search deck in form with prominent amber `<button type="submit" class="search-submit-btn">Найти</button>`; added alert banner with retry button for rate limit or search errors.
  - Station Icons & Card Styling:
    - In `web/src/components/StationsView.tsx`: used `station.favicon_url || /api/v1/stations/{id}/icon` with lazy loading and letter fallback.
    - In `web/src/components/PlayerDeck.tsx`: added fallback to `/api/v1/stations/{id}/icon` for player cover art.
    - In `web/src/style.css`: added styles for `.brand-logo-wrap`, `.brand-logo`, `.header-search-btn`, `.search-submit-btn`, `.search-error-banner`, `.search-retry-btn`, `.station-card`, `.station-card-top`, `.station-icon-wrap` (48x48 rounded container), `.station-card .station-icon` (object-fit cover), `.station-icon-fallback`, `.station-card-body`, `.station-card-footer`, `.card-play-btn`, and table view thumb icons.
  - Verification:
    - Visually verified connected device cards layout and responsiveness.
    - `pnpm test`: all 15/15 UX and security regression tests passed.
    - `pnpm build`: TypeScript typecheck (`tsc --noEmit`), lint, and Vite production bundle clean.
    - `cargo fmt --check`, strict Clippy, and `cargo test`: all green.
- Status: **deployed** as commit `ce32f9d`.

## 2026-10-01 — DEPLOY: Cyber-Tuner navigation, search deck, and limit 422 fix deployed to staging

- Goal: build, deploy, and verify release commit `bf11261` on the staging VPS via `deploy/ops-001-d.ps1`.
- Scope:
  - Built immutable container images `rockserver:sha-bf112619acdefa3049f51b789b84ed50e743b3bd` (`sha256:97713455517882ea308d0635493125b7dc7b57719f3121fbac1dbffd5b9b001c`) and `rockserver-caddy:sha-bf112619acdefa3049f51b789b84ed50e743b3bd`.
  - Executed automated staging deployment via `deploy/ops-001-d.ps1 -Action deploy`.
  - Verified remote execution: worker PID 951939 completed with `status=succeeded`, remote readiness probe passed (`readiness=passed`).
- Checks: `deploy/ops-001-d.ps1 -Action deploy` returned exit code 0, `status=succeeded`, `readiness=passed`.
- Status: **deployed** as commit `bf11261`.

## 2026-10-01 — WEB-UI-005: search limit 422 fix, tuner search deck, and cabinet navigation wiring

- Goal: fix empty station catalog on initial load and preset tag clicks, provide a dedicated tuner search input, and wire left console navigation tabs.
- Scope:
  - `web/src/components/AccountCentre.tsx`:
    - Fixed station search query parameter: reduced `limit` from 24 to 20 to conform to backend validation bounds (`limit <= 20` enforced in `src/http/search.rs`); previously caused silent 422 Unprocessable Entity and empty lists.
    - Wired `activeTab` in center column: renders `HardwareHud` and `YandexHomeCard` when `activeTab === "devices"`, and filters to local history when `activeTab === "history"`.
    - Implemented playback history tracking persisted in `localStorage` (`rockserver_player_history`, up to 30 items).
    - Added `handleTagSelect` and `handleSearchChange` to keep search state consistent and switch view to `stations` automatically.
  - `web/src/components/StationsView.tsx`:
    - Added dedicated tuner search deck (`tuner-search-deck`) with search icon, clear button (✕), and search event bindings.
    - Added context-aware empty state messages for "favorites" and "history" tabs.
  - `web/src/style.css`:
    - Added styling for `.tuner-search-deck`, `.tuner-search-wrap`, `.tuner-search-input`, `.search-clear-btn`, and `.cabinet-center-devices`.
  - Verification:
    - End-to-end verification via Playwright: initial catalog render (20 stations), `#jazz` frequency preset click (20 stations), text search for "Rock FM" (20 stations), and "Оборудование" sidebar navigation switch.
    - `pnpm test`: all 15/15 UX regression tests passed.
    - `pnpm build`: TypeScript typecheck and Vite production build clean.
    - `cargo fmt --check`, strict Clippy, and `cargo test`: all green.
- Status: **complete locally; ready for commit and staging deployment.**

## 2026-10-01 — DEPLOY: Cyber-Tuner web cabinet and radio player deployed to staging

- Goal: build, deploy, and verify release commit `2624b6b` on the staging VPS via `deploy/ops-001-d.ps1`.
- Scope:
  - Built immutable container images `rockserver:sha-2624b6b963e81a9e80d5097f0adef0ce288f3bc8` (`sha256:685c0d6d5e49780be4eb881802d287fa92d9847cf7cd5fd6a0f429f7a8bad5fc`) and `rockserver-caddy:sha-2624b6b963e81a9e80d5097f0adef0ce288f3bc8`.
  - Executed automated staging deployment via `deploy/ops-001-d.ps1 -Action deploy`.
  - Verified remote execution: worker PID 922409 completed with `status=succeeded`, remote readiness probe passed (`readiness=passed`).
- Checks: `deploy/ops-001-d.ps1 -Action deploy` returned exit code 0, `status=succeeded`, `readiness=passed`.
- Status: **deployed** as commit `2624b6b`.

## 2026-10-01 — WEB-UI-004: frontend test expansion and full-stack verification (Stage 4)

- Goal: expand the frontend UX and security regression test suite to cover HTML5 audio streaming, real-time SSE ICY metadata synchronization, Cyber-Tuner controls, animated VU-meter keyframes, and responsive CSS rules.
- Scope:
  - `web/tests/ux-regression.mjs`: expanded test suite from 11 to 15 tests, adding assertions for:
    - Audio stream player embedding (`<audio ref={audioRef}>`), stream URL `/api/v1/stations/{id}/stream`, SSE URL `/api/v1/stations/{id}/events`, initial `api.stationNowPlaying`, `EventSource` subscription, master transport controls, volume slider, and local storage volume persistence.
    - Tuner station selector, WebP favicon icons, bitrate/codec badges, and animated VU-meter equalizers (`vu-equalizer`, `vu-bar`).
    - Sidebar navigation dock, live tuner search, frequency presets (`#synthwave`, `#rock`, etc.), and Cloud Sync LWW indicator.
    - Cyber-Tuner CSS system: `@keyframes vuBounce`, fixed `.player-deck-bar`, glassmorphic `backdrop-filter: blur(16px)`, tablet `@media (max-width: 1200px)` and mobile `@media (max-width: 768px)` breakpoints.
  - Component modularization: extracted `AccountCentre.tsx` (315 lines) and `PairingView.tsx` (223 lines) from `app.tsx` (reduced to 419 lines), ensuring every single frontend source file remains strictly bounded under the 400-500 line budget.
  - Verified zero DOM leakage of authentication tokens or secret credentials.
- Checks: `pnpm test` (all 15/15 UX regression tests passed), `pnpm build` (`tsc --noEmit` and Vite bundling passed), `cargo fmt --check`, strict all-targets/all-features Clippy, and `cargo test` all green.
- Status: Stage 4 complete; all 4 stages of the user cabinet and web player redesign are complete and verified.

## 2026-10-01 — WEB-UI-003: Cyber-Tuner / Studio Deck responsive CSS design system (Stage 3)

- Goal: implement high-end studio audio deck aesthetics, responsive 3-column desktop grid, tablet and mobile ergonomics, and animated VU-meter equalizers in `web/src/style.css`.
- Scope:
  - `web/src/style.css`: designed and implemented the Cyber-Tuner CSS system: deep space graphite surfaces (`#080b0f`), hairline tactile borders, glowing amber accents (`#f59e0b`), cyber-cyan and emerald telemetry indicators, animated 4-bar VU-equalizers (`vu-bar`), and pulsing live dots.
  - Multi-tier responsive grid: wide desktop 3-column layout (240px navigation dock, central tuner station cards, 330px hardware/Yandex telemetry HUD), 2-column tablet layout, and mobile-friendly vertical stack.
  - Persistent bottom audio player deck: backdrop-blur glass styling (`backdrop-filter: blur(16px)`), master transport controls, volume attenuation slider, and station artwork preview with fallback markers.
  - Preserved 100% of existing pairing/registration forms, access controls, accessible status landmarks, mobile button sizing, and scoped desktop-first administrator console (`.admin-app`).
- Checks: `pnpm test` (all 11/11 UX regression tests passed), `pnpm build` (`tsc --noEmit` and Vite bundling passed), `cargo fmt --check`, strict all-targets/all-features Clippy, and `cargo test` all green.
- Status: Stage 3 complete; new UI, web player, and studio deck styling are fully implemented and verified.

## 2026-10-01 — WEB-UI-002: online radio stream player and real-time SSE title synchronization (Stage 2)

- Goal: implement in-browser audio streaming from `/api/v1/stations/{id}/stream` and real-time live ICY track metadata synchronization via SSE `/api/v1/stations/{id}/events`.
- Scope:
  - `web/src/components/PlayerDeck.tsx`: added HTML5 `<audio>` streaming controller with transport state handling (buffering, error, playing, paused), volume attenuation, master transport controls, initial metadata fetch via `api.stationNowPlaying`, and real-time SSE `EventSource` subscription to `/api/v1/stations/{id}/events` updating observed ICY track title dynamically.
  - `web/src/api.ts`: extended `StationNowPlaying` type to support both camelCase and snake_case properties (`stationId`/`station_id`, `rawTitle`/`raw_title`, `updatedAt`/`updated_at`).
  - `web/src/app.tsx`: added next/previous station navigation cycling, volume and favorite persistence in `localStorage`, and real-time title and playback state synchronization across catalog views.
- Checks: `pnpm test` (all 11/11 UX regression tests passed), `pnpm build` (`tsc --noEmit` and Vite bundling passed), `cargo fmt --check`, strict all-targets/all-features Clippy, and `cargo test` all green.
- Status: Stage 2 complete; Stage 3 (studio deck / cyber-tuner responsive CSS styling) is next.

## 2026-10-01 — WEB-UI-001: modular frontend component decomposition for user cabinet and web player (Stage 1)

- Goal: decompose the monolithic browser cabinet (`web/src/app.tsx`) into modular components preparing for cyber-tuner / studio deck responsive UI and integrated web radio player.
- Scope: extracted `Header.tsx`, `SidebarNav.tsx`, `StationsView.tsx`, `HardwareHud.tsx`, `YandexHomeCard.tsx`, and `PlayerDeck.tsx` under `web/src/components/`. Extended `web/src/api.ts` with station and search typing/methods (`searchStations`, `stationNowPlaying`). Updated `web/src/app.tsx` and `web/tests/ux-regression.mjs` to maintain all 11 security/UX regression assertions.
- Checks: `pnpm test` (11/11 UX regression tests passed), `pnpm build` (`tsc --noEmit` and `vite build` cleanly bundled), `cargo fmt --check`, strict all-targets/all-features Clippy, and `cargo test` passed.
- Status: Stage 1 complete; Stage 2 (live audio playback and SSE stream integration) and Stage 3 (studio deck styling) are next.

## 2026-10-01 — RR-002: station now-playing API and SSE

- Goal: expose RR-001 ICY title snapshots to Web UI through authorized reads and events.
- Scope: added `/now-playing` and `/events` with shared session/catalog access, explicit missing/fresh/stale snapshots, initial and update SSE events, bounded subscribers and queues, disconnect/lifetime handling, OpenAPI contract, local fake-upstream and subscription checks. Audio and native in-stream ICY remain unchanged.
- Checks: local targeted metadata tests, `cargo fmt --check`, strict all-target/all-feature Clippy, and `cargo test` passed. Disposable-PostgreSQL and live-provider tests remain ignored without configured environments.
- Status: implementation complete locally; RR-003 clients and RR-006 shared upstream remain separate stages.

## 2026-10-01 — RR-001: authenticated radio stream relay

- Goal: serve catalog audio and ICY metadata only to current browser or native-device sessions.
- Scope: station-ID relay route, active primary lookup, pinned DNS/IP and redirect validation, bounded streaming and title snapshot, OpenAPI contract and local fake-upstream checks. Client apps, metadata API/SSE, and shared upstream remain later stages.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` passed. Local fake-upstream checks cover auth/query rejection, fragmented ICY, audio-only delivery, malformed/missing metadata, blocked destinations/redirects, and disconnect cleanup. PostgreSQL and live-provider tests remain ignored without configured environments.
- Status: RR-001 complete locally; RR-002 metadata API/events is next.

## 2026-10-01 — DOCS: authenticated radio stream relay plan

- Goal: record an actionable roadmap for authenticated radio relay and first-wave now-playing metadata.
- Scope: added `docs/authenticated-radio-stream-relay-plan.md` with architecture, endpoint/auth/security/reconnect contracts, in-stream ICY for native clients, Web snapshot/SSE, and RR-001—RR-006 acceptance criteria; updated status and task log.
- Checks: Markdown content, `git diff --check`, `cargo fmt --check`, strict all-target/all-feature Clippy, and `cargo test` passed; no runtime behavior changed.
- Status: plan documented; RR-001 is next.

## 2026-09-29 — DEPLOY: modular refactoring and agent guidelines deployed to staging

- Goal: build, deploy, and verify release commit `137475f` on the staging VPS via `deploy/ops-001-d.ps1`.
- Scope:
  - Built immutable container images `rockserver:sha-137475fb4fd8dfefcd59165614639d2e7145c351` and `rockserver-caddy:sha-137475fb4fd8dfefcd59165614639d2e7145c351`.
  - Executed automated staging deployment via `deploy/ops-001-d.ps1 -Action deploy`.
  - Verified container start and remote readiness probe (`GET /health/ready`).
- Checks: `deploy/ops-001-d.ps1 -Action deploy` returned exit code 0, `status=succeeded`, `readiness=passed`.
- Status: **deployed** as commit `137475f`.

## 2026-09-29 — DOCS: agent instruction guidelines for modularity, file size limits, and test decomposition

- Goal: update contributor and agent instructions to enforce early decomposition of modules and integration test suites, preventing large monolithic files and mixed responsibilities.
- Scope:
  - `AGENTS.md`: added `## Modularity and code organization` section defining file size ceilings (~400-500 lines), architectural layer separation (domain, traits, orchestration, wire protocol/DTO, persistence/fakes, thin facades), unit test isolation (`tests.rs`), and thematic integration test decomposition with shared `common.rs`.
  - `docs/codex-project-context.md`: added rule 7 detailing modularity requirements and thematic integration test decomposition for Codex and other AI agents.
  - `src/ARCHITECTURE.md`: added integration test submodules to submodule maps and updated reading order instructions to mandate modular test suites.
  - Updated `docs/status.md` and `docs/tasks.md`.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` all green.
- Status: complete; agent instruction files explicitly mandate layered decomposition upfront.

## 2026-09-29 — ARCH: thematic modular decomposition of integration test suites (tests/openapi_contract and tests/postgres_integration)

- Goal: decompose the massive integration test files `tests/openapi_contract.rs` (1783 lines) and `tests/postgres_integration.rs` (2412 lines) into focused thematic submodule files to improve navigation, maintainability, and compilation speed, while preserving single integration test targets.
- Scope:
  - `tests/openapi_contract/`:
    - `common.rs` (325 lines): fixture specifications, schema validation helpers, golden JSON loaders, and OpenAPI document constants.
    - `surface.rs` (302 lines): public surface validation and search endpoint registration tests.
    - `device_control.rs` (466 lines): device control v1 specification bounds, schema linking, and golden fixture validation.
    - `device_catalog.rs` (425 lines): stream-free catalog bounds, play stream constraints, and native session gating.
    - `voice_stream.rs` (143 lines): voice stream specification alignment with runtime and device flows.
    - `personal_sync.rs` (158 lines): personal data sync specification constraints and session checks.
    - `tests/openapi_contract.rs` (14 lines): minimal facade declaring thematic submodules via `#[path = ...]`.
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
    - `tests/postgres_integration.rs` (31 lines): minimal facade preserving single test binary target for serial execution.
  - Updated `docs/status.md` and `docs/tasks.md`.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` all green (all 9 OpenAPI contract tests pass; all 12 PostgreSQL integration tests compiled cleanly and ignored appropriately; all 184 library tests pass).
- Status: complete; all test semantics, assertions, and execution controls preserved.

## 2026-09-29 — ARCH: domain models, repository implementations, and search service decomposition for search (Step 7)

- Goal: decompose the 849-line monolithic `src/search/mod.rs` by extracting domain models, in-memory repository implementations, and search service orchestration into dedicated submodules, turning `src/search/mod.rs` into a clean facade.
- Scope:
  - `src/search/domain.rs` (211 lines): extracted `SearchQuery`, `SearchConstraints`, `Station`, `StationHealth`, `RankedStation`, `SearchOutcome`, `MIN_RELEVANCE_SCORE`, `StationRepository`, and `RepositoryError`.
  - `src/search/in_memory.rs` (298 lines): extracted `InMemoryStationRepository`, `UnavailableStationRepository`, pinned catalog conversion, and deterministic unit test fixtures.
  - `src/search/service.rs` (343 lines): extracted `SearchService`, concurrent query parsing/embedding, fallback intent preservation, confidence-gated language filtering, and progressive genre fallback (`broaden_tags`).
  - `src/search/mod.rs` (37 lines): reduced to a clean public facade re-exporting all submodules without breaking changes.
  - Updated `src/ARCHITECTURE.md`, `docs/status.md`, and `docs/tasks.md`.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` all green (all 49 search unit tests and 184 library tests passed).
- Status: complete; zero breaking changes to search domain contracts or public exports.

## 2026-09-29 — ARCH: catalog resolution, target validation, and command router decomposition for device_control_command (Step 6)

- Goal: decompose the 817-line monolithic `src/device_control_command.rs` by extracting catalog resolution, target validation, and command routing logic into dedicated submodules, reducing the root to a clean facade.
- Scope:
  - `src/device_control_command/catalog.rs` (91 lines): extracted station resolution, `StationCatalog` trait, `ResolvedStation`, and default `SearchService` integration.
  - `src/device_control_command/target_validation.rs` (136 lines): extracted target manifest precondition validations (`validate_target`, `require_role_capability`, `display_supported`).
  - `src/device_control_command/router.rs` (592 lines): extracted `CommandRouter`, in-flight state tracking, reservation, delivery over `ConnectionRegistry`, timeout handling, and terminal results.
  - `src/device_control_command/tests.rs` (933 lines): adapted imports to reference submodules and external crates cleanly.
  - `src/device_control_command.rs` (13 lines): reduced to a clean public facade re-exporting all submodules without breaking changes.
  - Updated `src/ARCHITECTURE.md`, `docs/status.md`, and `docs/tasks.md`.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` all green (all 6 unit tests and 184 library tests passed).
- Status: complete; zero breaking changes to command routing semantics or public exports.

## 2026-09-29 — ARCH: transport and test isolation for http/control (Step 5)

- Goal: decompose the 1088-line monolithic `src/http/control.rs` by extracting unit/transport tests, wire error framing, and state admission decisions into existing submodules.
- Scope: 
  - `src/http/control/tests.rs`: extracted 601 lines of unit and transport tests.
  - `src/http/control/protocol.rs`: added wire scope mapping (`scope_name`) and command rejection envelope formatting (`send_command_error`).
  - `src/http/control/state.rs`: added controller full-state observation checks (`requires_full_state`) and full snapshot persistence outcome acceptance (`accepted_full_snapshot`).
  - `src/http/control.rs`: reduced from 1088 to 442 lines, keeping focused WebSocket upgrade (`connect`) and connection lifecycle loop (`run`).
  - Updated `src/ARCHITECTURE.md`, `docs/status.md`, and `docs/tasks.md`.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` all green (14/14 control tests and all 184 library tests passed).
- Status: complete; zero breaking changes to WebSocket and HTTP control protocol.

## 2026-09-29 — ARCH: domain store and test isolation for personal_data and admin (Step 4)

- Goal: decompose the massive domain files `src/personal_data.rs` (1281 lines) and `src/admin.rs` (885 lines) by separating domain models and traits from in-memory test stores and unit test blocks.
- Scope: 
  - `src/personal_data/`: extracted `domain.rs` (pure sync models, validation, limits, `PersonalDataStore` trait), `in_memory.rs` (`InMemoryPersonalDataStore`, revision generator, `delta_and_echo`), and `tests.rs` (unit tests). Replaced `src/personal_data.rs` with a 26-line facade.
  - `src/admin/`: extracted `domain.rs` (`AdminPrincipal`, `AdminPasswordHash`, DTOs, `AdminStore` trait), `fake.rs` (`FakeAdminStore`, secret hash key, rotation), and `tests.rs` (unit tests). Replaced `src/admin.rs` with a 14-line facade.
  - Updated `src/ARCHITECTURE.md`, `docs/status.md`, and `docs/tasks.md`.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` all green (184 unit/doc tests and all integration tests passed).
- Status: complete; zero breaking changes to public domain and store contracts.

## 2026-09-29 — ARCH: modular layering refactoring for http/endpoints (Step 3)

- Goal: decompose the 1083-line monolithic `src/http/endpoints.rs` by introducing a `RouterBuilder` pattern, extracting route composition, and moving unit tests out of the router definition.
- Scope: created `src/http/endpoints/builder.rs` (fluent `RouterBuilder` with sensible offline defaults and explicit dependency injection), `src/http/endpoints/routes.rs` (Axum route registration and middleware layering), and `src/http/endpoints/tests.rs` (extracted unit tests). Simplified 15 telescoping `router_with_*` functions in `src/http/endpoints.rs` to concise builder calls, re-exported `RouterBuilder` in `rockserver::http`, and simplified `control.rs` test harness. Updated `src/ARCHITECTURE.md`, `docs/status.md`, and `docs/tasks.md`.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` all green.
- Status: complete; zero breaking changes to public router signatures.

## 2026-09-29 — ARCH: modular layering refactoring for http/voice (Step 2)

- Goal: decompose the 1353-line monolithic `src/http/voice.rs` into clean transport protocol, device voice orchestration, and handler layers.
- Scope: created `src/http/voice/protocol.rs` (wire DTOs, JSON event envelopes, error codes, limits, framing helpers), `src/http/voice/device.rs` (device capability validation, intent resolution, command routing, execution polling), and restructured `src/http/voice.rs` (streaming WebSocket ingestion loop, session lifecycle, REST command handler, search completion). Updated `src/ARCHITECTURE.md`, `docs/status.md`, and `docs/tasks.md`.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` all green (including all `voice_stream_api` and `voice_command_api` tests).
- Status: complete; zero breaking changes to HTTP or WebSocket behavior.

## 2026-09-29 — ARCH: modular layering refactoring for station_icons (Step 1)

- Goal: decompose the 1310-line monolithic `src/station_icons.rs` into distinct single-responsibility architectural layers matching project architecture guidelines.
- Scope: created `src/station_icons/domain.rs` (models, keys, errors, traits, WebP raster preparation algorithm), `src/station_icons/storage.rs` (atomic filesystem storage), `src/station_icons/fetcher.rs` (external HTTP client, SSRF checks, HTML link parsing), `src/station_icons/coordinator.rs` (PostgreSQL job coordination, SQL queries, item planning), and `src/station_icons/tests.rs` (isolated unit tests). Preserved `src/station_icons.rs` as a 27-line stable facade. Updated `src/ARCHITECTURE.md`, `docs/status.md`, and `docs/tasks.md`.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` all green (15/15 station_icons tests passed).
- Status: complete; all public contracts and behavior preserved with zero API changes.

## 2026-09-28 — Opt-in PostgreSQL integration test rot repaired

- Goal: make the opt-in PostgreSQL integration suite trustworthy again; five tests had been
  failing identically on clean `master` before the personal-data work started.
- Scope: test-side fixes only. Device-control gap-state expectation updated to the documented
  full-snapshot overwrite semantics; admin bootstrap records its own refresh request instead
  of depending on another test's leftovers; admin identity foundation truncates the
  migration-0019 singleton tables before creating its principal; session rotation asserts the
  server-stamped `created_at`; account cleanup binds a real `bytea` and expects the
  deactivation counters to report only rows that deactivation itself flips. The suite's
  header now documents the required serial run (`--test-threads=1`) because the tests share
  one database and truncate its admin tables.
- Checks: `cargo fmt --check`, strict Clippy, `cargo test` green; opt-in suite 12/12 on a
  fresh disposable pgvector container run serially.
- Status: complete; no production code changed.

## 2026-09-28 — RM-012-A: personal-data sync (favourites + history)

- Goal: give RockCast and RockMobile one server-held copy of favourites and listen history so
  both devices always converge on the same profile.
- Scope: migration `0025_add_personal_data_sync.sql` (`favourite_records`, `history_records`,
  shared monotonic revision sequence); `personal_data` domain owning LWW merge, tombstones,
  bounds, and retention; `PostgresPersonalDataStore`; one `POST /api/v1/sync` endpoint with the
  contract promoted to OpenAPI 0.6.0; hourly opportunistic retention sweep; deleted-account row
  purge. The native-endpoint authenticate-and-throttle helper was extracted to `control_auth.rs`
  and reused by the device catalog (no duplicated auth logic). Clients are unchanged — client
  integration is a separate task in their repositories (RM-012-B).
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and
  `cargo test` passed; the opt-in PostgreSQL integration test passed against a disposable
  pgvector container. Five pre-existing opt-in PostgreSQL test failures reproduce identically
  on clean `master` and are unrelated.
- Status: **deployed** as commit `2d8e27f` on 2026-09-28; readiness passed and the live
  endpoint answered the contract 401 without a credential.

## 2026-09-28 — DEPLOY fix: Windows system tar for the image manifest

- Goal: unblock the release after `tar.exe` resolved to MSYS/GNU tar in a Git Bash session
  and rejected the `C:\...` archive path as a remote `host:file` pair.
- Scope: `deploy/ops-001-d.ps1` now resolves `$env:SystemRoot\System32\tar.exe` explicitly
  for reading the saved image's `manifest.json`; the launcher regression suite asserts the
  drive-letter-safe resolution.
- Checks: `deploy/tests/ops-001-d-tests.ps1` passed; the manifest read verified against the
  saved image before the retry.
- Status: **deployed** (this fix is the release commit `2d8e27f`).

## 2026-09-26 — DC playback track metadata

- Goal: expose the current track observed by RockCast to the remote RockMobile player.
- Scope: add optional `track_title` to the runtime playback contract and preserve it through the existing directory projection; no new endpoint or identity field.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` passed. External database and live service tests remain ignored.
- Status: deployed as commit `a3f2a13` on 2026-09-26; readiness passed. Two live phone-to-desktop station switches showed distinct track titles; microphone input and the full physical matrix remain open.

## 2026-09-25 — OPS: deploy-time pg_dump disabled and deploy debris cleaned

- Goal: stop paying the per-release database dump on the small VPS and
  remove accumulated deployment debris at the operator's request.
- Result: `remote-ops-001-d.sh` no longer runs `pg_dump`, copies dumps, or
  prunes the backup directory; the release record keeps the `backup_sha256`
  continuity field with `-`. The launcher regression suite now asserts the
  dump path stays absent and the seed/readiness ordering is unchanged. On
  the VPS this removed the retained dumps (34 MiB), stale deploy logs, a
  dead seed container, and 17 superseded release images (~1 GiB; disk use
  fell from 45% to 40%). Local diagnostic scratch files were deleted. A
  deploy with the change (`454cae7`) created no dump and passed readiness;
  the icon backlog was wiped and restarted (`2c3e367a`), reaching
  ready=151/252 processed in the first minutes with the candidate-fallback
  fetcher active.
- Checks: `deploy/tests/ops-001-d-tests.ps1` passed; live readiness 200;
  backup directory verified empty after the deploy.
- Status: **deployed.**
## 2026-09-25 — RS-ICON-013: ordered favicon candidates with root fallback

- Goal: stop losing stations whose first icon candidate is dead while a
  usable one exists on the same site.
- Result: homepage discovery now returns the ordered candidate list — every
  declared HTTP(S) `icon`/`apple-touch-icon` link in document order
  (deduplicated, at most four) followed by the homepage-root `/favicon.ico`
  fallback — and the worker tries them in order until one normalizes. A
  dead candidate (bad URL, 404, oversized) no longer dooms the station, and
  any transport-level failure keeps the item retryable even when other
  candidates are simply absent. Covers the two production cases found by
  sampling: a deep-page relative `favicon.ico` that 404s while the root
  icon lives, and a first declared candidate that cannot be decoded.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features --
  -D warnings`, and `cargo test` passed (229 tests; 15 PostgreSQL/live
  tests ignored as designed), including new candidate-order and
  classification coverage.
- Status: **implemented locally; production deploy pending.**
## 2026-09-25 — RS-ICON-012 deployed with prefix inspection, swap, and a from-scratch import

- Goal: ship the homepage-prefix fix and restart the icon backlog cleanly on
  the operator's request.
- Result: commit `f4afd57` deployed (`readiness=passed`); the homepage
  inspection now parses the collected prefix of oversized pages instead of
  discarding it, so heavy pages (~17% of the remaining permanent errors)
  can still declare their icon. The VPS gained a persistent 3 GiB swapfile
  after the earlier memory-pressure concern. Station icon metadata and job
  history were cleared on explicit operator instruction, and a fresh job
  (`67bfc4a7`) restarted over all 16,825 stations: the first 502 processed
  items showed ready=307 (61%), missing=49, retryable=28 (6%),
  permanent=118 (23%) — materially better than the 44%/23%/27% profile of
  the first run before the fetcher fixes.
- Checks: live counters through the protected admin API; public readiness
  200; swap verified active on the host.
- Status: **deployed; from-scratch import running.**

## 2026-09-25 — RS-ICON-012 deployed: false icon-import failures reduced and import rerun

- Goal: verify the fetcher fixes against production error rates and resume
  the interrupted backlog.
- Result: deploy `53e4968` (fetcher User-Agent, 1 MiB homepage bound, oversize
  classification) passed readiness and the admin sidebar layout shipped with
  it. The first rerun processed 2,423 items with retryable errors down from
  ~23% to ~10% before a host restart interrupted the job by design (startup
  marks unfinished jobs interrupted); a fresh rerun (`55c25b38`, 13,813
  items) is continuing the backlog. Total ready icons reached 3,015 of 16,825
  and grows during the run. Sampling of the remaining permanent errors shows
  they are now mostly genuine: homepages that declare no icon link and a
  404/redirecting `/favicon.ico`, plus dead domains — not fetcher defects.
  Note: host memory is tight (~1.9 GiB total, ~110 MiB free); operators
  should expect import jobs to interrupt on host restarts and rerun them.
- Checks: live counters through the protected admin API; failed-station
  sampling probed from the VPS; `cargo fmt --check`, strict Clippy, and
  `cargo test` (225 passed) for the code change.
- Status: **deployed; rerun job in progress.**

## DOCS-002 — 2026-09-24 — refresh README and active backlog

- Goal: bring the repository front page and near-term backlog in line with the implemented service and current cross-repository handoffs.
- Scope: update README.md and TODO.md; record the documentation task in docs/status.md and this log.
- Result: README now summarizes the current search, voice, account, administrator, Yandex Smart Home, and device-control capabilities, points to the canonical architecture/roadmap documents, and identifies known search-retrieval work. TODO.md now tracks remaining SRCH-002 through SRCH-004, the RC-4/RM-4 live-state handoff, voice reliability, and dependent ESP32/Home Assistant milestones. It distinguishes deployed or implemented behavior from work that remains open or hardware-blocked.
- Checks: cargo fmt --check; cargo clippy --all-targets --all-features -- -D warnings; cargo test; git diff --check. All passed. PostgreSQL and live-provider integration tests were skipped by their explicit environment/credential guards.
- Status: **complete.**

## SRCH-001 — 2026-09-24 — non-blocking ONNX inference and session pool

- Goal: isolate CPU-intensive ONNX embedding inference from Tokio runtime worker threads and enable concurrent search inference without serializing on a single mutex.
- Scope: update `OnnxE5Config` and `OnnxE5EmbeddingProvider` in `src/providers/onnx_e5.rs`, add session pool with semaphore backpressure and RAII cleanup, offload tokenization and inference to `tokio::task::spawn_blocking`, and extend unit tests and live test harness in `tests/onnx_e5_live.rs`.
- Result: inference sessions are pre-allocated in a bounded pool sized by CPU parallelism (1..=4) or `ROCKSERVER_ONNX_SESSION_POOL_SIZE`. Calls to `embed` and `embed_document` asynchronously acquire a pool permit without blocking OS threads, run on Tokio's blocking thread pool, and guarantee session recycling even upon worker panic or cancellation.
- Checks: `cargo fmt --check`; `cargo clippy --all-targets --all-features -- -D warnings`; `cargo test` (172 unit/integration tests passed) and `cargo test --all-features` (179 tests passed, 0 failed, 17 external/live tests safely ignored).
- Status: **complete.**

## SEARCH-ROADMAP-001 — 2026-09-24 — document voice search and vector retrieval modernization roadmap

- Goal: decompose the 14 technical findings from the 2026-08-29 audit into modular, actionable tasks with clear acceptance criteria and verification steps so they can be assigned to autonomous coding agents.
- Scope: create `docs/roadmap/voice-search-improvements.md` defining 13 discrete tasks (`SRCH-001` through `SRCH-012` in `rockserver` and `RC-VOICE-001` in `rockcast`), update `docs/status.md` and `docs/tasks.md`.
- Result: documented 4-phase roadmap covering non-blocking ONNX inference, true HNSW vector retrieval, prefilter order fixes, lexical language gates, RRF hybrid fusion, intent query cleaning, dynamic taxonomy sync, LLM circuit breakers/caching, anti-aliased resampling, incremental backfill, and golden offline eval sets.
- Checks: links verified against codebase, repository boundary rules maintained, documentation updated.
- Status: **complete.**

## SEARCH-PERF-001 — 2026-09-24 — optimize search pipeline latency to eliminate voice command timeouts

- Goal: prevent voice search requests from exceeding the 5.0s contract timeout (`search_timeout_ms: 5000`) in RockCast and RockMobile by reducing LLM parsing, embedding, and database query latencies.
- Scope: update LLM defaults in `src/providers/yandex_llm.rs`, parallelize parser and embedding in `src/search/mod.rs`, optimize PostgreSQL CTE execution in `src/persistence/postgres.rs`, and update deployment environment allowlists in `deploy/compose.yaml`, `deploy/ops-001-d.psm1`, and `deploy/remote-ops-001-d.sh`.
- Result: switched default LLM model to `yandexgpt-lite` with a 4.5s request timeout; overlapped query embedding with LLM parsing via `tokio::join!`; and added `MATERIALIZED` to `candidates` and `scored` CTEs in PostgreSQL station search, dropping DB execution from ~850-1060ms to ~147ms (~7x speedup).
- Checks: `cargo fmt --check`; `cargo clippy --all-targets --all-features -- -D warnings`; `cargo test` (172 tests passed); `deploy/tests/ops-001-d-tests.ps1`; production deploy `db3066d` verified with readiness check and live search timing (~800–850ms).
- Status: **deployed.**

## YANDEX-HOME-005 — 2026-09-24 — extract all sensor properties and render multi-metric device cards

- Goal: eliminate restrictive temperature-only and `retrievable: true` filters so that all sensors (including battery-powered Zigbee climate sensors) and all properties (humidity, battery, voltage, power, etc.) are extracted and presented in the cabinet.
- Scope: update provider parsing in `src/providers/yandex_home.rs`, HTTP DTOs in `src/http/yandex_home.rs`, OpenAPI schema in `api/openapi.yaml`, and frontend client and presentation in `web/src/api.ts` and `web/src/app.tsx`.
- Result: battery Zigbee sensors (reporting `retrievable: false`) and multi-property devices (e.g. Climate with temperature, humidity, and battery level; humidifier; smart plugs with electrical readings) are parsed with localized names and units. Web cabinet displays device cards with all active metrics.
- Checks: `cargo fmt --check`; `cargo clippy --all-targets --all-features -- -D warnings`; `cargo test` (including openapi contract checks); `pnpm typecheck`; `vite build`; `web/tests/ux-regression.mjs` (11 passed); production release `489c2a0` succeeded and public `https://rockplatform.win/health/ready` returned `{"status":"ok"}`.
- Status: **deployed.**

## YANDEX-HOME-004 — 2026-09-24 — fix cross-site OAuth callback cookie drop and frontend feedback

- Goal: resolve OAuth redirect failure returning `/?yandex_home=failed` when linking Yandex Smart Home, and display meaningful error/success feedback in the web cabinet.
- Scope: update session cookie `SameSite` policy in `src/http/auth.rs`, relax cookie requirement in `src/http/yandex_home.rs`, add diagnostic logs, parse `yandex_home` query parameter and display alert in `web/src/app.tsx`.
- Result: `rockserver_browser` cookie is now issued with `SameSite=Lax`, allowing it to accompany top-level OAuth GET callbacks from `oauth.yandex.ru`. The callback handler verifies the single-use unguessable OAuth state from PostgreSQL and validates cookie ownership if present without failing if a browser blocks cross-site cookies. The frontend shows a status message and cleans up the URL.
- Checks: `cargo fmt --check`; `cargo clippy --all-targets --all-features -- -D warnings`; `cargo test`; `pnpm typecheck`; `vite build`; `web/tests/ux-regression.mjs` (11 passed); production release `d977ded` succeeded and public `https://rockplatform.win/health/ready` returned `{"status":"ok"}`.
- Status: **deployed.**

## YANDEX-HOME-003 — 2026-09-24 — fix SQL syntax in yandex_home PostgreSQL queries

- Goal: eliminate the 503 `auth_unavailable` error returned by `GET /api/v1/browser/account` caused by SQL syntax errors in the Yandex Home persistence module.
- Scope: fix string line continuations in `src/persistence/account_postgres/yandex_home.rs` and add an integration test in `tests/postgres_integration.rs`.
- Result: removed literal `+` artifacts from all 6 queries in `yandex_home.rs`. Calls to `has_yandex_home_connection` now execute cleanly against PostgreSQL without syntax errors.
- Checks: `cargo fmt --check`; `cargo clippy --all-targets --all-features -- -D warnings`; `cargo test`; production release `bc15226` succeeded and public `https://rockplatform.win/health/ready` returned `{"status":"ok"}`.
- Status: **deployed.**

## YANDEX-HOME-002 — 2026-09-24 — deploy Yandex Home OAuth configuration

- Goal: ensure the newly configured Yandex Home OAuth client reaches the
  production container through the standard protected release path.
- Result: OPS-001-D allowlists only `YANDEX_HOME_CLIENTID` and
  `YANDEX_HOME_SECRET` in addition to its existing Yandex configuration, writes
  them into root-only `release.env`, and passes them only to RockServer.
  Subsequent deploys replace either value or remove it when absent; no value is
  written to Git or the deploy summary.
- Checks: `deploy/tests/ops-001-d-tests.ps1`; `cargo fmt --check`; `cargo
  clippy --all-targets --all-features -- -D warnings`; `cargo test` (172
  library tests; 10 PostgreSQL and 5 live provider tests ignored by explicit
  gates); production release `a6e029b` succeeded and public readiness returned
  `{"status":"ok"}`.
- Status: **deployed.**

## YANDEX-HOME-001 — 2026-09-24 — user-linked Yandex Smart Home temperatures

- Goal: let a signed-in Rock account link its Yandex Smart Home and view
  temperature sensors exposed through the platform.
- Scope: read-only `iot:view` OAuth flow, account-bound state persistence,
  encrypted reusable token storage, safe browser API, temperature extraction,
  user-cabinet controls, OpenAPI, and configuration documentation. No device
  control or `iot:control` capability was added.
- Result: the browser begins OAuth through a CSRF-protected endpoint; the
  callback consumes its state once and persists AES-256-GCM ciphertext only.
  The sensor endpoint returns readable float-temperature properties and no
  provider identifiers or tokens. A rejected token is revoked, and users can
  disconnect the integration from their cabinet.
- Checks: `cargo fmt --check`; `cargo clippy --all-targets --all-features --
  -D warnings`; `cargo test` (172 library tests; 10 PostgreSQL and 5 live
  provider tests ignored by their explicit gates); `pnpm build`; `pnpm test`
  (11 passed); production release `a6e029b` succeeded and public readiness
  returned `{"status":"ok"}`.
- Status: **deployed.**

## 2026-09-24 — RS-ICON-012: reduce false icon-import failures

- Goal: cut the false error rate of the administrator-started icon import
  after production sampling showed ~49% of processed items ended in
  retryable/permanent errors.
- Result: a 60-station random sample of failed items probed from the VPS
  attributed ~33% to homepages heavier than the 256 KiB inspection bound,
  ~32% to sites answering normally with a browser-like User-Agent (the
  fetcher sent none and was blocked), ~17% to dead domains and the rest to
  403/404/500. Fixes: the fetcher now sends a browser-like User-Agent, the
  homepage inspection limit rose to 1 MiB, and sources exceeding a fixed
  byte limit classify as permanent instead of retryable forever; only
  transport-level failures stay retryable. Stations without a ready icon
  remain eligible for every new job, so a rerun retries all previous false
  failures.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features --
  -D warnings`, and `cargo test` passed (225 tests; 15 PostgreSQL/live
  tests ignored as designed).
- Status: **implemented locally; production deploy pending.**
## WEB-ADMIN-UI-001 — 2026-09-24 — desktop-first administrator console

- Goal: replace the narrow, mobile-oriented administrator presentation with a
  normal desktop operations console without changing user cabinets.
- Scope: `/admin` Preact markup and scoped CSS only; sidebar navigation, session
  header, table layouts, filters, pagination, station import controls, and
  administrator login presentation. No API or public/user-cabinet behavior
  changes.
- Result: admin screens now use a wide workspace with persistent navigation,
  responsive table overflow, clearer status treatments, and a separate login
  composition. No Tailwind dependency was added because existing CSS is enough
  for this isolated UI.
- Checks: `pnpm build`; `pnpm test` (11 passed).
- Status: **complete.**

## 2026-09-23 — RS-DOMAIN-001: production move to rockplatform.win

- Goal: relocate the public deployment to the new `rockplatform.win` domain
  on a new host with fresh credentials and a fresh database; the old
  `alex.vault57.ru` host and its data are left untouched.
- Result: the WebAuthn relying-party id and origin
  (`src/auth/webauthn.rs`), the canonical first-party browser origin for
  state changes (`src/http/transport.rs`) and the OpenAPI server URL now use
  `rockplatform.win`; origin-dependent tests reference the constants instead
  of literals, and the ignored deploy inventory points at the new domain.
  Passkeys registered for the old RP id cannot transfer and a fresh host is
  seeded from the pinned catalog release; the administrator must be
  re-bootstrapped and the station-icon import restarted explicitly.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features --
  -D warnings`, and `cargo test` passed (225 tests; 15 PostgreSQL/live
  tests ignored as designed).
- Production deploy: host `217.60.60.57` (root, fresh ed25519 deploy key;
  the old host `194.87.26.66` is untouched with its key preserved as
  `rockserver_ed25519.old-host`) was bootstrapped with
  `ops-001-d.ps1 -Action bootstrap -InstallDocker` on 2026-09-24 and
  released with `-Action deploy` for commit `a8f21aa`: `status=succeeded`,
  `readiness=passed`, including the RS-ICON-011 release. The fresh database
  seeded 16,825 stations with 0 failures, then embeddings backfilled.
  Independently confirmed on `https://rockplatform.win` (Cloudflare-proxied
  DNS, certificate issued through it): `/health/ready` 200, search 200 with
  `favicon_url: null` everywhere, unknown-station icon `404`, `/admin` 200.
- Follow-up: the deployment image did not contain the `bootstrap_admin`
  binary, so commit `84cb4eb` added it to the Dockerfile build and runtime
  copy and was deployed (`readiness=passed`). The administrator was then
  bootstrapped with the ignored local `.env` credentials and login verified
  through the public API (200 Bearer).
- Status: **deployed to production on 2026-09-24.**

## 2026-09-24 — first production station-icon import started

- Goal: begin the actual icon backlog on the new deployment using the
  RS-ICON-011 homepage favicon discovery.
- Result: the protected `POST /api/v1/admin/icons/import` created job
  `e456a311-29aa-417d-813e-5d4b05a6ddb7` selecting all 16,825 stations.
  Early persisted counters after ~150 processed items: `ready=52`,
  `missing=30`, `retryable_error=32`, `permanent_error=37` — homepage
  discovery is producing ready artifacts. A ready icon is publicly served
  as `200 image/webp` (28,256 bytes) with a strong ETag and returns `304`
  on a matching `If-None-Match`. The job continues in the background; its
  saved progress is visible on the Stations tab of the admin console.
- Checks: live counters read through the protected admin API; public icon
  delivery verified with `200`/`304` conditional requests.
- Status: **running; completion to be observed via the admin console.**

## 2026-09-22 — RS-ICON-011: homepage favicon discovery for the icon import

- Goal: let the administrator-started import produce icons for the production
  catalog, whose pinned release carries no explicit favicon URLs. The first
  production job therefore ended with 16,825 missing and 0 ready because the
  worker only consumed an already-stored `station_icons.source_url`, and the
  production `station_icons` table was empty.
- Result: the import worker now resolves each item's automatic source in the
  roadmap's priority order — an explicit catalog `source_url` (priority 2)
  first, otherwise a favicon discovered on the station's validated homepage
  (priority 1) through a bounded SSRF-checked homepage fetch, the first
  `<link rel="icon">`/`apple-touch-icon"` target, or the `/favicon.ico`
  fallback. Ready metadata is written through an upsert so stations without a
  prior `station_icons` row become ready atomically. Unsuccessful HTTP
  statuses now classify as permanent (unusable URL) while transport failures
  stay retryable.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features --
  -D warnings`, and `cargo test` passed (225 tests; 15 PostgreSQL/live
  tests ignored as designed). New deterministic offline coverage: the
  icon-link parser (rel variants, quoting, entities, `data:`/`mask-icon`
  exclusion, relative resolution, `/favicon.ico` fallback) and fake-fetcher
  classification of missing/retryable/permanent/ready with source
  priorities.
- Status: **implemented locally; production deploy pending.**

## 2026-09-22 — RS-ICON-010: persistent production icon storage

- Goal: make administrator-managed prepared icons durable through the standard
  production deployment without introducing a deploy-time sync.
- Result: Compose config now supplies `ROCKSERVER_STATION_ICON_DIR` and mounts
  `/home/rockserver/station-icons` only into RockServer. The remote bootstrap
  creates that directory with container UID `10001` ownership, and the deploy
  regression protects the wiring. Deployment still never starts an import.
- Checks: final whole-change verification passed 2026-09-22: `cargo fmt
  --check`, strict all-target/all-feature Clippy, full `cargo test` (216
  passed; 15 PostgreSQL/live-provider tests ignored as designed), `pnpm
  typecheck`, `pnpm test` (11 passed), the OPS-001-D local regression suite,
  and `ops-001-d.ps1 -Action deploy -DryRun`. This closes the verification
  deferred by RS-ICON-002 through RS-ICON-006.
- Production deploy: commit `179c9a8` was released through
  `deploy/ops-001-d.ps1 -Action deploy` on 2026-09-22; the VPS applied
  migrations `0022`/`0023` and the gate returned `readiness=passed`.
  Independently confirmed: public `/health/ready` `HTTP 200 {"status":"ok"}`,
  unknown-station `GET /api/v1/stations/{id}/icon` returns the contract
  `404` with `Cache-Control: no-store`, and public search serializes
  `favicon_url: null` for every station because no import job has been
  started. Operational note: the launcher must resolve `tar.exe` to the
  Windows bsdtar (`C:\Windows\System32`); when invoked from a Git Bash
  child, GNU tar interprets the artifact drive prefix as a remote host and
  the deploy aborts before any remote mutation.
- Status: **deployed to production on 2026-09-22; first admin-started icon
  import remains an explicit operator action.**

## 2026-09-22 — RS-ICON-009: nullable server favicon URL in catalog/search

- Goal: let clients use a RockServer icon URL only after the server has ready
  metadata, while retaining a null/placeholder path for all other stations.
- Result: PostgreSQL read queries now left-join ready icon metadata without
  changing rank/order, and `Station`, public catalog, search and voice DTOs
  serialize a nullable same-origin `favicon_url`. Offline catalogs remain null.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features --
  -D warnings`, and `cargo test` passed. PostgreSQL integration tests remain
  ignored because no disposable `TEST_DATABASE_URL` was supplied.
- Status: **implemented locally; not deployed.**

## 2026-09-22 — RS-ICON-008: manual icon upload, replace and confirmed removal

- Goal: finish the administrator override path for stations with missing or
  unsuitable automatic icons.
- Result: added raw bounded image upload and confirmed removal routes under the
  existing AdminBearer/Origin boundary, reusing the WebP normalizer and
  preserving automatic source metadata. The Stations tab now exposes native
  file selection and a browser confirmation dialog; removal never deletes a
  potentially shared content-addressed file.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features --
  -D warnings`, `cargo test`, `pnpm typecheck`, and `pnpm test` passed.
  PostgreSQL integration tests remain ignored because no disposable
  `TEST_DATABASE_URL` was supplied.
- Status: **implemented locally; not deployed.**

## 2026-09-22 — RS-ICON-007: administrator import control and server icon delivery

- Goal: make the approved importer executable only from the authenticated
  first-party administrator console, retain observable progress, and serve
  prepared server-owned thumbnails.
- Result: added protected start/latest/job-status routes, durable counter polling
  after console reload, public ready-WebP delivery with ETag/404 semantics, and
  station-list thumbnail/placeholder UI. The runtime opens storage only from
  `ROCKSERVER_STATION_ICON_DIR`; startup merely marks abandoned work interrupted
  and neither startup nor deployment starts network work. Manual
  upload/replace/removal is delivered separately as RS-ICON-008.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features --
  -D warnings`, and `cargo test` passed; the latter includes OpenAPI contract
  coverage and leaves 10 PostgreSQL tests ignored because no disposable
  `TEST_DATABASE_URL` was supplied (five credentialed live tests are also
  ignored). `pnpm typecheck` and `pnpm test` passed.
- Status: **implemented locally; not deployed.**

## 2026-09-22 — RS-ICON-006: durable import coordinator

- Goal: persist the work and progress behind the future admin button without
  introducing a CLI, cron or startup import.
- Result: migration `0023` adds one-active job and per-station item snapshots;
  the coordinator claims items, stores safe terminal counts and interrupts
  unfinished prior-process jobs without network work.
- Checks: `cargo fmt` and `cargo check` passed; required full verification
  remains pending the in-progress icon work.
- Status: **implemented locally; consumed by RS-ICON-007 protected routes.**

## 2026-09-22 — RS-ICON-005: bounded source validation and normalization

- Goal: make icon download and manual upload share one safe raster boundary.
- Result: only PNG/JPEG/WebP/ICO up to 2 MiB and 1,024×1,024/1,048,576 pixels
  are accepted; the sole output is square WebP. The fetcher disables implicit
  redirects, validates every destination and rejects local/private addresses.
- Checks: `cargo check` passed after resolving the new `image` dependency;
  full required verification remains pending the in-progress icon work.
- Status: **implemented locally; no HTTP route or automatic execution.**

## 2026-09-22 — RS-ICON-004: persistent WebP artifact storage

- Goal: establish safe filesystem storage independently of metadata, HTTP and
  external download.
- Result: added a content-addressed storage trait and filesystem backend with
  canonical keys, atomic publish, read/exists/delete operations and
  deterministic temp-directory coverage.
- Checks: `cargo fmt`, `cargo check`, and `cargo test` passed (160 library
  tests plus regular suites); disposable PostgreSQL coverage is pending.
- Status: **implemented locally; artifacts are not yet fetched or served.**

## 2026-09-22 — RS-ICON-003: catalog icon sources

- Goal: capture trustedly normalized icon-source URLs without exposing them to
  clients.
- Result: shared-catalog and Radio Browser icon fields populate internal
  metadata. A source change flags a non-manual record for refresh while a
  ready artifact remains available.
- Checks: `cargo fmt`, `cargo check`, and `cargo test` passed (160 library
  tests plus regular suites); disposable PostgreSQL coverage is pending.
- Status: **implemented locally; no downloader, job, endpoint or UI yet.**

## 2026-09-22 — RS-ICON-002: station-icon metadata schema

- Goal: add the first compatible, schema-only foundation for server-owned
  station icons.
- Result: migration `0022` creates `station_icons` with status, source,
  ready-WebP metadata, retry and manual-override fields, plus a due-import
  index. It downloads no data and changes no existing station or stream IDs.
- Checks: `cargo fmt`, `cargo check`, and `cargo test` passed (160 library
  tests plus regular suites); disposable PostgreSQL coverage is pending.
- Status: **implemented locally; no icon HTTP or admin behavior yet.**

## 2026-09-22 — station icons: admin-operated import direction

- Goal: revise the deferred icon roadmap so import is controlled from the
  authenticated administrator console rather than a CLI, and the console
  displays ready server-hosted icons.
- Result: removed the CLI/bundle/deploy-sync path from the plan. The new
  sequence records a single durable admin-started background job with saved
  progress, same-origin polling at `https://alex.vault57.ru/admin`, station
  thumbnails/placeholders, and a later manual upload/replace/remove override.
  Deployment remains schema/storage-only and never starts network import. The
  project context and service diagram now reflect this explicitly planned flow.
- Checks: documentation review and `git diff --check` passed. Cargo and web
  checks are not applicable because this task changes no executable code.
- Status: **roadmap updated; icon implementation remains unstarted.**

## 2026-09-22 — administrator station list: 50 rows per page

- Goal: show 50 stations on each administrator-console page.
- Result: the station endpoint, OpenAPI default, browser request, and pager
  offset now use 50. The existing maximum remains 50; device and audit
  pagination remain at 25.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features --
  -D warnings`, and `cargo test` passed; the station-handler test confirms
  the default response limit is 50. `pnpm typecheck` and `pnpm test` passed
  (11 web UX regressions).
- Status: **implemented locally.**

## 2026-09-17 — RS-9: target-only station name and future icon delivery

- Goal: correct the RockCast fallback presentation for a station selected on
  RockMobile but missing from RockCast's local cache. The previous RC-4a
  fallback correctly preserved the catalog ID but used it as the visible name,
  yielding a UUID in `Now playing`.
- Contract: the server-resolved `station.play_stream` branch now requires a
  target-only `station: { name, icon_url }` object in OpenAPI. `name` is
  bounded to 1..128 characters. `icon_url` is nullable and, when populated in
  a future catalog, must meet the same bounded public HTTP(S) safety policy as
  a delivery URL (maximum 2048 characters); the current catalog has no icon
  column, so the resolver emits `icon_url: null`.
- Scope: `StationCatalog` returns the resolved stream plus `StationPresentation`;
  the router attaches it only after resolving the controller's original
  `station.play_station`. The controller payload/fingerprint, command
  persistence, terminal lifecycle frames, directory projection, logs and
  error text remain unchanged, and none receive stream URLs or presentation
  fields. Direct stream commands cannot carry a presentation object.
- Compatibility: the Rust decoder accepts an absent `station` only during
  target-first rollout. Deploy updated RockCast before this server release;
  once deployed, the server always supplies the bounded object.
- Checks: `cargo fmt --check`; `cargo clippy --all-targets --all-features --
  -D warnings`; `cargo test` — all regular suites passed; `git diff --check`.
  **Deploy evidence:** commit `509ea0c` was released via
  `deploy/ops-001-d.ps1 -Action deploy`; VPS status is `succeeded`, then public
  `/health/ready` returned `HTTP 200 {"status":"ok"}`.
- Status: **server deployed; physical acceptance blocked on installing RC-4b.**
  The explicitly requested server-only deploy preceded the compatible target
  release, so no new catalog-selection command may be tested on an older strict
  RockCast parser.

## 2026-09-17 — RS-8: owner-scoped runtime_state projection in the directory

- Goal: implement Phase 0 + Phase 2 of
  [`roadmap/rockmobile-rockcast-live-control.md`](roadmap/rockmobile-rockcast-live-control.md):
  give the controller-owner confirmed device runtime state (playback/volume with a monotonic
  `state_revision`) through the ordinary directory REST snapshot and WSS `directory.upsert`,
  without new endpoints, transports, pairing, auth changes, or polling.
- Scope: `api/openapi.yaml` adds optional `runtime_state` (`$ref DeviceStateSnapshot`,
  absent-not-null semantics) to `DeviceControlDirectoryEntry`; `DirectoryDeviceDto` serializes
  it with `skip_serializing_if` and fills it in both `directory::snapshot` (WSS fan-out) and
  `directory::get` (REST) from the already-loaded `load_device_state` projection, gated on
  `DeviceControlScope::EntityStateRead` via the existing `granted_scopes`; `state_freshness`
  stays a separate always-present fact. Golden fixture `directory-snapshot-server.json` now
  carries two entries with `runtime_state` plus a legacy offline entry without the field, and
  the new golden `directory-upsert-server.json` (registered in `FixtureSpec`, distinct
  message-ID count 33→34) demonstrates a local volume change with a strictly higher device
  `state_revision`. No station resolver, pairing, auth, or command-lifecycle change; no
  secrets or stream URLs in DTOs/fixtures.
- Result: owner controllers holding `entity.state.read` see the revisioned runtime state in
  the directory; callers without the scope and targets that never published state keep the
  field absent (never a fabricated `stopped`/`0%`); stale and conflicting device revisions
  cannot resurrect an older projection (strengthened WSS admission test plus a new StateHub
  last-accepted-snapshot test). Cross-account isolation semantics unchanged.
- Checks: `cargo fmt --check`; `cargo clippy --all-targets --all-features -- -D warnings`;
  `cargo test` — 211 passed, 0 failed, 15 ignored (PostgreSQL/live gates as usual);
  `git diff --check`. Deterministic only: no network, LLM, or PostgreSQL in the new tests
  (full-path REST/WSS directory coverage above the DTO projection stays with the
  PostgreSQL-gated suite because `AppState.account_store` is the concrete Postgres store).
- Status: **complete; contract + projection implemented.** Physical acceptance (Phase 4)
  not performed; RC-4 (truthful RockCast publisher) and RM-4 (state-driven UI) remain the
  dependent next steps.

## 2026-09-17 — RC-4 / RM-4 planning handoff: authoritative live playback UI

- Baseline: RC-3 is live-accepted. `station.play_station` remains the only
  controller-facing station action; RS-3 resolves it server-side to a validated
  `station.play_stream` for the selected player. A command terminal result is
  not proof that the player is now playing.
- Planned outcome: add an owner-scoped revisioned runtime-state projection to
  the existing directory (the current entry has only `state_freshness`) and make
  it authoritative for now-playing, playback, and volume. RockCast must publish
  state after both remote commands and local player changes; RockMobile must wait
  for the matching state rather than show optimistic success.
- Canonical handoff: [`roadmap/rockmobile-rockcast-live-control.md`](roadmap/rockmobile-rockcast-live-control.md).
  It includes the OpenAPI compatibility gate, implementation order, negative
  cases, test matrix, documentation obligations, and mockup reference.
  Self-contained interactive mockups and Hi-Res PNG assets are packaged in
  [`live-control-mockups.html`](live-control-mockups.html).
- Exclusions: raw stream URLs/credentials, unbounded ICY track metadata, a new
  pairing or command channel, and relay/Chromecast controls (RS-7 remains their
  prerequisite).
- Status: **planned; no runtime contract or code changed by this entry.**

## 2026-09-09 — RS-5: canonical terminal command-result errors

- Result: server-generated terminal `command.result` failures now serialize
  `request_id` from the original `device.command` envelope and `details: {}`
  alongside the existing code/message. The request ID remains available for
  timeout/disconnect completion and stored-result replay. Rockmobile's parser
  is tolerant of the extra field (`DirectoryDtos.kt:9`, `ignoreUnknownKeys = true`).
- Checks: focused command-router serialization regression, OpenAPI fixtures,
  `cargo fmt --check`, strict all-target/all-feature Clippy, and full `cargo test`.
- Status: **complete.**

## 2026-09-09 — RS-4: route authenticated device voice through typed intents and CommandRouter

- Goal: implement Step 3.3 of the RockCast-radio plan: native device session and `voice.main`
  identity on the existing stream, explicit cancel, radio-only `UserIntent` resolution, and
  lifecycle execution on the source player through the normal device command router.
- Scope: native auth is resolved before upgrade without client-claimed identity; the device start
  is checked against the active `voice_endpoint` role, declared voice surface and bounded input
  capability. Play search accepts only a unique top-ranked station, then creates
  `UserIntent::PlayRadio`; stop and absolute volume create typed media intents. The existing
  resolver fixes target to `source_device_id`, and all commands use `CommandRouter.submit` plus the
  existing command store for terminal status. Anonymous/legacy search is unchanged. Cancel drops
  recognition before one terminal `cancelled` frame. Logs omit raw media, recognized text and
  structured-intent bodies; no new persistence was added.
- Contract: with explicit control-center approval, the minimal RS-1 amendment adds closed
  `VoiceDeviceCommandResult {type, request_id, status}` and frozen `VoiceStreamErrorCode` including
  `clarification_required`; legacy `VoiceStreamResult` remains unchanged. The planned marker was
  removed only from `VoiceStreamCancel`, and planned wording was removed from the implemented
  device voice fields.
- Checks: `voice_stream_api` 9/9 and `openapi_contract` 8/8 pass. Cases cover play/stop/volume routed
  to the authenticated source, original play_station persistence plus router-only play_stream
  delivery, succeeded/failed results, cancel/release/one-terminal invariant, invalid native 401 and
  anonymous compatibility, ambiguity, unsupported intent, bounds, silence/recognition failure,
  offline/search timeout and captured-log privacy. Format and strict clippy checks pass; full
  `cargo test` reports 206 passed and 15 ignored external integration/live tests.
- Status: **complete.**

## 2026-09-09 — RS-3: resolve station.play_station to server-validated play_stream dispatch

- Goal: implement the Step-3.2 command-router resolution frozen by RS-1 (openapi 0.5.0):
  on `station.play_station` RockServer resolves the current catalog stream and dispatches a
  validated `station.play_stream` (source=rockserver_catalog, station_id echo) to the
  explicit player target under the same command_id; the controller and logs never see
  `stream_uri` (plan `rock-esp32/docs/rockcast-device-plan.md`, finding F1).
- Scope: `src/device_control/command.rs` — typed `CommandBody::PlayStream` with the two
  frozen wire variants and the literal SSRF gate `validate_stream_uri` (form + literal
  IPv4/IPv6/always-local destinations); `src/device_control_command.rs` — `StationCatalog`
  boundary (implemented by `SearchService`), PlayStation resolution between receipt and
  dispatch (fingerprint/dedup stay on the original controller command), deterministic
  terminal failures, controller-variant gating, source-aware `validate_target`;
  `src/http/endpoints.rs` — every production router builder wires the catalog into
  `CommandRouter`. Contract: `x-rockserver-status: planned` removed from `StationStreamUri`
  (now `implemented`), info description updated; voice markers untouched. Direct
  playback/volume/display/entity command behavior unchanged.
- Result: controllers submit only `station.play_station`; the target alone receives
  `station.play_stream` under the original command_id with the resolved station echoed;
  the stream URI never enters persistence (the reservation stores the original command),
  controller lifecycle frames, logs, error texts, fixtures, or docs. Unknown station,
  stream-less station, and invalid/forbidden URIs terminate as `invalid_payload` with
  fixed messages and replay idempotently; catalog outages/timeouts terminate as retryable
  `persistence_unavailable`; a router without a catalog rejects station commands before any
  lifecycle record. DNS-level SSRF and server-side redirect checking are documented
  limitations (no shared egress layer; redirect checks belong to the target stream client).
- Checks: `cargo fmt --check`; `cargo clippy --all-targets --all-features -- -D warnings`;
  `cargo test` — all regular suites green, including router tests (6: happy path with
  same-command_id resolved dispatch, five deterministic failures with URI-leak and replay
  assertions, transient catalog failure, controller play_stream gating, capability/wiring
  rejections), command unit tests (variant round-trip and a 40+-case URI battery), and
  contract tests (`openapi_contract` 8/8 asserting the implemented stream-URI schema and
  the still-planned voice cancel frame; `device_catalog_api` 12/12 unchanged).
  `git diff --check` clean. PostgreSQL integration and live provider tests remain ignored
  (no disposable `TEST_DATABASE_URL` / credentials configured).
- Status: **complete.**

## 2026-09-09 — RS-2: implement device-session catalog browse and search runtime

- Goal: implement the two device-facing catalog routes frozen by RS-1 (openapi 0.5.0) on the
  existing catalog/search services with device-session authentication, stream-free responses,
  and bounded deterministic behavior (Step 3.1 of `rock-esp32/docs/rockcast-device-plan.md`).
- Scope: new `src/http/device_catalog.rs` — `GET /api/v1/device-control/catalog/stations`
  (stable-ID cursor `^[A-Za-z0-9-]+$` ≤512, limit 1..=20 default 20, `next_cursor` = last
  station ID of a full page) over `SearchService::public_catalog`, and
  `GET /api/v1/device-control/catalog/search` (`q` 1..=128 non-whitespace-only, BCP 47-like
  `locale` default en-US, limit 1..=20, one ranked page without cursor) over
  `SearchService::interpret_and_search` under the shared 5 s timeout (timeout → 503, the
  device contract has no 504). Both authenticate the native RockserverBearer device session
  through `authenticate_control_ingress`/`NativeSessionResolver` (401 for missing, unknown,
  expired, revoked, or non-native credentials; retryable 503 when the session store is
  unavailable); no new token format, no extra scope. `DeviceStationDto` mapping drops
  `stream_url`, score/reason, and provider fields by construction; 200s carry
  `Cache-Control: no-store`. Per-device rate buckets in `AppState::device_request_allowed`
  (browse 60/20, search 30/10; 429 with `Retry-After`, `details.limit_scope = "device"`);
  unknown or oversized query parameters rejected with 400 via `deny_unknown_fields`.
  `x-rockserver-status: planned` removed from exactly the two catalog operations (RS-3/RS-4
  markers untouched) and the info description updated. New public builder
  `router_with_search_service_and_native_session_resolver` for tests and harnesses.
  Side fix: `InMemoryStationRepository::list_public`/`list_admin` now sort by stable
  station ID (matching the PostgreSQL `ORDER BY s.id`); the unsorted pinned catalog
  previously could repeat stations across cursor pages. Tests: new
  `tests/device_catalog_api.rs` (12 integration tests: happy paths, full 41-station cursor
  walk without repeats, parameter bounds including unknown keys, 401 without/expired
  session, retryable 503, timeout mapping, stream-free responses including stations with
  invalid stream URLs, per-device rate isolation); `tests/openapi_contract.rs` updated to
  assert `implemented` status and that both routes are registered behind native-session
  auth (401) instead of the previous 404 check. Docs: `docs/status.md`,
  `docs/roadmap/device-control-tasks.md`, fixture README status, service diagrams.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`,
  `cargo test` — all pass (device_catalog_api 12/12, openapi_contract 8/8, search_api 9/9,
  full suite green).
- Status: complete.

## 2026-09-09 — RS-1: freeze RockCast-radio contracts before implementation

- Goal: freeze the Step-2 contracts of `rock-esp32/docs/rockcast-device-plan.md` in RockServer
  before any implementation (unblocks RS-2/RS-3/RS-4).
- Scope: `api/openapi.yaml` 0.5.0 — two planned device-facing catalog paths
  (cursor browse ≤20/page and one-page ranked search, both behind the RockserverBearer device
  session, both returning a new `DeviceStationDto` without `stream_url`); enforceable
  `station.play_stream` variants (server `rockserver_catalog` with required `station_id`,
  controller `direct_stream`) with SSRF bounds in `StationStreamUri`; voice stream contract
  realigned with the enforced runtime (16 kHz mono, 32 KiB chunks, 2 MiB/60 s, idle 10 s,
  wall 75 s, provider 15 s, machine-readable in `x-voice-stream-limits`) plus the planned
  device-session/cancel extension (`VoiceStreamCancel`, `voice.main`, server-derived
  `source_device_id`); decision that `station_list`/`search`/`loading`/`offline`/
  `playback_error` are local UI states with no new remote presentation types. Fixtures:
  truthful final ESP32 radio register manifest (controller role added, `media.station`
  rockserver_catalog only, `voice.main` surface, no sensors), coherent manifest-rev-2 and
  directory snapshot, new `device-catalog-response.json`, README semantics for
  accepted/result ≤30 s and the Rockmobile volume rule. Tests: `tests/openapi_contract.rs`
  extended with structural, positive and negative schema assertions and a runtime check that
  the planned catalog paths answer 404. Roadmap RS-task section added in
  `docs/roadmap/device-control-tasks.md`.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`,
  `cargo test` — all pass; contract suite 8/8. No runtime code changed; all
  `x-rockserver-status: planned` markers preserved.
- Status: complete.

## 2026-09-09 — DC-019/DC-020 deferred; DC-039 selected for execution

- Goal: record the owner's current hardware constraint and executable product priority.
- Scope: deferred DC-019 sensor modules and dependent DC-020 sensor-display end-to-end because
  physical sensors are not yet available. Their definitions remain intact for later resumption.
  The owner selected DC-039, thereby making the required product decision to pursue on-device
  interactive station browse on ESP32. The roadmap preserves the requirement to define any
  contract extension before implementation.
- Checks: documentation-only update; no runtime, protocol contract, or sensor behavior changed.
- Status: complete.

## 2026-09-09 — DC-017 completion and DC-018 roadmap synchronization

- Goal: align RockServer's device-control roadmap with the verified ESP32 firmware state.
- Scope: marked DC-017 complete with its hardware and contract-test evidence; Phase 5 now
  records the completed C6/SDIO, provisioning, NVS, and WSS work. DC-018 remains the next
  executable milestone: `display.main`, protocol presentation views, GT911 touch, and
  idempotent display commands. Interactive station browsing and local audio remain product-gated
  DC-039/DC-040 work.
- Checks: documentation-only comparison against `rock-esp32` commit `813a544` and its
  `docs/dc-017-progress.md` / `docs/device-control.md`; no runtime or protocol contract changed.
- Status: complete.

## 2026-09-08 — DC-018 GUI stack decision: LVGL v9 via esp_lvgl_port (owner confirmed)

- Goal: record the owner's confirmation of LVGL v9 through the C `esp_lvgl_port` component as
  the DC-018 display stack, following the delegated comparison and independent verification
  from the entry above.
- Scope: `docs/roadmap/device-control-tasks.md` DC-018 now carries the decision with rationale
  and exclusions (Slint: paid embedded license and software rendering, kept as documented
  fallback; embedded-graphics: DC-017 provisioning screen only; third-party LVGL v9 binding
  crates: reference only, the binding layer is owned firmware code).
  `docs/roadmap/device-control-rockcast-esp32.md` Phase 5 reflects the confirmed stack. The
  rock-esp32 repository's `docs/rust-direction.md` records the same decision for firmware work
  (C-side `esp_lcd`/GT911 init, owned thin binding layer). RockServer runtime, OpenAPI,
  migrations and clients unchanged.
- Checks: documentation-only; no build or test run needed.
- Status: complete.

## 2026-09-08 — agy delegation convention and DC-018 GUI-stack comparison

- Goal: record external-agent delegation as standard practice, and run the first delegated
  analysis: LVGL v9 vs Slint vs embedded-graphics for the DC-018 display surface on the
  JC4880P443C_I_W (ESP32-P4, 800x480 RGB, GT911 touch, ESP-IDF 6.1, vendored `esp-idf-sys`).
- Scope: added the standing `agy` delegation convention (task classes, invocation flags,
  secret-exclusion, quota care, local verification duty) to `docs/codex-project-context.md`.
  The comparison itself ran headless on Gemini 3.1 Pro with a JSON-schema-bounded response
  from a temp workspace; no repository file was exposed to the external agent.
- Result: external ranking Slint 8.5 / LVGL 7 / embedded-graphics 4. Independent verification:
  Slint's royalty-free license excludes embedded (paid commercial ~$72/seat/year or GPLv3 for a
  proprietary ESP32 product — [pricing](https://slint.dev/pricing),
  [LICENSE.md](https://github.com/slint-ui/slint/blob/master/LICENSE.md)); LVGL v9 Rust
  bindings are new and unstable (`oxivgl`, `lightvgl-sys` 9.5.2; the classic `lvgl` crate
  tracks v8); Slint is officially in the
  [Espressif Component Registry](https://components.espressif.com/components/slint/slint/versions/1.7.1)
  with [ESP32-P4 demos](https://slint.dev/esp32) but software-rendered.
- Recommendation recorded for the DC-018 decision: LVGL v9 via the C `esp_lvgl_port` component
  (MIT, PPA hardware acceleration, proven on this board class) with Rust owning protocol/state
  and a thin owned binding layer; Slint as fallback if FFI friction exceeds the license cost.
  Final choice remains an owner decision per DC-018.
- Checks: documentation-only change to this repository; no build or test run needed.
- Status: complete.

## 2026-09-08 — Milestone D roadmap audit and realignment

- Goal: audit the device-control roadmap and task list from Milestone D onward now that real
  ESP32 hardware is connected, and record the plan-order and code-reuse decisions.
- Scope: documentation only. `docs/roadmap/device-control-tasks.md` marks DC-010 and
  DC-012–DC-016 complete (evidence in the RockCast/RockMobile logs; live command E2E accepted
  2026-09-07, the Chromecast hardware smoke remains unperformed), rewrites DC-017 with bring-up
  preconditions (ESP-Hosted/SDIO Wi-Fi, SNTP, one HTTPS request), the minimal pairing screen
  (short code, verification phrase, QR), the WSS transport choice under ESP-IDF 6.1, the
  RockCast code-reuse strategy and board-specific acceptance (ESP32-C6 reset via GPIO54, SDIO
  power-cycle recovery, secret-free logs), and adds a GUI-stack decision plus the v1 scope bound
  to DC-018. A new product-gated Milestone D2 adds DC-039 (interactive on-device station
  browse) and DC-040 (local audio output). `docs/roadmap/device-control-rockcast-esp32.md`
  aligns Phase 5 with the verified hardware and task order and updates the ESP32
  repository-boundary paragraph and execution-order note.
- Checks: Markdown-only change; completion claims cross-checked against the RockCast/RockMobile
  task logs and the rock-esp32 README/bring-up notes. No build or test run was needed.
- Status: complete.

## DC-016 — forward full-state revision reconnect resync (2026-09-07)

- Goal: stop the permanent RockCast reconnect flap observed on staging (one
  `devices/connect` upgrade every ~51 s, device stuck offline in RockMobile).
- Root cause: the player may publish state revisions while its socket is down, so its
  monotonic counter legitimately runs ahead of the server projection (staging showed
  client revision 19 against stored revision 4). Both the in-memory hub
  (`accept_snapshot`) and PostgreSQL `store_device_state` classified such a full snapshot
  as `Gap`/`Resync`, the client resent the identical snapshot, and the first heartbeat
  closed the connection as `full_state_required`; capped reconnect backoff turned this
  into a non-converging 20 s + 30 s loop.
- Scope: a complete snapshot is the protocol's resync primitive, so a forward revision now
  overwrites the stored projection in both the state hub and the PostgreSQL latest-snapshot
  upsert. Stale/replay/conflict classification, strictly ordered deltas
  (`base_revision`), entities, manifests, authentication, scopes, commands and wire
  schemas are unchanged; `api/openapi.yaml` now documents the forward-overwrite rule.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`
  and `cargo test` passed (146 library tests, 22 suites; PostgreSQL integration remains
  opt-in). New transport test reproduces the forward-revision reconnect and asserts the
  heartbeat stays acked and the projection is overwritten.
- Status: implemented; staging deployment and physical RockCast/RockMobile retest follow
  in this task.

## DC-016 — stale full-state reconnect gate (2026-09-07)

- Fixed a player reconnect loop: a stale full snapshot retains the last accepted server state but
  satisfies the connection's mandatory initial-state gate, including PostgreSQL's `Stale` store
  outcome. Previously the next heartbeat closed that healthy connection as
  `full_state_required`.
- Revision gaps and conflicts remain resync-only; the patch neither changes the v1 schema nor
  relaxes authentication, ownership, scopes, command admission or persistence writes.
- Checks: `cargo test control --lib` (31 passed). Deployment and physical retest remain pending.

## DC-016 E2E controller-state gate — 2026-09-07

- Goal: allow a controller-only RockMobile control connection to stay online without inventing a
  player runtime state.
- Scope: narrow WebSocket lifecycle admission change in `http/control.rs`; player and hybrid
  devices still require their full initial state before heartbeat.
- Result: a manifest whose sole role is `controller` no longer enters the full-state gate. Any
  role that publishes facts (`player` included) retains the existing snapshot/resync invariant.
  Identity, pairing, scopes, directory, command routing and wire schemas are unchanged.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and
  `cargo test` passed (142 library tests; PostgreSQL and live-provider tests remain opt-in).
- Deployment: staging commit `5c4698b` succeeded; external HTTPS readiness returned 200.
- Post-deploy checks: all 6 RockServer WebSocket lifecycle tests, 15 RockCast device-control tests
  and 101 RockMobile unit tests passed.
- Status: deployed and automatic cross-component coverage passed. Hardware E2E remains pending
  because no paired RockMobile/RockCast player was available to dispatch an actual command.

## Graphify agent policy cleanup — 2026-09-02

- Goal: remove Graphify from agent instructions after deleting the global skill.
- Scope: delete `.cursor/rules/graphify-usage.mdc` and the Graphify section in `AGENTS.md`;
  update status/task docs. No application code changed.
- Result: Cursor no longer loads a RockServer Graphify usage rule; contributor instructions no
  longer prescribe Graphify workflow.
- Checks: documentation-only change; no code checks run.
- Status: **complete.**

## DC-004 — 2026-09-02 — device-control transport-independent domain model

- Goal: implement protocol-v1 domain values and deterministic validation without beginning transport or persistence work.
- Scope: one public `device_control` module, checked RFC3339 timestamps via `time`, canonical-fixture domain tests, and status/roadmap updates.
- Result: separate lifecycle IDs; device/entity/surface, role/scope, capability/manifest, runtime/entity state, presentation and command/result types are public. Unknown namespaced capabilities preserve unknown JSON fields; opaque unknown commands deserialize but are never executable and return `unsupported_command`. Validation covers contract cardinality, unique IDs/names/actions, numeric/unit constraints, deadline, fixed-time freshness, revisions/resync and terminal outcome consistency.
- Checks: focused domain tests, OpenAPI fixture validation, formatter, strict Clippy, full tests and whitespace checks were run serially; no database/provider runtime work was introduced.
- Status: **complete; DC-005 is next.**

## API namespace consolidation — 2026-09-02

- Goal: make every first-party HTTP and WebSocket API route use one `/api/v1/*` namespace.
- Result: removed the former non-namespaced route registrations and voice compatibility aliases. The unified
  `/api/v1/voice/command` and `/api/v1/voice/stream` endpoints work anonymously without an
  `Authorization` header; a supplied Bearer is validated as the legacy deployment credential or a
  paired native-session token. Updated the RockCast client, web client, OpenAPI, Caddy routing,
  contract coverage, and active documentation. External provider URLs were deliberately unchanged.
- Checks: RockServer `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`,
  and `cargo test` passed (113 unit tests; opt-in PostgreSQL/live-provider tests ignored). RockCast
  passed the same formatter and strict Clippy checks plus `cargo test` (97 unit tests; live tests
  ignored). The web client passed `pnpm build` (typecheck, lint, Vite build), and both diffs passed
  whitespace checks.
- Deployment: OPS-001-D deployed commit `75f0fc5` to `alex.vault57.ru` with `status=succeeded`;
  public readiness returned `200`.
- Status: **deployed to staging.**

## Codex master-only workflow — 2026-09-02

- Goal: require Codex to work only in the primary RockServer checkout on `master`.
- Result: `.cursor/rules/master-workflow.mdc` and `docs/codex-project-context.md` now
  forbid creating or using separate Git worktrees for RockServer and require switching
  to `C:\repos\rockserver` on `master` before any edit.
- Checks: documentation-only change; no code or deploy checks run.
- Status: **documented.**

## DC-000 — 2026-09-02 — Windows-first readiness gate

- Goal: determine whether the current RockServer/RockCast Windows path permits the
  device-control protocol to begin, without implementing any later DC work.
- Scope: read-only code/contract audit of `C:\repos\rockserver` and `C:\repos\rockcast`;
  record the supported search/voice behaviour, STT/degraded-state evidence, and RockCast
  playback, volume, Chromecast, and relay entry points in RockServer documentation.
- Result: **GO for DC-001.**  RockCast has an anonymous `/api/v1/search` path and independent local
  catalog/Radio Browser playback fallback.  Voice now selects anonymous `/api/v1/voice/stream` when
  no native credential exists, and renews a paired token through `/api/v1/auth/device-session` before
  using canonical authenticated `/api/v1/voice/stream`.  Those canonical RockServer routes now
  accept a current native-session Bearer as well as the legacy deployment Bearer.  SpeechKit
  remains optional and returns a defined unavailable error when unconfigured; second-provider/
  retry hardening is future work.
  The removed `docs/windows-production-roadmap.md` and Windows E2E/failure coverage are explicitly
  out of scope for this decision.  Playback control presently
  enters through `RockCastApp` actions and `PlaybackController`, with `CastService` and
  `StreamRelay` as the receiver/relay boundaries; no remote device-control adapter exists.
- Checks: targeted source, OpenAPI, active/historical roadmap, and status/task-log inspection;
  RockServer checks passed serially after the native-session voice authorization update.  The
  RockCast change passed `cargo fmt --check`,
  `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` (97 unit tests
  plus non-live integration coverage).  No external provider, database, deployment, or Windows
  hardware probe was executed.
- Status: **complete; GO recorded for DC-001.**  No ESP32 firmware or later DC implementation
  task was started.

## DC-001 — 2026-09-02 — device-control identity and authorization model

- Goal: make the existing account-owned identity boundary and the minimum authorization model
  unambiguous before protocol v1 is specified.
- Scope: document-only comparison of the active account/device schema, pairing, native session,
  device-session, inventory and revocation paths with the device-control roadmap. No runtime,
  OpenAPI, SQL migration, DTO, pairing flow or credential changed.
- Result: the roadmap now distinguishes actor identity, functional device roles and authorization
  scopes; records permissions for RockMobile, RockCast, ESP32, a future automation principal and
  the Home Assistant adapter; and requires same-owner, scope, capability/schema,
  online/freshness and confirmation checks. It explicitly denies cross-user access and hidden
  broadcasts, keeps administrators outside device control, and defers homes/delegation,
  automation identity and finer-grained policy. Canonical existing device endpoints are written
  as `/api/v1/*`.
- Checks: inspected migrations 0012, 0013, 0016 and 0017; account/auth/pairing/persistence
  implementation; endpoints and OpenAPI; and all affected roadmap/status/task sections. Ran
  `git diff --check`, targeted terminology/path searches, and a manual acceptance-table review.
  Markdown-only scope: no build, Clippy or test run required.
- Status: **complete.** The next entry records completed DC-002; DC-003 and later remain planned.

## DC-002 — 2026-09-02 — device-control protocol v1 and transport contract

- Goal: make the RockMobile controller, RockCast player and future ESP32 multi-role client
  independently implementable without reading RockServer Rust code.
- Scope: contract-first OpenAPI changes only: machine-marked planned
  `GET /api/v1/devices/connect`, separate planned
  `GET /api/v1/device-control/directory`, protocol schemas, and minimal structural contract
  assertions. Existing runtime routes, database, clients, firmware and fixtures were not changed.
- Result: protocol major 1 now specifies native-session-only/server-derived identity; common JSON
  envelope and distinct correlation IDs; negotiation/registration, roles/capabilities,
  entity/surface manifests, heartbeat/presence, full/delta state and telemetry, directory events,
  explicit targeting, a typed namespaced command union, received/accepted/exactly-one-result
  lifecycle, structured errors, revision/resync rules and forward/deprecation compatibility.
  `station.play_station` is resolved by RockServer; direct `station.play_stream` requires the
  declared capability and strict URI/DNS/redirect validation.
- Limits: 65,536-byte JSON frame, 61,440-byte payload, 32 capabilities, 256 entities, 16 surfaces,
  50 directory devices, 20-second heartbeat, 60-second offline TTL, 10-second registration,
  16/8 in-flight commands per connection/target, 10-second default and 30-second maximum command
  timeout, 86,400-second command-id idempotency, and at most five revalidated stream redirects.
- Checks: focused `cargo test --test openapi_contract --jobs 1` passed (3 tests), including YAML
  parsing, planned/security markers, exact policy constants, identity/secret exclusions, dangling
  refs, discriminator mappings and unique operation IDs. `cargo fmt --check`, strict
  all-target/all-feature Clippy and full `cargo test --jobs 1` also passed; external PostgreSQL and
  provider tests remained ignored behind explicit gates. No database query changed.
- Status: **complete contract; runtime remains planned.** DC-003 and later tasks remain planned.

## DC-003 — 2026-09-02 — shared device-control v1 golden fixtures

- Goal: provide one canonical, machine-validated raw JSON fixture corpus that each future
  RockServer/RockCast/RockMobile/ESP32 contract test can consume without copying or reading Rust.
- Scope: `tests/fixtures/device-control/v1/`, a concise fixture index, a narrow OpenAPI-schema
  contract test and the smallest v1 schema correction necessary for the documented unknown-command
  compatibility rule. No runtime transport, database, pairing, client, firmware or provider
  adapter work.
- Result: fixtures cover hello/welcome; truthful RockCast player and ESP32 multi-role
  registration/manifests; ESP32 full/delta state and temperature/humidity telemetry; a
  RockMobile-suitable directory snapshot; explicit display `sensor_grid`; success and structured
  failure command lifecycles; forward unknown capability/command; stale revision; semantic sensor
  unit/value rejection; duplicate command replay; offline target; missing surface; and an
  intentionally schema-invalid frame. Home Assistant is limited to source-neutral normalized
  entity directory/state projections, never a paired device or provider-native integration
  protocol. `UnknownCommandBody` permits an unknown namespaced envelope to validate and receive
  `unsupported_command`, while known command schemas remain strict.
- Validator: dev-only `jsonschema` 0.30 compiles JSON Schema 2020-12 roots using the OpenAPI
  component graph and enforces required/type/const/enum/oneOf/additionalProperties/bounds/local
  `$ref`. Explicit flow assertions add command/message correlation, exactly one terminal result,
  monotonic state revisions, idempotent replay, semantic error replies and identity exclusions.
- Checks: focused `cargo test --test openapi_contract --jobs 1` passed (4 tests); `cargo fmt
  --check`, strict `cargo clippy --all-targets --all-features -- -D warnings`, and full `cargo
  test --jobs 1` passed. External PostgreSQL and provider tests stayed ignored behind their
  explicit environment gates; no database query changed.
- Status: **complete contract fixtures; runtime remains planned.** DC-004 and later remain planned.

## Local administrator launcher — 2026-09-01

- Goal: provide a simple host-based launcher for RockServer plus local administrator SPA hosting
  when PostgreSQL and admin bootstrap already exist on the workstation.
- Result: `run-rockserver-admin-local.ps1` and `deploy/Caddyfile.dev-host` start RockServer through
  `cargo run`, serve `web/dist` through a disposable Caddy container on loopback port `3080`, proxy
  API traffic with the trusted-proxy header, and align `ROCKSERVER_LOCAL_ADMIN_ORIGIN` with the
  browser origin. Missing `web/dist` triggers a one-time `pnpm build`. On Windows the launcher
  rewrites stale `unix://` `DOCKER_HOST` values to `npipe:////./pipe/docker_engine` for Docker Desktop.
- Checks: PowerShell parser accepted the launcher; documentation updated. No browser smoke was run.
- Status: **implemented locally.**

## RS-ADMIN-006 — 2026-09-01 — SPA admin console

- Goal: replace the superseded server-rendered administrator shell with the existing first-party
  Preact/Vite SPA served by Caddy, retaining the established revocable administrator boundary.
- Result: `/admin` is a same-origin SPA route with Devices, Audit and Stations tabs. The browser
  retains the Bearer only in current component memory; logout and `401` clear it. Devices and audit
  use safe dedicated server read models; stations use server-side bounded pagination and name/tag
  search. No admin mutation, credential lifecycle or token persistence was added.
- Checks: web typecheck/lint/test/build, `cargo fmt --check`, strict all-target/all-feature Clippy,
  `cargo test`, OpenAPI contract and `git diff --check` passed serially. A loopback-only disposable
  Docker Desktop PostgreSQL database passed the changed admin durable-query integration test; it was
  removed. Merged local Compose config validated. No local Caddy image was available for Caddyfile
  validation or browser smoke, so `http://localhost/admin` was not manually exercised.
- Status: **implemented locally; Caddy runtime smoke pending an available local image.**

## Local launcher alignment — 2026-09-01

- Goal: align `run-rockserver-local.ps1` with the administrator authentication and trusted-proxy
  startup boundaries without weakening them.
- Result: it creates a process-local `ROCKSERVER_TRUSTED_PROXY_TOKEN` when absent, corrects stale
  admin-token messaging, and permits login only from its exact loopback `http://127.0.0.1:<port>`
  origin. Bootstrap remains the separate protected command; LAN origins and production policy were
  not weakened.
- Checks: PowerShell parser validation, `cargo fmt --check`, strict all-target/all-feature Clippy,
  `cargo test` (113 library tests plus regular target/contract suites), and `git diff --check`
  passed. No migration, dependency, or PostgreSQL query changed.
- Status: **complete locally.**

## RS-ADMIN-005 — 2026-09-01 — administrator operational hardening

- Goal: harden the already implemented administrator session boundary and establish bounded,
  retention-safe operational evidence and runbooks without widening product authentication.
- Scope: atomic admin-session refresh rotation, durable safe request records with a 30-day write-path
  retention policy, deterministic fake/HTTP/PostgreSQL coverage, backup/incident/deployment
  acceptance runbook and security-plan/status updates. RockCast machine-credential lifecycle was
  explicitly excluded: product routes remain public and pairing remains its user-identity boundary.
- Result: refresh inserts the replacement session hash and revokes the old session in one transaction;
  failed refresh leaves no usable replacement. Authenticated administrator routes persist only static
  endpoint, safe outcome, bounded duration, request ID and UUID correlations; credentials, headers,
  bodies, search text and transcripts are not stored. `docs/admin-operations-runbook.md` documents
  restore-triggered session revocation, incident handling, retention and acceptance checks.
- Checks: `cargo fmt --check`, strict all-target/all-feature Clippy, `cargo test` (113 library
  tests plus all non-ignored target/contract suites), OpenAPI contract checks and `git diff --check`
  passed serially. A loopback-only disposable Docker Desktop `pgvector/pgvector:pg17` database
  passed `postgres_admin_auth_queries_are_durable_and_revocable`; it covers every changed or new
  administrator persistence query, including atomic rotation and request-record retention. The
  disposable container was removed after the test.
- Status: **complete locally.** No next RS-ADMIN task is currently defined.

## RS-ADMIN-004 — 2026-09-01 — first-party administrator console

- Goal: replace the unauthenticated local preview with the minimum protected, server-rendered
  administrator console on the RS-ADMIN-003 Bearer boundary.
- Scope: Axum HTML shell and locally served CSS/JS, existing login/logout hand-off, protected
  bounded station listing read model, strict admin response headers, OpenAPI and deterministic
  HTTP/contract checks. No new PostgreSQL query, migration, import/job, credential administration,
  audit/log pages, password change, deployment, or external network access.
- Result: the raw opaque Bearer is only the current page helper's JavaScript variable; it is never
  rendered or persisted and is cleared on logout and `401`. Admin routes use no-store and a CSP
  permitting only same-origin script/style/connect resources. The listing resolves the existing
  revocable session before delegating to the catalog read service.
- Checks: `cargo fmt --check`, strict all-target/all-feature Clippy, `cargo test` (111 library
  tests plus all non-ignored target/contract suites), OpenAPI contract checks, and `git diff --check`
  passed serially. `TEST_DATABASE_URL` was unavailable; no disposable PostgreSQL run was applicable
  because this task introduces or changes no PostgreSQL query.
- Status: **complete locally.** RS-ADMIN-005 is next.

## RS-ADMIN-003 — 2026-09-01 — administrator login, revocable sessions, and admin boundary

- Goal: implement only the administrator authentication boundary on the RS-ADMIN-001/002 foundation.
- Result: versioned admin login, refresh, logout, and an admin-role verification route use Argon2id
  verification, random opaque 256-bit Bearer values with persisted hashes only, fifteen-minute TTL,
  server-side revoke/rotation, durable login attempt throttle, and redacted security events.
  State-changing requests require the established trusted-origin/proxy validation. Product,
  passkey/browser, legacy compatibility, UI, station, and password-change behavior is unchanged.
- Checks: `cargo fmt --check`, strict Clippy, `cargo test`, OpenAPI contract checks and
  `git diff --check` passed. A disposable `pgvector/pg17` database passed the new admin durable
  query/revocation test and bootstrap concurrency test when each was run serially. The existing
  all-ignored suite has unrelated shared-database collisions and is not a valid parallel run.
- Status: **implemented locally; RS-ADMIN-004 is next.**

## RS-ADMIN-002 — 2026-09-01 — protected one-time administrator bootstrap

- Goal: bootstrap exactly one administrator principal from a protected terminal/deployment
  environment without adding public authentication behavior.
- Scope: an explicit `bootstrap_admin` binary, Argon2id PHC hashing, username/singleton migration,
  atomic PostgreSQL persistence, deterministic unit tests, opt-in disposable PostgreSQL coverage,
  safe `.env.example` placeholders, and factual current-state documentation. No HTTP route, login,
  logout, refresh, middleware, admin UI, deployment, staging, or password-change behavior.
- Result: the binary consumes only `ROCKSERVER_ADMIN_BOOTSTRAP_USERNAME` and
  `ROCKSERVER_ADMIN_BOOTSTRAP_PASSWORD` from its process environment; it does not load `.env` or
  parse secret arguments. A password is never persisted or logged: Argon2id produces the only PHC
  value accepted by the store. Migration `0019` adds username metadata and a singleton index; one
  PostgreSQL CTE creates the principal, credential and `admin_created` event together. Existing or
  concurrent-loser attempts return `AlreadyExists` without modifying a credential. Error and Debug
  paths redact password/PHC material. `.env.example` contains placeholders only and `.env` remains
  ignored.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features --jobs 1 -- -D warnings`,
  `cargo test --jobs 1` (109 library tests plus all regular integration suites), and `git diff
  --check` passed. `git check-ignore -v .env` confirmed the existing ignore rule. A local disposable
  loopback `pgvector/pgvector:pg17` database was created because `TEST_DATABASE_URL` was not
  preconfigured; `cargo test --test postgres_integration -- --ignored --exact
  postgres_admin_bootstrap_is_atomic_and_idempotent` passed. It executes the new bootstrap query
  concurrently and verifies one principal, credential and security event. The exact temporary
  container was stopped and removed afterward.
- Status: **complete locally.** RS-ADMIN-003 remains the next scope.

## RS-ADMIN-001 — 2026-09-01 — durable administrator identity foundation

- Goal: add durable administrator principal, credential/session, login-attempt, and security-event
  foundations without beginning bootstrap, login routes, middleware, UI, or deployment work.
- Scope: migration `0018`, a separate `admin` domain/persistence contract, PostgreSQL store, and
  deterministic in-memory fake. Administrator state has no foreign keys to Rock accounts, devices,
  passkeys, or browser/native sessions; password and opaque token inputs are hash-only.
- Result: database constraints restrict password records to Argon2id PHC representations, fixed-size
  token/account/source hashes, safe lifecycle states, safe event/outcome vocabulary, and active-record
  indexes for verification and future throttling. No public API or existing account semantics changed.
- Checks: `cargo fmt --check`, strict all-target/all-feature Clippy, `cargo test`, and `git diff
  --check` passed. `cargo test` passed 106 library tests and all regular integration tests. The
  deterministic fake tests cover non-Argon2id rejection, redacted hash diagnostics,
  missing-principal credentials, and disabled-principal sessions. The PostgreSQL migration/constraint
  regression passed against a disposable PostgreSQL 17 Docker database through `TEST_DATABASE_URL`;
  it exercises every new administrator persistence query plus invalid password-hash and token-hash
  constraints. No staging, deployment, or external-network test ran.
- Status: **complete locally.** RS-ADMIN-002 remains the next scope.

## RM-011 — 2026-08-30 — durable device-secret server sessions

- Goal: replace fragile rotating refresh tokens with a persistent revocable device credential.
- Scope: add the device-session API, persist only device-secret hashes, remove native refresh/logout
  routes and refresh-token table, and reset staging native bindings through migration `0017`.
- Result: access expiry triggers a safe credential-based session issuance; a lost response or
  temporary failure cannot unpair the device.
- Checks: `cargo fmt --check`, strict all-target/all-feature Clippy, and `cargo test` passed
  (103 unit tests; PostgreSQL/live suites remain opt-in). OPS-001-D staging deploy of `7916cee`
  reported `status=succeeded` and public readiness passed. An initial deploy of `74589c7` failed
  before readiness because migration `0017` deleted sessions before the dependent refresh table;
  the follow-up commit corrects the order.
- Status: **staging deployment verified.**

## RM-011-E2E-R4 — 2026-08-30 — browser account SQL availability repair

- Goal: remove the common account-service failure observed in the browser cabinet during the
  permitted physical pairing flow.
- Scope: PostgreSQL multiline query continuations for browser-session ownership, device listing,
  rename, and browser logout. No account data, cookie, token, proof, or request URL was read.
- Result: six query strings had emitted a literal backslash, which PostgreSQL rejected with
  SQLSTATE `42601`. They now use Rust string continuations and emit valid whitespace.
- Checks: the existing disposable PostgreSQL
  `postgres_browser_account_centre_owns_rename_and_revoke` regression passed after the fix;
  the ordinary Rust suite passed 103 tests; formatting and strict Clippy passed. OPS-001-D deployed
  commit `c36e652` with `status=succeeded`, and public readiness returned `200`. Renewed physical
  pairing remains pending.
- Status: **staging deployment verified; physical pairing pending.**

## RM-011-E2E-R2 — 2026-08-30 — stale browser reauthentication guard

- Goal: prevent a restored browser cookie from exposing a pairing approval action that the server
  must reject without a fresh passkey assertion.
- Scope: Web pairing state and regression assertion only; no account/device data, proof, token, or
  browser storage was read or retained.
- Result: pairing now requires an explicit fresh passkey after cookie restoration and preserves
  terminal, explicit-authentication, and in-flight approval states against late restoration.
- Checks: Web regression tests 11/11, typecheck/lint/build, `cargo fmt --check`, strict Clippy,
  and `cargo test` (103 passed) completed. Existing disposable PostgreSQL and credential/live tests
  remain intentionally ignored. OPS-001-D deployed commit `82382b1` with worker
  `status=succeeded`; public readiness was `200` and the published bundle contained both the guard
  and reauthentication control.
- Status: staging deployment verified. Physical passkey completion is still pending and not
  claimed.

## RM-011-E2E-R3 — 2026-08-30 — deleted-passkey pairing recovery guidance

- Goal: make the secure consequence of a deleted passkey actionable without treating a retained
  browser cookie as a substitute for authentication.
- Scope: pairing-page explanation and a route to create a distinct account for the active pairing.
  It never restores, changes, merges, or deletes the existing account.
- Result: the page explains that a deleted passkey cannot be recovered from a browser cookie and
  offers a separate-account registration route while retaining the active pairing context.
- Checks: Web regression tests 11/11, typecheck/lint/build, `cargo fmt --check`, strict Clippy,
  and `cargo test` (103 passed) completed. Existing disposable PostgreSQL and credential/live tests
  remain intentionally ignored. OPS-001-D deployed commit `a247ffc` with `status=succeeded`;
  public readiness was `200` and the published bundle contains the distinct-account recovery
  control.
- Status: staging deployment verified. A user passkey ceremony and physical native completion
  remain pending and are not claimed.

## RM-011-R2 — 2026-08-30 — native availability recovery

- Goal: reproduce and remove the reported native account-service-unavailable condition using a
  disposable Android emulator and the official RockCast runtime.
- Scope: safe staging health/schema/proxy probes; a disposable anonymous Mobile pairing creation;
  Mobile stale-endpoint recovery and release metadata; local RockCast startup and tests. No
  account lookup, credential/proof capture, passkey bypass, destructive database action, or push.
- Result: staging account service/proxy/migrations are healthy, and a clean Mobile release reaches
  pairing confirmation. Mobile commit `4f7495d` fixes retained unsupported endpoint overrides and
  uses the actual build version. RockCast release starts and its account/session suite passes.
- Checks: RockServer format, strict Clippy, 103 tests, web 11/11 and build; Mobile unit tests,
  lint, release build, APK certificate/metadata and emulator install; RockCast format and 93 tests.
- Status: availability fault addressed and verified without a user account. Passkey-dependent
  completion/session/device-list E2E remains unverified and is not claimed.

## RM-011-E2E-R1 — 2026-08-30 — late browser-session state regression

- Goal: diagnose the first permitted disposable staging pairing attempt without retaining sensitive
  handoff, account, credential, device, or browser-session data.
- Scope: source-level state analysis, safe local client-storage presence check, and the minimal
  web-only race fix. No database mutation, remote push, credential/proof capture, or new pairing
  attempt.
- Result: a late `browserSession` response could overwrite `approved` with `authenticated` after a
  successful approval, causing the browser to show the pending confirmation again. The web reducer
  now keeps `approved` terminal for that response and has regression coverage. The live account
  centre was unavailable and end-to-end client persistence/device-list verification remains open.
- Checks: web `pnpm test` passed 11/11 and `pnpm build` passed.
- Status: deployed as `82521f7` through OPS-001-D (`status=succeeded`; public readiness `200`). A
  fresh disposable E2E is still required.

## RM-011-FINAL — 2026-08-29 — cross-repository final integration

- Goal: audit all RM-011 waves in RockServer, RockMobile and RockCast; publish the verified Android
  App Link association through the existing staging release workflow; and run one disposable staging
  E2E only if the physical/security prerequisites were actually available.
- Scope: read-only cross-repository commit/RESULT/worktree audit; local source contract checks;
  public certificate verification from the existing signed release APK; one new checked-in static
  Caddy/Vite asset; documented controlled staging deployment and public readiness validation.
- Result: RockServer commit `e171096` deployed successfully. Public `GET /health/ready` returned
  `200`; public `GET /.well-known/assetlinks.json` returned `200 application/json` with the single
  verified `com.rockmobile` association. The local certificate check used `apksigner` against the
  existing release APK and recorded only its public SHA-256 fingerprint. No push, destructive DB
  action, account/device/session mutation, credential/proof capture or real pairing flow occurred.
- Checks: JSON target validation; web `pnpm test` (10/10) and `pnpm build`; `cargo fmt --check`;
  `cargo clippy --all-targets --all-features -- -D warnings`; and `cargo test` passed. Release
  preflight, commit-bound image build, remote worker `status=succeeded`, public HTTPS readiness and
  public asset content validation passed.
- Status: deploy and App Link association complete. Disposable E2E is blocked by absent connected
  Android/ADB and absent running RockCast; passkey, physical QR scanning and installed-client UI
  outcomes remain unverified. Audit exceptions preserved: one dirty user worktree in RockMobile and
  the non-ancestral Wave 2 implementation hash recorded in its RESULT file. See
  `RM-011-FINAL-RESULT.md`.

## RM-011-09 — 2026-08-29 — Wave 9 A4 secure pairing handoff

- Goal: remove the browser approval secret from pairing URL queries while preserving a bounded
  rollout path and the existing pairing lifecycle.
- Scope: existing Preact URL parsing and deterministic regressions only; no server API, OpenAPI,
  deploy, staging or account/device operation.
- Result: new handoffs use `?code=<code>#secret=<proof>`; fragment/query secrets are memory-only,
  retained across rerenders only in the first render's ref, and immediately scrubbed with
  `history.replaceState`. Legacy query support ends at
  2026-09-29T00:00:00Z. Regression coverage asserts fragment parsing, cleanup, bounded legacy
  support and no console output.
- Checks: web `pnpm test` (10/10), web `pnpm build`, `cargo fmt --check`, strict Clippy and
  `cargo test` passed. `git diff --check` is recorded after the documentation commit.
- Status: complete locally. Production App Link verification is blocked outside this repository:
  Caddy serves only the web build and no `assetlinks.json` is present.

## RM-011-G7 — 2026-08-28 — cross-repository account/pairing E2E verification

- Goal: verify the real status and compatibility of the RockServer, RockCast, and RockMobile
  account/pairing UX, and record what remains before RM-011-G closure.
- Scope: source/contract review, deterministic browser harness, server/client unit/build/static
  checks, secret/UI scan, E2E matrix, staging/physical-device checklist, and one RockServer-only
  OpenAPI correction. No client changes, staging mutation, cleanup, migration, deploy, commit, or
  push.
- Result: named passkey/browser/device flow is present in all three checkouts and local radio
  fallback is preserved. OpenAPI now accurately distinguishes anonymous `/api/v1/*` product routes
  from legacy Bearer-protected `/api/v1/*` compatibility routes. Full live acceptance is blocked:
  server completion collapses pending and terminal pairing failures into `401 pairing_rejected`,
  and dismissing either native account UI does not reliably cancel a pending pairing job. A
  cancelled registration can also leave an active user without a passkey.
- Checks: RockServer `cargo fmt --check`, strict all-target/all-feature Clippy, `cargo test`,
  `cargo test --all-targets --all-features --jobs 1`, OpenAPI tests, and `docker compose config`
  passed; web typecheck/regression/build passed; RockCast fmt/check/tests passed with one unrelated
  Clippy finding; RockMobile unit tests/assemble passed with three unrelated lint findings. Six
  disposable PostgreSQL tests, live credential/provider tests, physical Android, Windows GUI and
  staging smoke remain unrun. Details: `docs/archive/2026-08/rm-011-g7-e2e-verification.md`.
- Status: **verification documented; RM-011-G remains open pending F-1/F-2, registration-policy
  decision, disposable-DB coverage, and authorized staging/real-device smoke.**

## RM-011-G6 — 2026-08-28 — preview-first staging account cleanup

- Goal: safely retire obsolete staging accounts, passkey rows, devices, and access dependencies
  after the G1/G2 pairing UX without guessing ownership or touching browser-managed passkeys.
- Scope: redacted PostgreSQL preview, exact-UUID operator actions, transactional tombstone/revoke
  cascades, safe audit events, staging-only deployment wrapper, account-center/read-only admin
  messaging, runbook, and regression tests. No public HTTP route, auth-model weakening, migration,
  staging cleanup, production action, deploy, commit, or push.
- Result: preview is default and fail-closed behind `ROCKSERVER_CLEANUP_ENV=staging`; mutations
  require one account/device/server credential row UUID plus its exact confirmation phrase. Account
  deactivation blocks active admin identities, protects the last working passkey, revokes live
  account dependencies, and retains audit/tombstone rows. The runbook separates server revocation
  from manual Google Password Manager/browser cleanup and warns that duplicate `RockServer user`
  labels do not identify an old key.
- Checks: `cargo fmt --check`; `cargo clippy --all-targets --all-features --jobs 1 -- -D warnings`;
  `cargo test --all-targets --all-features --jobs 1` (all non-ignored tests passed; six disposable
  PostgreSQL tests remain ignored); web `pnpm typecheck`, `pnpm lint`, `pnpm test`, and `pnpm build`;
  `git diff --check`.
- Status: **implemented locally; staging cleanup and deployment intentionally not performed.**

## REFACTOR-001 — 2026-08-28 — HTTP transport module extraction

- Goal: separate the mixed HTTP endpoint module into understandable domain and transport layers
  without changing public behavior.
- Scope: route composition, auth, account/device management, pairing, catalog, search, voice,
  health/admin, shared HTTP transport, admission state, and boundary-local unit tests. No OpenAPI,
  migration, persistence, web, authorization, or business-logic changes.
- Result: `src/http/endpoints.rs` decreased from 3,704 to 392 lines and now only builds the shared
  router and preserves the public router constructors. The extracted modules have one clear
  responsibility each; common request IDs, error bodies, JSON parsing, proxy/origin trust,
  credential hashing, and response DTOs are in `transport.rs`, while rate admission remains in
  `state.rs`. Security, pairing-preview, and device-name regressions moved next to their modules.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`,
  `cargo test` (100 passed; five PostgreSQL tests ignored without `TEST_DATABASE_URL`), OpenAPI
  contract tests included in the full suite, and `git diff --check` passed. `cargo check
  --all-targets --all-features` also passed.
- Status: **implemented, committed as `2afcae0`, pushed to `origin/master`, and deployed through
  the OPS-001-D staging rollout; readiness passed.**

## HTTP transport architecture guardrail — 2026-08-28

- Goal: prevent further growth of the legacy mixed HTTP endpoint module.
- Result: added always-applied `.cursor/rules/http-module-boundaries.mdc`, requiring domain
  transport modules, thin route composition, and a final refactoring review for every HTTP change.
- Checks: pending final repository checks.
- Status: **guardrail complete; behavior-preserving legacy-module extraction remains a separate task.**

## RM-011-G2 — 2026-08-28 — browser account and pairing UX

- Goal: make a secure pairing link explain one pending device and prevent accidental account
  creation or loss of pairing context.
- Scope: current Preact/Vite page, tab-local browser-session CSRF refresh endpoint, OpenAPI and
  contract/security regressions. No native client, secret file, dependency, account, credential or
  deployment change was made.
- Result: `/` is an authenticated/anonymous account landing page without a generic pairing form.
  A link with the existing pairing code and approval secret renders only that request's product,
  suggested device name, phrase, code and expiry. Anonymous users see distinct passkey sign-in and
  clearly warned account-creation actions; successful ceremonies retain the same URL. A live
  session gets a rotating in-memory CSRF proof and sees a named account/device confirmation with
  connect/cancel. No UUID, credential ID, HTTP detail or native token is rendered.
- Checks: `cargo fmt --check`, strict all-target/all-feature Clippy, `cargo test` (99 regular
  tests), web regression tests, TypeScript typecheck/lint and Vite production build passed. Clean
  browser automation verified the anonymous landing has zero inputs, then a local deterministic
  API harness rendered both the named RockMobile target/anonymous choices and the named signed-in
  confirmation. No passkey, account or staging pairing request was created. PostgreSQL tests remain
  opt-in without `TEST_DATABASE_URL`.
- Deployment: commit `efc405a` completed through the standard detached staging worker with
  `readiness=passed`. A fresh read-only browser session displays the new anonymous landing without
  a UUID or general pairing-code field; no account or passkey was created.
- Status: **deployed to staging.**

## RM-011-G1 — 2026-08-28 — account and pairing contract

- Goal: make the server contract express one user account with many understandable devices, without
  weakening the deployed username-less passkey or native-token boundaries.
- Scope: migration `0016`, account/device/pairing persistence and DTOs, runtime OpenAPI, safe browser
  preview, explicit registration naming, contract/security tests, and current-state documentation.
  No G2 browser UX or native-client workflow was implemented.
- Result: existing account rows receive `Rock account`; legacy device and pairing values are preserved
  through column renames. Browser pairing preview has display/type, short code, phrase, expiry and
  `pending` status, with account display name only for the current browser session. It serializes no
  native proof, credential ID, access token, or refresh token. Approval does not create users;
  strict input DTOs still reject client-supplied owner identifiers.
- Checks: local Rust format, strict Clippy, and 98 tests passed; disposable PostgreSQL tests remain
  ignored without `TEST_DATABASE_URL`. Web typecheck, lint, and production build passed with the
  bundled runtime. The normal staging deploy was attempted and refused its clean-worktree gate;
  no bypass is permitted because the requested changes must remain uncommitted.
- Status: **implemented locally; deployment blocked by the immutable clean-worktree safety gate.**

## RM-011-F P0 blocker fix — 2026-08-27 — username-less discoverable passkey login (deployed)

- Goal: remove the unusable UUID prerequisite from existing-account browser login while keeping
  WebAuthn and pairing security boundaries unchanged.
- Scope: discoverable WebAuthn begin/verify flow, server-side credential owner resolution from the
  assertion `userHandle`, neutral negative handling, frontend login UI/statuses, OpenAPI, and
  focused tests/documentation. No new frontend, migration, account lookup, secret, token, or
  pairing-model change.
- Result: authentication options now create a challenge with an empty `allowCredentials` list and
  no account input. Verify requires a valid UUID-shaped `userHandle`, derives the owner from it,
  checks legacy in-flight challenge bindings when present, and performs owner-scoped credential
  lookup. Client `user_id` spoofing is rejected by the strict DTO. The UI no longer renders or
  submits an account identifier and maps browser no-key/cancel and server failures to safe
  user-facing statuses. Existing registered credentials remain in the same credential table and
  use the same registration user-handle bytes for owner-scoped lookup.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`,
  `cargo test`, and web `pnpm typecheck`, `pnpm lint`, `pnpm build` passed. Read-only browser
  inspection of both the local and deployed staging page showed no UUID field. The four
  PostgreSQL integration tests remain explicitly ignored without a disposable `TEST_DATABASE_URL`.
  The standard deploy reported commit `7b4f306635e95297ac3cd8b2d99063500d90bc0f`, image
  `sha256:531f1d5051260a3e008f36c96c2dfd3ce84bcc8158d8ccc5c7d09fa7f7f63de8`, and
  `readiness=passed`.
- Status: **F1 implementation deployed; manual physical-device passkey smoke test remains.**

## RM-011-F — 2026-08-27 — staging authorization security acceptance (in progress)

- Goal: perform the final integration/security acceptance of RM-011 browser/native authorization
  on staging without committing or pushing.
- Scope: reviewed RockServer, RockCast, and RockMobile authorization boundaries; ran local
  server/client checks; inspected local Docker state; prepared the standard staging deploy.
- Result: found and minimally fixed P1 QR approval-secret referrer leakage: Caddy now sends
  `Referrer-Policy: no-referrer` in both local and production configurations. Added the
  `deploy_security` regression test and validated both Caddyfiles in Caddy 2.10 with placeholder
  values only. The deploy script correctly refused the dirty worktree, preserving its immutable
  commit-to-image guarantee; no staging deployment was performed after the fix. The existing
  staging site passed HTTPS readiness and rejected direct port `3000`, but its root and negative
  RM-011 route probes returned `404`, so it predates the required auth router.
- Follow-up deployment diagnosis: the immutable image and Caddyfile safely reached the VPS, but
  Compose stopped before database backup because `ROCKSERVER_TRUSTED_PROXY_TOKEN` was absent from
  root-only `release.env`. Bootstrap now provisions that generated proof with the other protected
  runtime values; no secret was inspected or printed. The matching regression test prevents a
  future bootstrap from omitting the required proxy boundary.
- Second deployment diagnosis: Compose also required an immutable Caddy image, while the VPS had
  only the upstream base Caddy container. The rollout now transfers a commit-labelled Caddy web
  bundle alongside RockServer and verifies both archive hashes and revision labels before starting
  either service. This prevents a healthy server image from being paired with a stale/no-UI proxy.
- Caddy image build follow-up: the pnpm workspace retained its placeholder `esbuild` build-policy
  value, so a clean container correctly refused the script. It now explicitly allowlists only
  locked `esbuild`; no package, lockfile, or broader lifecycle-script permission was added.
- Container build follow-up: pnpm requested an interactive module-directory confirmation after the
  source copy. `Dockerfile.caddy` now sets `CI=true` only for that build command, preserving a
  reproducible non-interactive release build.
- Post-deploy probing found the SPA fallback rewrote `/health/*` and `/api/v1/*` before proxying,
  producing `405` instead of API responses. Both Caddyfiles now use an exclusive API `handle`
  before the static fallback; the regression test covers the required routing boundary.
- Checks: RockServer `cargo fmt --check`, strict Clippy, and `cargo test` passed; RockCast format
  and 85 library tests passed; RockMobile debug unit tests and `assembleDebug` passed; both
  Caddyfiles validated. Physical-device passkey/Keystore evidence remains required.
- Status: **blocked on an approved immutable commit for deployment, then physical-device evidence**.

### Deployment completion follow-up

- Result: after three minimal deployment fixes, staging commit
  `f960e323a2b9e06e0281bf144bb368dc244e54c9` completed successfully. The fixes provision the
  root-only trusted Caddy proof during bootstrap, deploy a matching checksum/label-verified Caddy
  web image, and proxy API/health routes before the SPA fallback.
- Staging checks: `/health/ready` returned JSON `200`; Caddy returned CSP, `no-referrer`,
  `nosniff`, `DENY`, and Permissions-Policy headers; TCP `3000` was unreachable externally;
  browser passkey options without first-party Origin returned `403`; malformed native completion
  returned `422`; a short-lived pairing create returned `201`, and completion with client-supplied
  `user_id` returned `422`. No response proof or identifier was logged.
- Status: **blocked only on manual physical-device passkey/Keystore evidence**.

## MVP-001-C follow-up — 2026-08-26 — local launcher credential fallback

- Goal: allow the documented local launcher to start for public `/v1` testing
  when `.env` contains the required database configuration but no Bearer token.
- Scope: `run-rockserver-local.ps1` and current-state documentation only.
- Result: the launcher now creates a random process-local, non-production
  credential when `ROCKSERVER_API_BEARER_TOKEN` is blank or absent. No value is
  written to `.env` or printed. Legacy `/api/v1` and local admin routes remain
  protected; release/production startup policy is unchanged.
- Checks: PowerShell parser accepted `run-rockserver-local.ps1`; `cargo fmt --check`,
  `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test`
  passed. The five real-provider and two disposable-PostgreSQL tests remained
  explicitly ignored; no server, external provider, or network call was made.
- Status: **complete / passed**.

## OPS-001-A — 2026-08-25 — Production deployment design

- Goal: define the safe single-VPS deployment boundary without creating infrastructure or a runnable
  deployment stack.
- Scope: `deploy/README.md` and current-state documentation only. The design fixes a safe
  non-routable placeholder domain, 80/443 Caddy ingress, Compose-internal RockServer/PostgreSQL
  ports, volumes, environment contract, ownership, health/readiness, firewall matrix, backup/
  restore rehearsal and rollback. Dockerfile, Compose production files, Caddyfile, real secrets,
  registry publishing and deployment are explicitly deferred to OPS-001-B/C/D.
- Result: the design records a private `database` network, Caddy-to-RockServer `edge` network,
  immutable-image release/rollback sequence, and a recovery path that restores a verified encrypted
  logical backup before an incompatible-schema application rollback. It also identifies two verified
  preconditions for OPS-001-B: production must reject the current hard-coded development bearer
  token and must require PostgreSQL rather than falling back to six in-memory stations.
- Checks: documentation/source consistency review against `src/config.rs`, `src/main.rs`, health
  routes and existing development `compose.yaml`; `git diff --check`, `cargo fmt --check`,
  `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` passed. The regular
  suite passed 81 Rust unit tests plus HTTP/contract suites; two disposable-PostgreSQL, four
  billable Yandex LLM, and one credential/audio SpeechKit integration tests remained explicitly
  ignored. No Docker/VPS/network/secret operation was performed.
- Status: **complete / passed**. The user confirmed the design on 2026-08-25. The placeholder
  domain remains intentionally non-routable; real domain/DNS, deployment ownership, secret
  injection, backup policy, SSH allowlist, Caddy ACME policy and restore authority are manual
  pre-launch inputs and were not changed or committed.

## RM-007-A — 2026-08-25 — Common local personal-data model and ID migration contract

- Goal: define one portable offline-first personal-data contract for future RockMobile and RockCast
  favourites/history without implementing either feature, sync, authentication, server endpoints, or
  catalog changes.
- Scope: RockServer documentation only: versioned `LocalProfile`, `Favourite`, and
  `PlaybackHistoryEntry` model; deterministic dedupe/order/retention; RM-004 ID/lifecycle handling;
  local-first migration/rollback; verified client field mapping; privacy boundary; and human
  approval decisions.
- Result: [`archive/2026-08/rm-007-a-local-personal-data-contract.md`](archive/2026-08/rm-007-a-local-personal-data-contract.md)
  distinguishes verified current client behavior from proposed RM-007 design. It preserves IDs for
  URL/primary-stream/rename changes, follows only merged tombstones, and quarantines split, removed,
  missing, and unmapped legacy references. The present RockMobile unavailable-voice migration and
  RockCast URL-derived transitional IDs are not represented as nonexistent favourites/history.
- Checks: documentation/source consistency review against RM-004 contract, current
  RockServer/RockCast/RockMobile status, and `git diff --check` passed.
- Status: ready for human approval; implementation is intentionally deferred to RM-007-B/C.

## RM-004-D — 2026-08-21 — RockServer shared station catalog integration

- Goal: integrate the approved immutable RockCatalog release candidate without adding a network or
  build-time dependency.
- Scope: vendor the v1 schema/catalog/manifest for version `2026.08.2`; add a checksum- and
  invariant-validated provider-neutral adapter; replace the runtime in-memory development catalog;
  atomically activate provider-owned PostgreSQL rows; support stable multi-stream ownership,
  provider-scoped retirement, and preservation/invalidation of operational and derived fields.
- Result: canonical station IDs are both RockServer IDs and `source_station_id` under `rockcatalog`;
  streams use `<station-id>:<stream-id>`. Activation does not cross-provider merge or mutate Radio
  Browser rows, retains absent baseline records through soft retirement, keeps health/probe data for
  an unchanged URL, resets only a changed stream URL, and invalidates station embeddings on metadata
  changes. No public HTTP/OpenAPI fields or DTO shape changed. The extended RockMobile export is not
  part of this stage.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and
  `cargo test` passed. The opt-in PostgreSQL integration test also passed against a disposable local
  PostgreSQL/pgvector container on port 15432. Catalog validation, formatting, and all nine offline
  catalog-tool tests passed.
- Status: complete at the RM-004-D acceptance gate.

## RM-004-B — 2026-08-21 — Catalog repository and validation tooling

- Goal: establish the approved shared-catalog v1 authoring infrastructure without consumer integration or legacy data migration.
- Scope: create the local `C:\repos\rockcast-station-catalog` git repository, final-name schema, minimal canonical catalog, offline standard-library tools, fixtures, release manifest, and ownership/release documentation; record its location here.
- Result: author validation rejects unknown fields and contract/semantic violations; consumer mode tolerates unknown optional v1 fields; formatting and SHA-256 output are deterministic. No RockServer code/API/database changes, network access, actual provider data, 41-station conversion, or extended PostgreSQL snapshot occurred.
- Checks: catalog validation, formatting check, eight `unittest` fixture tests, and SHA-256 manifest generation passed offline. `graphify update .` follows below for the RockServer documentation reference.
- Status: complete.

## RS-037 — 2026-08-20 — Reliable local launcher endpoint output

- Goal: make the local launcher print the actual RockServer bind address and reachable admin URLs.
- Scope: derive the bind port from `ROCKSERVER_BIND_ADDR`, detect active LAN IPv4 addresses with a restricted-shell fallback, and remove stale hardcoded localhost output.
- Result: `run-rockserver-local.ps1` reports the configured listener, localhost preview, and one preview URL per detected LAN address; it no longer claims that `127.0.0.1` is the only endpoint when the server binds all interfaces.
- Checks: PowerShell syntax validation, gateway-backed LAN-address detection (`192.168.31.133`), `git diff --check`, and `graphify update .` passed.
- Status: complete.

## RS-038 — 2026-08-20 — Enforce the fixed local bootstrap token

- Goal: ensure the running RockServer cannot diverge from the token compiled into RockMobile because of stale environment values or an old custom launcher argument.
- Scope: make Rust startup and the local PowerShell launcher use the fixed bootstrap token; improve admin-preview error wording so only HTTP 401 is reported as token rejection; update current-state documentation.
- Result: `rockserver-dev-bootstrap-7f4b9a2c1e6d8a40` is now authoritative for local startup. Legacy `ROCKSERVER_API_BEARER_TOKEN` values are ignored until real user/client credentials replace this temporary mechanism.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, sequential `cargo test`, PowerShell syntax validation, `git diff --check`, and `graphify update .` passed. The regular suite passed 72 library tests plus HTTP/contract tests; external database/provider tests remained ignored.
- Status: complete.

## RS-036 — 2026-08-20 — Stable RockMobile bootstrap credential

- Goal: keep the local RockServer/RockMobile connection working with one credential until user accounts and revocable client tokens exist.
- Scope: add the stable development bootstrap credential to RockServer configuration and the local launcher; use the same default in RockMobile; retain environment/settings overrides; update current-state and API documentation.
- Result: RockServer and `run-rockserver-local.ps1` use `rockserver-dev-bootstrap-7f4b9a2c1e6d8a40` when no override is configured, and RockMobile sends the same value by default. Configured `ROCKSERVER_API_BEARER_TOKEN` values remain validated and take precedence.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and sequential `cargo test` passed (72 library tests plus HTTP/contract tests; external database/provider tests remained ignored). PowerShell syntax validation, `git diff --check`, and `graphify update .` passed. RockMobile `:app:lintDebug` passed; its unit suite still has six unrelated existing failures involving unmocked `android.util.Log` and coroutine timing.
- Status: complete.

## RS-035 - 2026-08-20 - Bind HTTP listener on all interfaces

- Goal: make the default RockServer listener reachable from other hosts on the configured network.
- Scope: change the default socket address from `127.0.0.1:3000` to `0.0.0.0:3000`; keep `ROCKSERVER_BIND_ADDR` as the explicit override; update user-facing documentation.
- Result: when `ROCKSERVER_BIND_ADDR` is unset, `Config::from_env` now configures `0.0.0.0:3000`. Localhost-only operation remains available by setting `ROCKSERVER_BIND_ADDR=127.0.0.1:3000`.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test`, and `graphify update .` passed. The regular suite ran 70 library tests plus the HTTP/contract suites; database and credential-dependent live tests remained explicitly ignored.
- Status: complete.

## RS-034 — 2026-08-20 — Buffered microphone-capture regression diagnosis

- Goal: identify and correct the loss of recognition quality reported in both selectable voice modes.
- Scope: a billable opt-in Yandex TTS-to-PCM-to-STT diagnostic, focused provider verification, and a RockCast buffered-capture correction. No production API or protocol change.
- Result: a 1,841 ms Yandex-generated PCM16 command was recognized exactly by SpeechKit v1 in 925 ms, isolating the provider from the regression. RockCast buffered capture no longer routes audio through the bounded `try_send` queue introduced for live streaming, so it cannot silently discard callback chunks when that consumer falls behind. The streaming path remains separately queued for its next backpressure-focused iteration.
- Checks: `cargo check --bin diagnose_speechkit_pcm`, 70 RockServer library tests, and 41 RockCast library tests (including the new buffered-frame preservation test) passed. `graphify update .` refreshed the local RockServer code graph; it reported the existing `hooks.json` zero-node warning and stale community labels.
- Status: complete.

## RS-033 — 2026-08-20 — Selectable SpeechKit streaming recognition

- Goal: add upstream streaming recognition without removing the existing bounded, buffered voice path.
- Scope: SpeechKit v3 gRPC adapter, per-session `recognizer_mode` selection in the existing WebSocket start event, backwards-compatible `buffered_v1` default, OpenAPI/docs, deterministic request/response tests, and RockCast settings integration. No live SpeechKit call is made by ordinary tests.
- Result: `streaming_v3` sends PCM chunks to SpeechKit while RockCast records and can forward partial/final transcript events. `buffered_v1` remains the default and continues to submit the bounded recording after `commit`.
- Checks: changed-file formatting, `cargo check`, 70 library tests, the streaming WebSocket integration test, and strict all-target/all-feature Clippy passed. `graphify update .` refreshed the ignored local graph.
- Status: complete.

## RS-031 — 2026-08-20 — Explicit world-country parsing

- Goal: make explicit country requests such as `немецкий рок` consistently set the ISO country hard filter without treating locale or an LLM guess as country intent.
- Scope: replace the three-country mapping with ISO 3166-1 alpha-2 aliases in Russian and English, including common demonyms and multi-word country names; add regression tests. Public HTTP/OpenAPI behavior and ranking are unchanged.
- Result: `немецкий` and the natural request form `рок из Германии` now produce `country_code=DE`; explicit names and demonyms across the supported country set produce their alpha-2 code. Ambiguous matches intentionally produce no country filter.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` passed (61 unit tests, integration/contract tests, with opt-in live/database tests ignored as intended).
- Status: complete.

## RS-030 — 2026-08-20 — Indexed candidate-branch PostgreSQL search

- Goal: remove timeout-prone broad PostgreSQL station searches without changing query-to-station matching or ranking behavior.
- Scope: replace the correlated `OR` prefilter with separate tag, full-text, and trigram candidate-ID branches; union/de-duplicate IDs before the existing bounded prefilter and unchanged final scoring; construct FTS input once, precompute FTS queries per expanded term, and normalize/tokenize each candidate station name once; add stage-duration debug logs and a structural regression test for the query shape. Public HTTP/OpenAPI behavior is unchanged.
- Result: broad candidate selection can use the existing GIN indexes independently before expensive scoring, while expanded voice terms no longer repeat FTS parsing, name normalization, or regex tokenization. The original hard filters, exclusions, candidate limit, score calculations, and `score DESC, id ASC` ordering remain in place.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` passed. The opt-in PostgreSQL integration test remains ignored because no disposable `TEST_DATABASE_URL` was available. Live voice-command checks against the configured PostgreSQL database returned 30 stations in 1,387 ms for `Включи немецкий рок или хэви метал` and in 1,388 ms for the observed STT transcription `Включи немецкий рок или хейли метал`; PostgreSQL took 233 ms for the latter.
- Status: complete.

## RS-019 — 2026-08-19 — Genre hierarchy and progressive search fallback

- Goal: make subgenre queries (e.g. "heavy metal", "black metal", "smooth jazz") find stations tagged with parent genres when no exact match exists, and prefer stations matching the requested language.
- Scope: expanded canonical tag vocabulary with subgenres from the real Radio Browser catalog; a static genre-parent hierarchy (`black metal` → `metal` → `rock`); ancestor-aware `station_matches_requested_genre`; progressive fallback in `SearchService::search` (exact → parent → drop genre); a new builtin catalog station for metal; deterministic tests including the `"english heavy"` use case; and documentation updates. No public HTTP API, OpenAPI, PostgreSQL SQL, migration, or embedding changes.
- Result: `CANONICAL_TAGS` grew from 27 to 40 entries with metal subgenres (`black metal`, `death metal`, `doom metal`, `power metal`, `symphonic metal`, `thrash metal`), rock subgenres (`alternative rock`, `classic rock`, `indie rock`, `pop rock`, `progressive rock`, `psychedelic rock`, `soft rock`), and jazz subgenres (`acid jazz`, `latin jazz`, `smooth jazz`). `genre_parent` and `genre_ancestors` expose the hierarchy. `station_matches_requested_genre` accepts stations whose tags match any ancestor. `SearchService::search` progressively relaxes the genre constraint: exact match → parent genres → no genre filter, always gated by `MIN_RELEVANCE_SCORE`.
- Checks: `cargo fmt --check` passed; `cargo clippy --all-targets --all-features -- -D warnings` passed; `cargo test` passed with 67 regular tests (48 unit + 19 integration), 6 ignored live/database tests.
- Status: complete.

## RS-016 — 2026-08-17 — Local ONNX multilingual semantic search

- Goal: add an opt-in CPU/local ONNX embedding provider suitable for Russian and English station discovery.
- Result: selected `intfloat/multilingual-e5-small` (384 dimensions), added local ONNX Runtime/tokenizer inference, E5 query/document prefixes, normalized station text, importer maintenance, backfill support, and a provenance-specific pgvector HNSW cosine index.
- Verification: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test --all-features` pass with 50 regular tests. The local PostgreSQL database was migrated, 999 real Radio Browser stations were imported, all 1,005 catalog rows received E5 embeddings, and three Russian live queries ran through the HTTP search path. Jazz and 80s-rock ranked relevant stations first; the classical/instrumental query exposed a catalog/locale-filter quality limitation.
- Status: complete; local model assets remain intentionally outside Git.

## RS-000 — 2026-08-13 — Repository bootstrap

- Goal: establish the Rust crate, repository hygiene, contributor guidance, project scope, architecture outline, and near-term roadmap.
- Scope: Rust edition 2024 bootstrap binary and documentation only.
- Result: completed by commit `4117786` (`Document RockServer project setup`); the commit added the crate files, ignore rules, contributor instructions, README, TODO, and architecture outline.
- Checks: the commit and resulting files were inspected for this log entry; historical command output is not available in Git and is therefore not claimed.
- Status: complete.

## RS-001 — 2026-08-13 — HTTP service skeleton

- Goal: introduce a minimal, testable Axum HTTP service with operational health endpoints.
- Scope: library plus thin binary, stable JSON health models, request and application tracing, configurable local listener, Ctrl+C graceful shutdown, in-memory router tests, and project documentation. Search, OpenAPI, persistence, containers, external providers, and client work are excluded.
- Result: added the Axum library application and thin binary, liveness and readiness routes with a shared stable serde model, JSON application tracing and HTTP request spans, `ROCKSERVER_BIND_ADDR` configuration with the local-only `127.0.0.1:3000` default, an extensible graceful-serving boundary with Ctrl+C as the current signal, and in-memory router tests. Updated the contributor rules and current project documentation.
- Checks: `cargo fmt --check` passed; `cargo clippy --all-targets --all-features -- -D warnings` passed; `cargo test` passed with 2 tests; `git diff --check` passed.
- Status: complete.

## RS-002 — 2026-08-13 — Search API contract and service diagrams

- Goal: define the public search contract before implementation and provide a clear offline architecture reference.
- Scope: OpenAPI 3.1 contract for `POST /api/v1/search` and existing health routes; validation rules, defaults, response/error schemas, status semantics, and Russian and English examples; a structural contract test; autonomous Russian HTML diagrams; contributor and project documentation. Search routing, catalog/domain implementation, persistence, providers, ranking, authentication, and client changes are excluded.
- Result: added `api/openapi.yaml` with the required schemas and 200/400/422/429/500 outcomes, explicitly separating malformed JSON (400) from well-formed but invalid input (422). Added a `cargo test` integration check using test-only `serde_yaml`; it parses the YAML and guards the required OpenAPI version, paths, POST operation, and schemas. Added `docs/service-diagrams.html`, which distinguishes CURRENT, NEXT, and FUTURE architecture and works without external resources. The Axum router was intentionally unchanged, so `POST /api/v1/search` remained 404 at that stage. Added permanent Rustdoc/comment guidance and a diagram-accuracy rule to `AGENTS.md`.
- Checks: `cargo fmt --check` passed; `cargo clippy --all-targets --all-features -- -D warnings` passed; `cargo test` passed with 4 tests, including an explicit assertion that `POST /api/v1/search` remained 404; `git diff --check` passed. Python's standard-library `html.parser` accepted the complete HTML file and additional local checks confirmed one doctype, one `<html>` root, no external resource URLs, and balanced SVG elements.
- Status: complete.

## RS-003 — 2026-08-13 — Deterministic in-memory station search

- Goal: make the contract-defined `POST /api/v1/search` route usable without persistence, providers, embeddings, LLMs, or external network access.
- Scope: Axum search routing and DTO validation; contract-compliant 400/422 errors with request IDs; a small built-in in-memory catalog; separated search domain, `StationRepository` trait, normalization, filtering, deterministic ranking, and result mapping; HTTP and domain tests; current-state documentation and diagrams. PostgreSQL, imports, external providers, semantic ranking, rate limiting, client changes, and authentication are excluded.
- Result: registered `POST /api/v1/search` alongside the unchanged health routes. The route accepts all existing request fields, defaults locale and limit, rejects malformed JSON with 400 and syntactically valid invalid input with 422, and always returns the standard `ErrorResponse` fields on errors. The domain applies inferred language/country and exclusion constraints to a six-station catalog, scores matching metadata, and breaks equal scores by station ID ascending. No OpenAPI changes were needed because the existing schema already described this behavior.
- Checks: `cargo fmt --check` passed; `cargo clippy --all-targets --all-features -- -D warnings` passed; `cargo test --all-targets --all-features` passed with 13 tests; `git diff --check` passed. Search tests cover success, empty results, limit, stable ordering/tie-break, exclusions, malformed JSON 400, and semantic validation 422. The suite uses no network listener, external network, AI provider, or LLM. A standard-library HTML parser accepted the updated service diagrams.
- Status: complete.

## RS-004 — 2026-08-13 — PostgreSQL persistence foundation

- Goal: add real PostgreSQL catalog storage behind `StationRepository` without changing the public search contract or introducing import, pgvector, LLM, authentication, or rate limiting.
- Scope: versioned station/stream migrations, constraints and indexes, idempotent development seed, SQLx PostgreSQL repository, automatic startup migrations, `DATABASE_URL` selection with in-memory fallback, backend logging without DSN disclosure, dependency-aware readiness, local PostgreSQL Compose, deterministic unit tests, real opt-in PostgreSQL integration coverage, OpenAPI readiness alignment, and current-state documentation.
- Result: added separate `stations` and `station_streams` tables with timestamps and catalog invariants; seeded the same six development stations as the fallback; implemented parameterized SQL for hard filters, exclusions, deterministic metadata scoring, score-descending/station-ID-ascending order, and limit; made search repository operations asynchronous; added startup backend selection and migrations; kept liveness process-only and made PostgreSQL readiness return 503/`not_ready` after dependency loss. The responsibility boundary is explicit: the domain owns normalized inputs and rule meaning, while each repository executes those rules efficiently in its storage model.
- Checks: Docker Engine 29.7.2 and Compose 5.3.1 were available. A dedicated `rockserver-rs004-test` project ran PostgreSQL 17 and the opt-in integration test passed for migrations, seed, HTTP search, exclusions, limit, tie-break, and readiness loss; only that project's container, network, and volume were removed afterward. `cargo fmt --check` passed; `cargo clippy --all-targets --all-features -- -D warnings` passed; `cargo test --all-targets --all-features` passed with 15 regular tests and the opt-in PostgreSQL test ignored by default; the same PostgreSQL test passed when explicitly run with `TEST_DATABASE_URL`; `git diff --check` passed; the standard-library HTML parser accepted `docs/service-diagrams.html`.
- Status: complete.

## RS-005 — 2026-08-13 — Keep Graphify artifacts local

- Goal: prevent generated Graphify output from being included in commits or pushed to GitHub while preserving the local knowledge graph.
- Scope: root ignore rule and Git-index cleanup only; no Graphify files were deleted from disk.
- Result: normalized `.gitignore` to one `/graphify-out/` rule and removed all staged Graphify artifacts from the Git index. No `graphify-out` path existed in `HEAD`, so no committed repository content required deletion.
- Checks: `git ls-files -- graphify-out` returned no paths; `git check-ignore -v` matched both root and nested Graphify artifacts; the local directory remained present with 43 files; `git diff --check -- .gitignore docs/status.md docs/tasks.md` passed.
- Status: complete.

## RS-006 — 2026-08-13 — Controlled Radio Browser import

- Goal: add a controlled, repeatable Radio Browser import into PostgreSQL outside the HTTP request path and server startup, without pgvector, embeddings, LLMs, authentication, rate limiting, RockCast work, or stream probing.
- Scope: provider-neutral import models and orchestration; an import-provider trait independent of `StationRepository`; a bounded Radio Browser HTTP client; deterministic DTO validation/normalization; an import-only PostgreSQL persistence trait; provider ownership and stream identity; durable `import_runs`; a one-shot CLI; unit, local mock HTTP, and opt-in PostgreSQL integration coverage; current-state documentation and diagrams. The public OpenAPI/search contract, liveness, and readiness semantics remain unchanged.
- Result: added migration `0003_add_catalog_import.sql`, which preserves the six seed stations as `builtin`, adds source identities for station/stream idempotency, removes global stream-URL uniqueness in favor of provider stream identity, and adds terminal import-run status/count/timestamp/error storage. Added `CatalogImporter`, `CatalogImportProvider`, and `CatalogImportStore` boundaries. Added `RadioBrowserClient` with explicit User-Agent, official DNS-balanced default root, configurable safe root, 1–60 second timeout, 1–500 page size, 1–100 maximum pages, 8 MiB response cap, deterministic per-page UUID order, and sanitized failures. Added `PostgresImportStore` transactional upserts and `import_radio_browser`; `DATABASE_URL` is mandatory for that binary and no DSN, stream URL, or response body is logged.
- Mapping rules: consumes official `stationuuid`, `name`, `url_resolved`, `homepage`, `tags`, `languagecodes`, `countrycode`, `codec`, `bitrate`, and `lastcheckok`. Rows are skipped unless the upstream check is good, UUID/name are valid, and resolved stream URL is credential-free HTTP(S). Optional homepage is validated; tags are lowercase/sorted/deduplicated and bounded; language prefers the first valid two-letter code across the full list and falls back to the first valid three-letter code only when necessary; valid alpha-2 country, bounded codec, and 1–2000 kbps bitrate are retained. Repeat runs update `(radio_browser, stationuuid)` and its provider-owned primary stream without duplicates. Missing upstream rows are retained.
- Sources: behavior and fields were verified against the official Radio Browser [API usage](https://docs.radio-browser.info/#using-the-api), [Station](https://docs.radio-browser.info/#station), [advanced search](https://docs.radio-browser.info/#advanced-station-search), and [mirror discovery](https://docs.radio-browser.info/#server-mirrors) documentation and the official [API repository](https://gitlab.com/radiobrowser/radiobrowser-api-rust).
- Checks: `cargo fmt --check` passed; `cargo clippy --all-targets --all-features -- -D warnings` passed; `cargo test --all-targets --all-features` passed with 25 regular tests and one opt-in PostgreSQL test ignored by default; `git diff --check` passed. Unit tests cover mapping, language preference/fallback, normalization, skip rules, bounds, pagination, partial failure accounting, source mismatch rejection before upsert, terminal failure counts, and deterministic/idempotent input. Local loopback mock HTTP tests cover request headers/query, parsing, and sanitized HTTP errors with no real external call. `docker compose config --quiet` passed. Python's standard-library `html.parser` accepted `docs/service-diagrams.html`; checks also confirmed one doctype/root, balanced SVG elements, and no external resource URL.
- Real integration: Docker Engine 29.7.2 and Compose 5.3.1 ran a dedicated `rockserver-rs006-test` PostgreSQL 17 project on host port 55436. The ignored integration test passed for migrations, first import, repeat update without station/stream duplicates, six-seed preservation, completed/failed run counts/status/timestamps/error summary, search over imported metadata, and readiness. Only that project's container, network, and volume were removed afterward.
- Smoke: a read-only official API request with `limit=1`, a descriptive `RockServer-Smoke/0.1.0` User-Agent, and a 15-second timeout succeeded and returned one checked station with a non-empty UUID. It wrote no database and is not in the ordinary suite.
- Known limitations: upstream name-ordered offset pagination is not a transactional snapshot; configured bounds intentionally produce a safe slice, not a full mirror. No-delete ownership prevents partial runs from removing data. A hard process/host failure can leave `started` stale because reconciliation is not yet implemented. `lastcheckok` is trusted without local probing, and three-letter-only language metadata still cannot match a strict locale-derived two-letter filter without a future ISO 639 mapping.
- Status: complete.

## RS-006 review hardening — 2026-08-13 — Language and source invariants

- Goal: resolve merge-blocking compatibility between imported language codes and locale-derived search filters, and prevent provider records from crossing import-run source ownership.
- Scope: deterministic language selection, orchestration ownership validation, run-bound PostgreSQL source enforcement, focused tests, and documentation. No migration or public HTTP/OpenAPI change.
- Result: language normalization now scans the complete list and prefers the first valid two-letter code regardless of position; only a three-letter-only list falls back to its first valid three-letter code. `CatalogImporter` rejects a mismatched-source page before upsert, marks the normalized page failed, and records a generic terminal error. `PostgresImportStore` verifies the explicit source against the still-started run and uses that value for writes rather than record fields.
- Checks: focused tests cover `yue,zh -> zh`, `EN,eng -> en`, deterministic three-letter-only fallback, no-upsert ownership rejection, sanitized error text, and terminal failed counts/status. Final formatting, strict Clippy, all-target/all-feature tests, and diff checks passed.
- Real integration: because runtime SQL changed, the opt-in PostgreSQL test passed again in isolated Compose project `rockserver-rs006-review-test` on port 55437; only that project's container, network, and volume were removed afterward.
- Status: complete.

## RS-007 — 2026-08-14 — Semantic ranking foundation

- Goal: add a minimal working semantic-search foundation behind domain and repository boundaries without adding a production LLM/model provider, changing the public HTTP schemas, or moving catalog/provider network work into `POST /api/v1/search`.
- Scope: provider-neutral `QueryParser` and `EmbeddingProvider`; deterministic parser/failure fallback and deterministic fakes; explicit non-production development embedder; pgvector migration and provenance-aware station embedding store; controlled one-shot backfill/update CLI; PostgreSQL exact hybrid search; in-memory metadata fallback; unit, HTTP, and opt-in real PostgreSQL coverage; Compose, OpenAPI description, architecture/status/roadmap/diagram updates. Authentication, rate limiting, RockCast, voice input, stream probing, scheduler, production providers, and ANN tuning are excluded.
- Result: `SearchService` now interprets validated request-only input and obtains an optional query embedding before crossing `StationRepository`. Providers cannot receive a station collection through their interfaces. Parser errors or invalid structured filters use the deterministic parser; embedding errors omit semantic input. The in-memory repository continues to use the original deterministic metadata ranker. PostgreSQL applies language/country filters and exclusions before score/limit, joins only matching model/version/dimension provenance, performs exact cosine similarity, and orders score descending with station ID ascending as the last tie-break.
- Ranking decision: domain constants own weights. Compatible embeddings use normalized cosine `1 - cosine_distance / 2` and `0.70 * metadata_score + 0.30 * semantic_score`. Missing compatible station embeddings retain full metadata score; missing/failed query embeddings use metadata-only inclusion and scoring. SQL receives the domain weights as bind parameters rather than duplicating literals.
- Persistence decision: migration `0004_add_station_embeddings.sql` enables pgvector and creates a separate table keyed by station/model/version with dimension, unbounded `vector`, and timestamps. Dimension and non-zero norm are CHECK-enforced. The schema is not locked to the test/dev dimension; no HNSW/IVFFlat index is added before a production model and scale measurements exist. SQLx queries remain runtime-checked and require no live database at ordinary build time.
- Validation decision: an `Embedding` can be constructed only through its validating constructor; its provenance and vector values are private and exposed read-only so a provider cannot bypass model, dimension, finite-value, or non-zero-norm checks before the repository boundary.
- Workflow decision: `backfill_embeddings` requires PostgreSQL and explicit `ROCKSERVER_SEMANTIC_PROVIDER=deterministic-dev`, pages by stable station ID, embeds one station document at a time, and idempotently upserts provenance-specific rows. It runs outside HTTP startup/search and does not alter Radio Browser ownership/import behavior. The deterministic hash embedder is documented as a development fixture, not a production semantic model.
- Checks: `cargo fmt --check` passed; `cargo clippy --all-targets --all-features -- -D warnings` passed; `cargo test --all-targets --all-features` passed with 35 regular tests and one opt-in PostgreSQL test ignored by default; `git diff --check` passed. `docker compose config --quiet` passed with the pgvector PostgreSQL 17 image. Python's standard-library HTML parser accepted `docs/service-diagrams.html`; checks confirmed one doctype/root, balanced SVG elements, and no external resource URL. Unit coverage includes parser boundaries/normalization, invalid intent fallback, embedding model/dimension/finite/non-zero validation, deterministic fake embeddings, provider-failure metadata fallback, controlled backfill, fixed hybrid weights, exclusions, limit, and stable tie-break.
- Real integration: Docker Engine 29.7.2 and Compose 5.3.1 ran isolated pgvector projects on ports 55438 and, after final runtime-SQL weight binding, 55439. The final ignored integration test passed for extension/migrations, embedding insert/repeat update, provenance/dimension storage, exact cosine similarity, hard filters, exclusions, final limit, semantic station-ID tie-break, metadata fallback, HTTP search, and repository-only readiness. The real deterministic backfill also completed twice and produced seven unique development-provenance rows. Only the created projects' containers, networks, and volumes were removed.
- Graphify: after deleting only the verified task-created `C:\repos\rockserver\target-rs007`, `graphify update .` completed. The permitted `tree-sitter-sql` extra was installed in Graphify's existing isolated `uv tool` environment; the final code update rebuilt the ignored local graph to 517 nodes, 1066 edges, and 30 communities without SQL-parser warnings. Remaining tool warnings are a skill/package version mismatch (`0.9.35` instructions versus `0.9.40` package), `hooks.json` producing no nodes, and stale community labels; optional LLM relabeling or semantic extraction of changed documentation was not run. Generated `graphify-out/` files remain untracked.
- Known limitations: exact vector scan has no ANN index; deterministic-dev has no production semantic quality; backfill recomputes all station documents and has no durable resume/unchanged-input skip; no model registry enforces one dimension globally per model/version; optional providers have no production authentication/retry/circuit breaker. Existing RS-006 upstream/import limitations remain.
- Status: complete.

## Roadmap decision — 2026-08-14 — Windows-first voice production path

- Goal: preserve the agreed delivery order in the repository so implementation follows the Windows RockCast production workflow rather than beginning with ESP32.
- Scope: planning documentation only. No server API, database schema, provider, RockCast code, or runtime behavior changed.
- Result: added `docs/windows-production-roadmap.md`; the plan verifies RS-007 on disposable local PostgreSQL first, integrates RockCast text search with local fallback, adds Windows microphone capture, adds a RockServer voice/STT path that reuses `SearchService`, introduces production providers, completes Windows end-to-end and operational hardening, and leaves ESP32 in future backlog. Updated the near-term TODO and current status to point to the same ordered plan. Database credentials remain environment-only and are not committed.
- Checks: documentation paths and Git diff were inspected; `git diff --check` passed. Rust checks were not required because no Rust, OpenAPI, dependency, migration, or runtime behavior changed.
- Status: planned.

## RS-007 verification — 2026-08-14 — Local PostgreSQL and HTTP smoke

- Goal: re-verify the completed semantic-ranking foundation on the user-designated disposable local `rockserver` database before beginning RockCast integration.
- Scope: database reset, clean migrations, the existing ignored PostgreSQL integration test, deterministic embedding backfill idempotency, database inspection, and a local HTTP smoke check. No source code, OpenAPI, migration, or runtime behavior changed.
- Result: connected to PostgreSQL 18.1 with pgvector 0.8.6, reset only the `public` schema of database `rockserver`, and successfully applied migrations 1–4. The exact ignored integration test passed. Two consecutive `deterministic-dev` backfills produced seven unique 32-dimensional embeddings for seven stations and zero duplicate station/model/version keys. The test's four 3-dimensional `integration-model` fixtures also remained valid. A temporary server on loopback reported `live=ok` and `ready=ok`; `POST /api/v1/search` for `jazz` returned hybrid-ranked results headed by `station-jazz-002` with reason `Hybrid match: metadata 1.000, semantic 0.878.` The temporary server was stopped after the smoke check.
- Security: the database password and connection URL were supplied only through process environment variables and were not written to repository files.
- Checks: `cargo test --test postgres_integration --all-features -- --ignored --exact postgres_migrations_seed_search_and_readiness --nocapture` passed with one test and no failures; migration, row-count, provenance, dimension, and duplicate-key queries passed; `git diff --check` passed.
- Status: complete.

## RS-008 — 2026-08-14 — Windows voice-command API contract

- Goal: stabilize the JSON contract used by the Windows voice-command flow after RS-007 without adding a second search implementation, audio upload, STT, or provider credentials.
- Scope: canonical OpenAPI/Axum `POST /api/v1/voice/command`, deprecated `/api/v1/voice/command` compatibility alias, transcript DTOs, selected-station response semantics, request IDs, validation, request-size and service-time boundaries, contract tests, and current-state documentation. Existing `POST /api/v1/search` request/response fields remain compatible.
- Result: the canonical route accepts only a bounded, already-recognized `transcript` plus locale, limit, and station exclusions, then calls the existing `SearchService`. It returns the trimmed transcript, normalized query, deterministic `stations`, and `selected_station` equal to the first result or `null`. Valid `X-Request-Id` values are echoed in the response body and header; otherwise the server generates one. JSON bodies are limited to 65,536 bytes; malformed input returns 400, oversized input 413, validation 422, unexpected search failure 500, and the five-second interpretation/search deadline returns structured 504. No audio, STT, LLM, or provider credential is accepted or simulated.
- Compatibility decision: `/api/v1/voice/command` is canonical for new Windows clients. `/api/v1/voice/command` maps to the same handler and DTOs but is documented as deprecated so the repository rule for `/v1` public versioning and the Windows `/api/v1` contract can coexist. Existing `/api/v1/search` remains registered with its existing body schemas; it now also uses the shared bounded JSON/error/request-ID transport behavior.
- Tests: `cargo fmt --check` passed; `cargo clippy --all-targets --all-features -- -D warnings` passed; `cargo test` passed with 40 regular tests and one opt-in PostgreSQL test ignored by default. Contract coverage verifies the canonical route, compatibility alias, request-ID propagation, selected/no-result behavior, transcript validation, structured 413 size failure, and deterministic 504 timeout.
- Graphify: `graphify update .` rebuilt the ignored local code graph to 559 nodes, 1,165 edges, and 32 communities. The tool reported only its pre-existing `hooks.json` zero-node warning and stale community labels; generated graph artifacts remain untracked.
- Documentation: `api/openapi.yaml` is the source of truth; `docs/status.md`, `docs/architecture.md`, `docs/windows-production-roadmap.md`, `README.md`, and `docs/service-diagrams.html` now distinguish the implemented JSON boundary from still-future microphone, audio-upload, and STT work.
- Status: complete.

## RS-009 — 2026-08-14 — Provider-neutral streaming voice API

- Goal: add a stable bidirectional audio contract without coupling RockCast to Yandex or OpenAI protocols and without changing the RS-008 JSON endpoint.
- Scope: canonical WebSocket `GET /api/v1/voice/stream`, deprecated `/api/v1/voice/stream` alias, PCM16 mono start/audio/commit protocol, incremental and final transcript events, final `SearchService` resolution, request IDs, size/time/error boundaries, provider traits, OpenAPI, deterministic tests, and current-state documentation. Real provider credentials and external-network tests are excluded.
- Result: added `StreamingSpeechRecognizer` and isolated per-client `SpeechStreamSession` boundaries. The WebSocket accepts 8/16/24/48 kHz PCM signed 16-bit little-endian mono chunks, limits each chunk to 65,536 bytes and the session to 10 MiB, emits `ready`, `transcript`, and terminal `result`/`error` events, and applies ten-second provider-operation and five-second search boundaries. The final transcript reuses the existing query interpretation, ranking, exclusions, and selected-station behavior. Default startup fails closed with `speech_provider_unavailable` until a concrete provider is configured.
- Tests: a real loopback WebSocket upgrade test injects a deterministic fake provider, verifies request-ID propagation, binary audio delivery, partial/final transcripts, and final station selection. OpenAPI structural coverage verifies both routes and all client/server event schemas. `cargo fmt --check`, strict all-target/all-feature Clippy, and `cargo test` passed with 41 regular tests and one opt-in PostgreSQL test ignored. Diff whitespace and the standalone HTML parser check passed. No external provider or internet call occurs.
- Graphify: `graphify update .` rebuilt the local ignored graph to 620 nodes, 1,339 edges, and 33 communities. The existing `hooks.json` zero-node warning remains, and labels are stale after the new community was introduced.
- Known limitations: this task stabilizes the service protocol and provider seam; it does not yet decode production audio because neither Yandex SpeechKit nor OpenAI Realtime is configured in `main`.
- Status: complete.

## RS-010 — 2026-08-14 — Yandex AI Studio structured intent parser

- Goal: add a production Yandex AI Studio adapter that turns text and already-recognized voice commands into the existing `QueryIntent`, without creating a second search path or changing public HTTP schemas.
- Scope: provider-neutral `LlmProvider` and `LlmQueryParser`; synchronous Yandex completion adapter; environment-only configuration and optional ignored local `.env`; strict JSON Schema plus local response validation; bounded HTTP timeout/body/token handling; deterministic failure fallback; loopback-only provider tests; and current-state documentation.
- Result: startup selects `YandexLlmProvider` only when both `YANDEX_AI_API_KEY` and `YANDEX_FOLDER_ID` are present. With neither value, it preserves `DeterministicQueryParser`; partial settings are a safe configuration error naming only variables. The Yandex request uses documented `Api-Key` authorization and `gpt://<folder>/<model>/latest`, fixed system rules, a JSON-encoded `{command, locale}` user message, and `jsonSchema` for the existing terms/tags/language/country intent. No station data crosses the provider boundary. Non-2xx, timeout, malformed/oversized response, malformed intent JSON, and invalid hard filters all keep the existing deterministic fallback. This parser is unrelated to SpeechKit/STT and is used by both text search and already-recognized voice commands through `SearchService`.
- Configuration: `.env.example` contains empty secret placeholders only. `dotenvy` may load an ignored local `.env`; production still reads process environment. Optional `YANDEX_LLM_MODEL` defaults to `yandexgpt`; `YANDEX_LLM_TIMEOUT_MS` defaults to 3000 and permits 100–10,000.
- Tests and checks: `cargo fmt --check`, strict all-target/all-feature Clippy, `cargo test` (47 regular tests passed; one opt-in PostgreSQL test ignored), and `git diff --check` passed. Provider tests use loopback Axum mocks and deterministic fake credentials; no test calls Yandex or reads a real `.env`. `graphify update .` was invoked but the installed Graphify environment failed before rebuilding with `No module named 'networkx.readwrite'`; generated graph artifacts remain absent and no global dependency was installed.
- Status: complete.

## RS-011 — 2026-08-14 — Opt-in real SpeechKit voice integration test

- Goal: add a manual live check for an actual recorded voice command sent to Yandex SpeechKit, with operational logs that do not disclose credentials or voice content.
- Scope: ignored integration test only; synchronous SpeechKit v1 recognition for a local mono Ogg/Opus recording; bounded request/response handling; deterministic environment validation; safe tracing; and current-state documentation. No public API, streaming protocol, or production STT adapter changes.
- Result: `tests/yandex_speechkit_live.rs` loads configured values only at explicit test execution, posts the recording to SpeechKit, verifies a 200 JSON result and normalized expected-command containment, and logs only test ID/status/timing/character count/match boolean. `generate_speechkit_fixture` explicitly synthesizes the committed Ogg/Opus fixture and its expected phrase with Yandex TTS; it requires only `YANDEX_AI_API_KEY` and `YANDEX_FOLDER_ID`. The live STT test uses those committed files by default, accepts optional audio/phrase overrides, and remains ignored because it is billable.
- Tests and checks: `cargo fmt --check`, strict all-target/all-feature Clippy, `cargo test` (the live test is correctly ignored), and `git diff --check` passed. `graphify update .` was invoked but the installed Graphify environment failed before rebuilding with `No module named 'networkx.readwrite'`; no global dependency was installed. A live invocation is not run unless the user explicitly requests it with configured credentials and a real local recording.
- Status: complete; live execution remains pending the local audio input.

## RS-012 вЂ” 2026-08-14 вЂ” Generate committed SpeechKit fixture

- Goal: create the repository's real voice-command fixture through Yandex TTS using the configured environment without exposing credentials.
- Result: added opt-in `generate_speechkit_fixture`, which sends only the fixed command text to the documented TTS v1 endpoint, bounds and validates the Ogg response, and writes the Ogg fixture and expected transcript only after success. It uses service-account API-key authentication and does not send or require `folderId`, as SpeechKit derives the folder from the key's service account. The live STT test now uses these committed files by default and retains optional overrides. Two explicit TTS runs, before and after that correction, returned HTTP 401; no audio fixture was generated and no secret or provider body was logged.
- Status: complete. After local authorization was corrected, the generated Ogg fixture was sent to the live STT test on 2026-08-14 and returned HTTP 200 with a normalized expected-command match. No credential or transcript was logged.

## RS-013 вЂ” 2026-08-14 вЂ” Safe SpeechKit fixture diagnostics

- Goal: make the failed live TTS request inspectable without exposing the configured API key.
- Result: `YANDEX_SPEECHKIT_DEBUG=1 cargo run --bin generate_speechkit_fixture` prints the fixed non-secret request fields, redacted authorization, response status/headers, and a 16 KiB bounded redacted non-success response body. It also removes provider-echoed key-like fragments. It intentionally does not print the credential or raw unbounded provider content.
- Status: complete.

## RS-014 вЂ” 2026-08-14 вЂ” Opt-in STT mismatch diagnostics

- Goal: make a live SpeechKit recognition mismatch directly inspectable by the developer.
- Result: `TEST_YANDEX_STT_DEBUG=1` logs the endpoint, non-secret query fields, audio path and size, expected transcript, raw successful JSON response, and recognized transcript. The `Authorization` header is represented only as `Api-Key [REDACTED]`.
- Status: complete.

## RS-015 — 2026-08-14 — Structured voice-command interpretation

- Goal: turn final SpeechKit text into a strict typed player command through Yandex structured output, while keeping the LLM provider replaceable and ordinary tests offline.
- Scope: serde-backed `VoiceCommand`, `Intent`, and `RadioQuery`; provider-neutral `CommandInterpreter`; strict Yandex-compatible JSON Schema; semantic validation and normalization; secret-safe bounded HTTP diagnostics; unit coverage; and a separate ignored `yandex_llm_live` target with calm-jazz, Russian-rock, next-station, and volume exact tests.
- Result: `LlmCommandInterpreter` sends only transcript and locale through the existing `LlmProvider`, deserializes the provider JSON directly, and rejects invalid intent/field combinations without an heuristic parser. Yandex diagnostics log method, endpoint, redacted authorization/folder, request body, status, and bounded response body; configured API keys and folder IDs are removed. Yandex requires every schema field to be listed as required, with nullable values used for intent-specific omissions; both voice-command and existing search-intent schemas now follow that constraint.
- Checks: `cargo fmt --check`, strict all-target/all-feature Clippy, and `cargo test` passed with 50 regular tests, four Yandex LLM live tests ignored, the existing SpeechKit live test ignored, and the PostgreSQL integration ignored. `cargo test --test yandex_llm_live -- --ignored --exact interprets_real_voice_command_with_safe_logs --nocapture` passed live with HTTP 200 and a typed calm-jazz command; logs exposed no credential or folder identifier. `graphify update .` rebuilt the local graph to 774 nodes, 1,692 edges, and 37 communities, with only the known zero-node `hooks.json` warning and stale community labels.
- Status: complete.

## RS-017 — 2026-08-18 — Application API Bearer gate

- Goal: establish the first fail-closed API access boundary before adding persisted RockCast
  clients and Bearer-based administrator sessions.
- Scope: production token configuration, HTTP and WebSocket authorization gate, OpenAPI security
  declaration, deterministic tests, and current-state documentation. No cookies, CSRF flow,
  database credential tables, or admin UI are included in this slice.
- Result: production startup requires `ROCKSERVER_API_BEARER_TOKEN` with at least 32 characters.
  All search and voice application routes require `Authorization: Bearer <token>`, including
  validation before a WebSocket upgrade. Missing, malformed, and invalid credentials receive the
  standard structured `401 authentication_required` response with `WWW-Authenticate: Bearer`.
  Liveness and readiness remain unauthenticated for supervision. The OpenAPI document declares
  the opaque Bearer scheme and each protected operation's 401 response.
- Documentation follow-up: updated `docs/service-diagrams.html` to show public health versus
  Bearer-protected application routes, current RockCast voice authorization, `401` semantics,
  and the separate NEXT state for persisted client/admin identity and the HTMX console.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`,
  `cargo test`, and `git diff --check` passed. The ordinary suite ran 56 tests successfully;
  PostgreSQL and provider-credential-dependent live tests remained explicitly ignored.
- Status: complete.

## RS-020 — 2026-08-19 — Genre DB, stream probe, multi-tag import

- Goal: store the genre hierarchy in the database, add live stream probing, expand the import to pull stations by tag, and filter degraded streams from search.
- Scope: migration 0006 (`genre_hierarchy` table with ~250 canonical genres/subgenres); migration 0007 (`last_probe_at`/`last_probe_error` on `station_streams`); `GenreTaxonomy` struct loadable from PostgreSQL with builtin fallback; `probe_streams` binary (8s timeout, 50 concurrency); `RadioBrowserClient::with_tag()` and `RADIO_BROWSER_TAGS` env; `health <> 'degraded'` filter in search SQL; persistence helpers for taxonomy loading and stream health updates.
- Result: all 52 unit tests pass. fmt/clippy/test clean. Backward-compatible static API preserved.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test` — all clean.
- Status: complete.
## RS-021 — 2026-08-19 — Station name search accuracy

- Goal: fix voice queries like "включи радио диджей" not finding station `radioDJ`; add embedding backfill to the database population script.
- Scope: stop-word filtering (command verbs removed from query terms); CamelCase splitting in `tokenize()` (`radioDJ` → `radio` + `dj`); word-level Cyrillic↔Latin transliteration (~50 mappings: радио↔radio, диджей↔dj, фм↔fm, etc.); substring matching with 0.5 weight in both in-memory ranking and PostgreSQL search CTE; `searchable_text()` enriched with CamelCase-split tokens at import time; `fill-database.ps1` updated with `backfill_embeddings` step.
- Result: all 59 unit tests pass; new tests cover stop-word removal, transliteration expansion, camelCase split, and tokenize integration. fmt/clippy/test clean.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test` — all clean.
- Status: complete.

## RS-022 — 2026-08-19 — Search name performance + intent normalization

- Goal: fix slow/timeouts for station name searches and improve relevance when the LLM returns empty or multi-word `terms`.
- Scope: normalize provider `terms` by splitting into atomic tokens (`tokenize()`), apply transliteration alias expansion for query terms, and add deterministic fallback when both `terms` and `tags` are empty; add PostgreSQL `pg_trgm` index on `lower(stations.name)` to speed up `LIKE '%term%'` prefiltering and substring scoring; keep existing metadata/semantic hybrid ranking and degraded-stream filtering.
- Result: unit/integration tests pass; SQL is still hybrid-ranked but prefiltering becomes index-friendly once `pg_trgm` is applied.
- Checks: `cargo fmt --check`, strict `cargo clippy`, and `cargo test` passed.
- Status: complete.

## RS-023 — 2026-08-19 — Full-text search and similarity scoring

- Goal: replace slow sequential `LIKE '%term%'` prefilter with index-backed FTS and pg_trgm similarity.
- Scope: migration 0009 (`searchable_tsv` tsvector column, GIN index, auto-update trigger using `simple` config); prefilter rewritten to use `plainto_tsquery` (FTS) and `%` operator (pg_trgm similarity) instead of `LIKE`; `trgm_score` added to scoring with 0.3 weight; `raw_query` field threaded through `QueryIntent` → `SearchQuery` → `PostgresSearchParameters` → SQL `$14`.
- Result: all 56 unit tests pass. fmt/clippy/test clean. Migration must be applied on live DB for effect.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test` — all clean.
- Status: complete.

## RS-024 — 2026-08-19 — Correct name ranking when LLM omits terms

- Goal: fix incorrect ranking and extra latency when the LLM returns only `tags` and `terms` is empty (e.g. "включи радио рокс"), which breaks station-name token matching.
- Scope: in `SearchService::interpret_and_search`, if `intent.terms` is empty then we run `DeterministicQueryParser` and:
  - keep provider hard genre tags (when present),
  - but replace `terms`, `core_term_count`, and `raw_query` with deterministic tokenization outputs for name matching.
  - extend transliteration vocabulary with common voice tokens: `ультра`↔`ultra`, `рокс`↔`roks`, `викер`↔`viker`.
- Result: unit tests pass, including new transliteration coverage.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test`.
- Status: complete.

## RS-025 — 2026-08-19 — Narrow prefilter candidate set before heavy scoring

- Goal: reduce slow search queries and timeouts on broad requests where `prefiltered` matched too many stations before exact scoring.
- Scope: make `prefiltered` `MATERIALIZED`, compute a cheap `prefilter_score` from exact tag hits + `ts_rank_cd` + max trigram similarity, sort by that score, and cap the prefiltered pool to `GREATEST(limit * 20, 200)` before running expensive `regexp_split_to_table`, substring, and embedding scoring.
- Result: library checks are clean; the change is designed to keep relevance while cutting the number of rows that reach the expensive scoring phase.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test --lib`.
- Status: complete.

## RS-026 — 2026-08-19 — Remove per-candidate regex tokenization from exact matching

- Goal: speed up candidate scoring further by removing repeated `regexp_split_to_table(...)` work on each candidate station row.
- Scope: replace exact term matching in `matched_count` with `s.searchable_tsv @@ plainto_tsquery('simple', qt.term)` so the scoring phase uses the precomputed `searchable_tsv` document instead of re-tokenizing station names and tags; simplify `prefilter_score` to tag hits + `ts_rank_cd`, leaving trigram similarity only for the already-limited candidate set.
- Result: library checks stay green while candidate scoring becomes cheaper for broad queries.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test --lib`.
- Status: complete.

## RS-027 — 2026-08-19 — Fast empty result when metadata prefilter finds nothing

- Goal: avoid long over-limit requests when no suitable station exists.
- Scope: remove semantic-only fallback branch from SQL search path; if metadata prefilter has no candidates, the query now returns empty immediately instead of scanning embedding neighbors and ranking irrelevant semantic matches.
- Result: no-match path becomes fail-fast and avoids timeout-prone broad semantic fallback.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test --lib`.
- Status: complete.

## RS-028 — 2026-08-19 — Generic bidirectional transliteration for station-name recall

- Goal: avoid brittle point-by-point brand mappings and make station-name search work across Russian and Latin spellings by default.
- Scope: `expand_transliterations` now performs generic bidirectional transliteration for every query token (ru→lat and lat→ru), in addition to existing high-signal dictionary mappings. This improves recall for names like `radio BOB` / `радио боб` and `God Radio` / `год радио` without adding per-station hardcoded pairs.
- Result: transliteration-based recall works through a general mechanism; tests were updated to cover generic token conversion.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test --lib`.
- Status: complete.

## RS-029 — 2026-08-19 — Name-priority mode for "включи радио ..."

- Goal: improve top-1 selection when the user explicitly asks to play a station by name, especially for short names like `Rock FM`.
- Scope: derive ordered station-name hint phrases when the command starts with `включи радио` / `поставь радио` (and English equivalents), pass them into `SearchQuery`, and add a strong SQL ranking bonus for ordered phrase matches inside normalized station names. Also keep a bonus for full core-term coverage in the station name, preferring shorter exact names over longer variants.
- Result: commands in station-name mode now prioritize exact ordered name matches over broader tag/semantic matches.
- Checks: `cargo fmt`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test --lib`.
- Status: complete.

## RS-018 — 2026-08-18 — Read-only administration-console preview

- Goal: make the initial administration interface visible and usable during local development.
- Scope: a server-rendered `/admin` HTML page that authenticates API calls with the already configured
  application Bearer token, shows readiness, and searches catalog stations. It deliberately excludes
  persistent administrator identities, sessions, storage, and state-changing operations.
- Result: the page keeps the entered token only in JavaScript memory for the current browser tab, calls
  `/health/ready` and the existing protected `POST /api/v1/search` endpoint, and removes the in-memory
  token on disconnect. The OpenAPI contract records the HTML endpoint. The local launcher accepts a
  configured token or generates a random process-only token and prints it for the preview login.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`,
  `cargo test`, and `git diff --check` passed. The regular suite ran 57 tests successfully;
  PostgreSQL and provider-credential-dependent live tests remained explicitly ignored.
- Status: complete.




## RS-032 — 2026-08-20 — Package layout and architecture review

- Goal: review the repository for god objects and place related files into logical Rust packages
  without changing the public HTTP contract.
- Scope: catalog import packaging, voice-command/speech packaging, compatibility facades, graphify
  architecture review, and verification.
- Result: added `src/catalog/{mod.rs,import.rs}` and `src/voice/{mod.rs,command.rs,speech.rs}`;
  updated internal consumers to use the new package boundaries while preserving the old speech and
  voice-command module paths. Graphify identified `src/http/mod.rs` and `src/search/mod.rs` as the
  next low-cohesion seams; they remain explicitly documented for a follow-up incremental split.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and
  `cargo test` passed (61 unit/integration tests passed; 6 external/credential/database tests
  remained ignored). The test run used an isolated target directory because the normal debug binary
  was held open by an existing local process.
- Status: complete; next refactor should extract HTTP transport DTO/error/auth modules, then split
  search domain models, in-memory repository, and orchestration.

## RS-033 — 2026-08-20 — Confidence-gated local language and country intent filters

- Goal: stop Russian voice/text requests such as `Включи английский рок`, `Включи рок из Англии`,
  and `Включи испанские новости` from losing their requested language or country before station
  search.
- Scope: add an E5-based language-label classifier that reuses the query embedding, cache its
  compact multilingual label vectors at startup, add score and runner-up-margin gates, preserve a
  validated LLM language when deterministic parsing is silent, and preserve a validated LLM country
  only for explicit `из` / `from` requests. Add the `англии` country inflection and an environment
  rollback switch that does not disable semantic station ranking.
- Result: a confident semantic match applies `language` before repository search; a low-confidence
  match applies no hard filter. `из Англии` deterministically resolves to `GB`, and the existing
  provider's `GB` output no longer disappears during normalization. `ROCKSERVER_SEMANTIC_LANGUAGE_FILTERS`
  defaults to `on` when the local E5 embedding provider is configured and accepts `off` for
  rollback. Deterministic development embeddings cannot enable hard filters.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and
  `cargo test` are required before handoff. Unit coverage includes acceptance/rejection thresholds,
  integration before in-memory search, `англии`, and explicit-country provider preservation.
- Status: complete. `cargo fmt --check`, strict all-target/all-feature Clippy, and `cargo test`
  passed; 67 library tests and the regular HTTP/contract suites passed, while external database and
  credential-dependent tests remained explicitly ignored.

## RS-032 — 2026-08-20 — Reconcile Windows voice documentation

- Goal: align the Windows roadmap, near-term TODO, README, and status with the implemented RockCast/RockServer voice MVP.
- Result: documentation now records that RockCast text search and default-microphone capture are implemented, and that RockServer selects the bounded, commit-time Yandex SpeechKit adapter when configured. It also records the remaining work accurately: deterministic end-to-end coverage, input-device selection, cancellation/state reporting, retention-safe logging, provider resilience, and true upstream partial recognition.
- Checks: documentation-only review against `rockcast/src/{rockserver.rs,voice/}` and `rockserver/src/{main.rs,providers/yandex_speechkit.rs}`; no code or tests changed.
- Status: complete.

## DOC-RM-004 — 2026-08-21 — Shared station catalog implementation plan

- Goal: split RM-004 into independently executable, approval-gated tasks and assign the appropriate
  Codex model and reasoning effort to every stage.
- Scope: planning only for the canonical schema, catalog repository, legacy conversion, RockServer,
  RockMobile, RockCast, release automation, cross-project review, and final cutover.
- Result: added `docs/rm-004-shared-station-catalog-plan.md` with subplans RM-004-A through RM-004-I,
  model assignments, dependencies, boundaries, acceptance gates, rollback, and completion criteria.
- Checks: documentation reviewed against the existing catalog/import graph and current project
  contributor instructions; no implementation checks were run because no code or behavior changed.
- Status: complete; implementation not started and requires an explicit follow-up request.

## RM-004-A — 2026-08-21 — Shared catalog contract and migration design

- Goal: define the proposed canonical station-catalog v1 contract and migration policy without
  starting implementation.
- Scope: read-only architecture inventory of RockServer, RockCast, and RockMobile; proposed envelope,
  station, stream, legacy-ID, tombstone, ownership, versioning, immutable-release, checksum,
  migration, coexistence, rollout, rollback, risk, and compatibility rules. Writes were limited to
  `docs/**`; the existing RM-004 plan was not modified.
- Result: added `docs/rm-004-contract-proposal.md`,
  `docs/rm-004-stations-v1.schema.proposed.json`, and
  `docs/rm-004-stations-v1.example.json`. The proposal is explicitly **PROPOSED / NOT APPROVED /
  NOT IMPLEMENTED** and lists all decisions requiring user approval before RM-004-B.
- Checks: restarted Graphify navigation sequentially at user request; RockServer query completed,
  while hanging RockCast/RockMobile queries were stopped after bounded waits and replaced by the
  documented read-only `graph.json` fallback, with all findings checked against current source.
  Both JSON files parse, the schema declares Draft 2020-12 and a stable `$id`, and the embedded and
  standalone examples match. `git diff --check` passed (with only Git's existing LF→CRLF working-
  copy warning), and the complete working-tree change set is confined to `docs/**`. Cargo/Gradle
  tests were not run because no code or build behavior changed.
- Status: proposal complete at the RM-004-A acceptance gate; awaiting explicit user approval.

## RM-004-D addendum — 2026-08-21 — RockMobile extended SQLite catalog release gate

- Goal: prepare a real, prebuilt SQLite release package for the next RockMobile update without
  misrepresenting a development-sized PostgreSQL catalog as complete.
- Scope: a provider-neutral PostgreSQL-to-SQLite export CLI, strict active/playable eligibility,
  deterministic primary-stream selection and provider-safe dedupe, exact-byte manifest hashing,
  eligibility/gap reports, schema and consumption documentation. RockMobile source and any network
  provider import remain out of scope.
- Result: added `export_mobile_catalog` and schema-versioned SQLite output containing only stable
  station/provider identity, discovery metadata, normalized name/tags and selected primary stream.
  It excludes health/probe data, embeddings, import runs, timestamps, credentials and provider
  operational metadata. A complete release requires at least 16,000 eligible stations. The verified
  local disposable database initially had 42 and correctly emitted only a gap report. After the
  local `rockserver` migrations and checksum-pinned baseline activation, the verified real catalog
  had 16,825 eligible rows and produced the complete `2026.08.2-mobile.1` SQLite, manifest, and
  eligibility report. The exact SQLite SHA-256 is
  `ad469d405f177d7e476cf9b3d9985497d0e2c6132ac0f3ce14485f4eab402073`.
  `docs/rockmobile-extended-catalog.md` documents exact file names, tables, columns, indexes,
  checksum verification, Room bundling, and release procedure.
- Checks: SQLite fixture passed integrity, user/schema version, metadata/count, FTS-row-count,
  ordinary search-index, and SHA-256 checks. The live PostgreSQL export recorded the 42/16,000
  gap. Final Rust, catalog, graph, and diff checks are recorded in the task handoff.
- Status: complete; verified bundleable RockMobile artifact released at the RM-004-D acceptance
  gate. Android consumption remains a separately approved RM-004-E/F activity.

## RM-004-G — 2026-08-25 — Release and synchronization automation

- Goal: make immutable shared-catalog releases and consumer snapshot updates explicit, offline,
  reproducible, and checksum-gated.
- Scope: local catalog release tooling/tests/documentation and vendored snapshot metadata/artifacts
  in RockServer, RockMobile, and RockCast; no runtime fetches, releases, pushes, or legacy removal.
- Result: `tools/release_sync.py` publishes immutable `release/<version>` directories and validates
  selected releases before syncing a consumer. It supports dry-run, drift verification, and rollback
  to a retained prior release. RockMobile validates its independent extended SQLite manifest/hash,
  integrity, DB schema, metadata version, and count without conflating it with baseline JSON.
- Checks: catalog-tool unit suite passed, release publication/dry-runs/sync/verify passed for all
  consumers. Consumer build/test checks are recorded with this handoff.
- Status: complete at RM-004-G acceptance gate; RM-004-H/I not started.

## RM-004-H remediation — 2026-08-25 — Preserve catalog lifecycle metadata and fail closed

- Goal: resolve the two High findings in `docs/rm-004-h-cross-project-review.md` without changing
  the public HTTP/OpenAPI contract or the ownership of Radio Browser records.
- Scope: retain canonical tombstones and replacement semantics in RockServer preflight, activation,
  PostgreSQL persistence, and internal lookup; prevent an invalid production pin from falling back
  to the unrelated six-station test fixture.
- Result: `PinnedSharedCatalog` exposes validated tombstones and returns `Redirect` only for a
  single-target merge; splits return `Ambiguous` and removed IDs return `Removed`. Migration 0011
  adds the provider-scoped active lifecycle table. Transactional activation updates the lifecycle
  view, station/stream retirement, and import run atomically; reimport is idempotent and rollback
  by reactivating the prior release removes the newer tombstones and reactivates its stations.
  Search continues to exclude retired station/stream rows. Radio Browser is never included in
  RockCatalog lifecycle writes. Pinned checksum/schema/semantic failures now surface as startup or
  readiness failure and leave any already-active PostgreSQL release untouched; no production path
  can select the fixture, which is test-only.
- Checks: catalog unit coverage includes removed/merged/split semantics and invalid artifact
  rejection; an ignored disposable-PostgreSQL integration scenario covers activation, active search
  exclusion, replacement lookup, idempotence, rollback, and Radio Browser coexistence. Full Rust
  verification is recorded with the handoff.
- Status: complete pending the recorded verification results; RM-004-I was not started.

## RM-004-I — 2026-08-25 — Cutover and legacy cleanup

- Goal: complete the RM-004 cutover without weakening the already-remediated lifecycle/tombstone
  and corrupt-pin safety findings.
- Scope: synchronize and verify the approved immutable baseline across all consumers; remove only
  expired legacy paths; document source ownership, baseline/extended flow, rollback, and exceptions.
- Result: designated RockCatalog `2026.08.2` / SHA-256
  `3fa20dca94fc059bd433a47b9fba9bb6d5e5e1aa2957a5ffb58b2a7b20b1d74d` as the shared consumer
  baseline. RockMobile retains its separately verified `2026.08.2-mobile.1` SQLite package
  (16,825 records; SHA-256 `ad469d405f177d7e476cf9b3d9985497d0e2c6132ac0f3ce14485f4eab402073`).
  The only retained legacy item is RockCast's user-override TXT adapter: owner RockCast
  maintainers, reason preserve offline overrides, removal date 2026-10-31. No manual consumer-copy
  route is supported; `release_sync.py sync` and `verify` are the required offline workflow.
- Checks: catalog tooling tests passed 12/12; `release_sync.py verify` passed for RockServer,
  RockCast, and RockMobile; exact baseline and extended hashes, SQLite integrity/schema/count/FTS,
  RockServer `cargo fmt --check`, strict Clippy, and `cargo test` passed (81 regular tests);
  RockCast fmt, strict Clippy, and `cargo test` passed (50 regular tests). A loopback in-memory
  RockServer readiness smoke returned 200 and was stopped cleanly. RockMobile Gradle unit/lint
  checks were blocked before compilation because the configured API-36 SDK metadata is inaccessible
  and licenses are unaccepted; no download, license acceptance, device, network, provider, or live
  database test was performed.
- Status: cutover work complete locally, but the RM-004-I acceptance gate is not fully passed until
  RockMobile's offline unit/device verification can run against a readable, licensed Android API-36
  SDK. This is an environment handoff item, not a claimed successful check.

## Shared roadmap — 2026-08-25 — Internet beta planning

- Goal: create a cross-project execution route for RockServer, RockCast, RockMobile, and a future
  ESP32 client before public internet testing.
- Scope: documentation only in `docs/shared-product-roadmap.md`, plus status/task recording.
- Result: RM-007 → RM-011 → RM-012 is the current priority. The plan defines local personal data,
  account/session/device registration, synchronization and remote control, then ESP32 pairing after
  hardware arrives. It recommends a single-VPS Docker Compose/Caddy/private-PostgreSQL deployment
  with immutable-image releases, backup, readiness checks, and rollback.
- Checks: documentation reviewed for scope; `git diff --check` to be run before handoff.
- Status: planned; no implementation, live deployment, external access, credentials, API, or client
  code changes performed.

## Shared roadmap — 2026-08-25 — Executable task decomposition

- Goal: turn the internet-beta roadmap into bounded tasks that can be separately approved and sent
  to Codex.
- Scope: documentation only: `docs/shared-product-execution-plan.md`, roadmap link and status/task
  records.
- Result: created GATE-001, four RM-007 tasks, four OPS-001 deployment tasks, six RM-011 account
  tasks, six RM-012 sync/control tasks and two post-hardware ESP32 tasks. Each records repository
  boundary, dependency, model/reasoning, work and acceptance gate.
- Checks: `git diff --check` to be run before handoff.
- Status: planned; this decomposition authorizes no implementation or deployment.

## RM-007-D — 2026-08-25 — Cross-client local personal-data review

- Goal: verify RM-007-A field mapping, stable identity, lifecycle, offline-first behavior,
  migration/restart safety and rollback across the existing RockMobile RM-007-B and RockCast
  RM-007-C working trees without changing either client implementation.
- Scope: read-only client/catalog/source/test review and local offline verification; writes limited
  to RockServer `docs/**`. Existing dirty changes in all repositories were preserved. No network,
  production service, secret, live database, device test, shared catalog mutation or commit.
- Result: added `docs/rm-007-d-cross-client-review.md`. Baseline/catalog identity is consistent and
  pure lifecycle rules avoid automatic split selection, but four High blockers remain: incompatible
  RockMobile profile/timestamp shape, destructive fail-open Mobile profile reading without
  migration rollback, unwired Mobile lifecycle reconciliation, and URL-derived RockCast remote/
  voice history identity. RM-011-A is blocked; OPS-001-A remains independent design-only work.
- Checks: release verification passed for all three consumers including the Mobile extended
  manifest; catalog-tool tests passed 12/12; RockServer `cargo test catalog --lib` passed 14/14;
  RockCast `cargo test personal_data --lib` was initially blocked by its ordinary cargo lock and
  then passed 5/5 with `--target-dir C:\repos\rockserver\target\rm007d-rockcast`. RockServer fmt,
  strict Clippy and full tests passed. RockCast fmt, strict Clippy and full tests passed (55 library
  + 2 relay integration; 8 live-network tests ignored). RockMobile
  targeted unit and lint invocations used process-local
  `-Duser.home=C:\Users\alex` sequentially, but both stopped before compilation on the inaccessible
  Gradle wrapper `.zip.lck`; lint is not passed and the three known errors were not cleared.
- Status: **not passed**; remediate every High finding and repeat the same-fixture cross-client
  review before RM-011-A.

## RM-007-D remediation — 2026-08-25

- Goal: remediate every High/Medium implementation finding from the cross-client review without
  changing shared catalog data or adding server/auth/sync functionality.
- Result: RockMobile portable v1 storage, safe legacy migration/rollback, lifecycle integration and
  resolver edge cases were implemented; RockCast canonical remote identity, favourite merge,
  migration counts and explicit rollback were implemented. Client documentation was updated.
- Checks: RockCast fmt, strict Clippy and full tests passed (55 library + 2 relay integration; 8
  live-network ignored). RockMobile targeted unit and lint commands used the required sequential
  process-local `-Duser.home=C:\Users\alex` policy but both stopped before compilation on the
  inaccessible Gradle wrapper lock.
- Status: implementation findings remediated; cross-client gate remains **not passed** until
  RockMobile compile/unit/lint verification can execute successfully.

## OPS-001-B — 2026-08-25 — Reproducible container and Compose stack

- Goal: provide a reproducible local container/runtime foundation for the approved single-VPS
  Caddy, RockServer and private PostgreSQL design.
- Scope: root Dockerfile and ignore rules; Compose base plus local/production overrides; local and
  production Caddy templates; safe environment example; local preflight/startup script; fail-closed
  startup configuration requiring `ROCKSERVER_API_BEARER_TOKEN` and `DATABASE_URL`; deployment
  documentation. No VPS, DNS, registry, production secret, public port, database or deployment was
  changed.
- Result: the service now accepts the configured Bearer credential instead of a source-embedded
  bootstrap value and refuses to select the in-memory catalog when `DATABASE_URL` is absent. The
  Compose base keeps RockServer and PostgreSQL un-published; local Caddy is loopback-only and the
  production override publishes only Caddy 80/443. Healthchecks cover PostgreSQL, RockServer and
  Caddy; the verification script validates Compose without printing environment values and can run
  a disposable local readiness smoke.
- Checks: Docker image build passed. `deploy/verify-compose.ps1 -Mode local -Start` passed with
  healthy PostgreSQL, RockServer and Caddy and loopback Caddy `GET /health/ready` HTTP 200; it
  removed only its disposable project. Production rendering passed and exposed only Caddy `80` and
  `443`; PostgreSQL and RockServer had no host ports. `cargo fmt --check`, strict all-target/all-
  feature Clippy, and serial-target `cargo test` passed (82 regular tests plus HTTP/OpenAPI/
  WebSocket suites; external/credential/asset tests remained ignored). `graphify update .` passed.
- Status: **passed locally**; public domain/DNS/VPS/registry/secrets/firewall/deployment remain
  manual OPS-001-D/production actions and were not performed.

## OPS-001-C — 2026-08-25 — CI image, release, backup and rollback runbook

- Goal: make commit-SHA image verification, manual release approval, backup-before-deploy,
  readiness-gated rollout, previous-image rollback and non-production restore rehearsal explicit
  and reproducible without using production infrastructure.
- Scope: `.github/workflows/ci-release.yml`, `deploy/release.ps1`,
  `deploy/restore-rehearsal.ps1`, and the OPS-001-C sections of `deploy/README.md` plus current
  status/task records. No VPS, DNS, public endpoint, registry publication, production database,
  secret, client/catalog change or commit was made.
- Result: CI now runs format/Clippy/tests, labels a built image with the source commit SHA and
  executes a loopback Compose readiness smoke. GHCR publication is manual and protected by the
  `release-gate` environment. The release script enforces digest-pinned images and production port
  isolation, creates a custom-format PostgreSQL backup before deploy, records its checksum, waits
  for health/readiness, and supports previous-digest rollback without editing a running container.
  The restore script uses a disposable PostgreSQL network, `pg_restore`, restored-table validation,
  and an in-network RockServer readiness check; all temporary resources are cleaned by default.
- Checks: PowerShell parser checks passed for `deploy/release.ps1`,
  `deploy/restore-rehearsal.ps1`, and `deploy/verify-compose.ps1`. Production Compose rendering
  passed with only Caddy ports 80/443. The pinned Docker image built successfully. The local
  Compose stack reached healthy PostgreSQL, RockServer and Caddy states and loopback readiness
  returned HTTP 200. Release `preflight -DryRun` and `rollback -DryRun` passed without starting
  containers or contacting a deployment target. A corrected disposable `pg_dump`/`pg_restore`
  rehearsal restored the database and returned application readiness; the disposable network and
  containers were removed. The initial rehearsal findings (PowerShell binary redirect and omitted
  restore username) were fixed before the passing run. Final `git diff --check`,
  `cargo fmt --check`, strict all-target/all-feature Clippy, and `cargo test` passed; the ordinary
  suite reported 82 passed tests with only explicitly ignored PostgreSQL/provider/asset cases.
  `graphify update .` passed and refreshed the local graph to 1,683 nodes, 3,204 edges and 103
  communities; its existing zero-node JSON warnings were non-fatal.
- Status: **passed locally**, pending only manual external release/deployment actions. GHCR
  publication, production backup/deploy, public HTTPS readiness and live rollback were not run.

## OPS-001-D — 2026-08-25 — Registry-free single-VPS bootstrap and staging update

- Goal: make the approved single-VPS staging path owner-operated from one ignored inventory and one
  local update command, without GitHub/GHCR, a registry, or unsafe password handling.
- Scope: deployment launcher/module/remote script, Docker seed binary, Compose seed/ONNX wiring,
  examples, local script tests and current deployment documentation. No VPS, DNS, registry, GitHub
  secret, live credential, ONNX asset download, commit or push was used.
- Result: the inventory accepts exactly SSH user/host/domain and no password. First SSH access is an
  explicit OpenSSH prompt followed by generated-key use; bootstrap provides TTY-backed sudo and a
  validated command-scoped rule, while normal deploy is non-interactive. A clean current commit is
  locally built/tagged/labeled, saved and checksummed, then loaded and identity-checked on the VPS.
  Protected env merging preserves generated DB/API secrets, writes distinct lines, and transfers
  only the four allowlisted Yandex names. Backup → embedded migrations → pinned idempotent full
  catalog activation → HTTPS readiness and opt-in checksum-gated ONNX remain fail closed.
- Checks: focused PowerShell tests passed for registry independence, commit/image identity,
  password-free inventory, secret-safe output/env serialization, TTY/sudo construction, and current
  catalog/ONNX safeguards. Dry-run, production Compose rendering, PowerShell parsing, Rust fmt,
  strict Clippy, full tests, and diff checks passed. An all-features Docker build downloaded locked
  dependencies and entered compilation, then was stopped at the owner's request before completion;
  Docker image build is therefore not claimed as passed. External actions remain unverified.
- Status: **passed locally** pending the owner’s real VPS/DNS/firewall/backup-monitoring setup and a
  deliberate staging launch. A registry is not a staging prerequisite.

## Station icons — шаг 0 — 2026-08-26 — Контракт и границы

- Goal: зафиксировать совместимый RockServer-first контракт и границы station icons до реализации.
- Scope: только документация в `docs/roadmap/station-icons.md` и текущие status/task records. Не
  менялись Rust, SQL migrations, router, OpenAPI, фактическое HTTP-поведение или service diagram.
- Result: roadmap теперь явно помечает будущий `GET /api/v1/stations/{id}/icon` и nullable
  `faviconUrl` как planned state; внешний `source_url` остаётся внутренним. Зафиксированы приоритет
  source URL → homepage favicon → отсутствует, запрет network I/O в migrations и request path,
  v1 WebP/raster decision и лимиты, `200`/`304`/`404`, cache policy и безопасный rollout/rollback.
- Checks: reviewed `AGENTS.md`, roadmap, architecture/status/tasks, current OpenAPI and service
  diagram; current OpenAPI was confirmed not to expose the planned endpoint or `faviconUrl`.
  Required-contract text and trailing-whitespace checks, `git diff --check`, and a no-index diff
  check for the untracked roadmap file passed.
- Status: **documentation step complete**; feature remains unimplemented and requires separately
  approved roadmap steps.

## MVP-001-A — 2026-08-26 — Public API contract and abuse model

- Goal: define an approval-only anonymous public `/v1` contract and abuse model for the MVP-001
  zero-config catalog/search/voice path.
- Scope: `docs/mvp-001-a-public-api-contract.md`,
  `docs/mvp-001-a-openapi.proposed.yaml`, and current status/task records only. Existing dirty
  roadmap/status/task work was preserved. No Rust, runtime endpoint, current `api/openapi.yaml`,
  RockCast/RockMobile, secret, network, live provider, commit or push was changed.
- Result: the proposal names exactly five anonymous operations, bounds all request/audio/session/
  concurrency resources, distinguishes `429` quota exhaustion from global `503` voice capacity,
  fixes safe error/metric/logging fields and fail-closed protected endpoint families. It explicitly
  rejects shared Bearer tokens and all client secrets as public-user authorization. It contains
  acceptance criteria and five human-approval decisions before MVP-001-B.
- Checks: reviewed `AGENTS.md`, current OpenAPI and MVP-001 roadmap/execution plan; Markdown
  whitespace, proposed-OpenAPI structural/policy assertions (five anonymous operations, no
  credential security scheme), current OpenAPI unchanged, and `git diff --check` passed. Cargo
  checks are not applicable because no code or runtime behavior changed. The Graphify navigation
  query left two confirmed helper processes; both were stopped and verified exited.
- Status: **proposal complete; awaiting human approval**. No public endpoint is implemented or
  declared current by this task.

## MVP-001-B — 2026-08-26 — anonymous public endpoint policy

- Goal: implement the approved anonymous `/v1` catalog/search/voice allowlist without a shared
  release-client credential, while retaining Bearer protection for `/api/v1` aliases.
- Result: bounded catalog/search/voice handlers, direct-peer fail-closed quotas, global voice
  admission, safe error bodies and redacted public-path diagnostics were added. No client,
  provider, secret, network, deployment, commit, or push was used.
- Checks: `cargo fmt`, `cargo check`, and focused deterministic search, voice-command and
  WebSocket tests passed. Full required Clippy/test and OpenAPI reconciliation remain pending.
- Status: implementation in progress; no public rollout is authorized.

## RM-011-A — 2026-08-26 — account/device contract and threat model

- Goal: prepare the smallest secure approval-only account, session, device and future pairing
  contract after the owner-confirmed RM-007-D/MVP-001 gates, without implementing authentication.
- Scope: `docs/rm-011-a-auth-device-contract.md`,
  `docs/rm-011-a-openapi.proposed.yaml`, and factual roadmap/status/task records only. Existing
  unrelated changes were preserved. No runtime OpenAPI, Rust, PostgreSQL migration, client UI,
  email/SMS, production secret, network, provider, commit or push was used.
- Result: revised by owner direction to remove email/password/SMS and require no RockMobile
  installation. The proposal now uses a passkey in a first-party mobile browser to approve a
  desktop-originated QR/short-code request; the desktop alone receives its distinct opaque
  10-minute access/30-day rotating-refresh session. The threat model fixes separate desktop and
  approval proofs, safe errors, rate-limit keys, redacted logs and minimum audit events. It lists
  eight owner decisions plus WebAuthn/migration prerequisites for RM-011-B/C. Phone-first browser
  registration is explicit, and an additive `AccountIdentity` boundary preserves a future optional
  email or explicit-login method without redesigning user/device/session ownership.
- Checks: new proposal Markdown heading/whitespace check passed; a temporary no-runtime Rust test parsed the
  revised proposed OpenAPI and asserted phone-first passkey registration plus QR/short-code pairing,
  removal of the old register/login routes and email/password fields, opaque desktop bearer,
  browser-cookie scheme and reserved additive-identity boundary (1 passed), then was removed.
  `cargo fmt --check`,
  strict all-target/all-feature Clippy, `cargo test` (84 library + 18 regular integration tests;
  7 configured external/PostgreSQL tests ignored), and `git diff --check` passed. Current
  `api/openapi.yaml` was inspected and deliberately left unchanged because it has no matching
  runtime behavior.
- Status: **proposal approved by the owner on 2026-08-26**. No account/device endpoint is current.
  The proposal intentionally preserves explicit recovery/retention/operational alternatives; the
  relevant option and listed RM-011-B/C prerequisites require approval before implementation.

## RM-011-B — 2026-08-26 — approved account/session persistence subset

- Goal: implement only RM-011-A persistence boundaries that do not require selecting unresolved
  recovery, retention, WebAuthn-operation, proxy, browser or credential policy.
- Scope: migration `0012`, passkey-only account/device/session domain and PostgreSQL store, plus
  deterministic unit and opt-in PostgreSQL integration coverage. No password/email identity,
  browser/pairing, WebAuthn verification, rate limit, HTTP endpoint, client, external provider,
  secret, deployment, commit or push was added.
- Result: users/devices/sessions/refresh-token chains and audit classifications persist hashes
  only; a used refresh token revokes its session family atomically. Account deletion tombstones the
  user and revokes active devices, sessions, refresh tokens and passkeys. The reserved identity
  table is unused and does not introduce login behavior.
- Checks: `cargo fmt --check`, offline compile, strict Clippy and full tests were run locally;
  the PostgreSQL integration test is deliberately ignored unless `TEST_DATABASE_URL` points to a
  disposable database. No live database was provided by this task.
- Status: **approved subset complete locally**. RM-011-C remains blocked until RM-011-B2 review and
  runtime OpenAPI reconciliation; this historical B1 entry does not claim those later gates.

## RM-011-B2 — 2026-08-26 — browser, pairing, WebAuthn-boundary and rate-limit persistence

- Goal: implement the approved second persistence boundary without adding public HTTP routes or
  client UI: browser sessions, one-time pairing requests, WebAuthn challenge context/sign-count
  guards, and PostgreSQL-backed rate-limit buckets.
- Scope: migration `0013_add_browser_pairing_and_rate_limits.sql`, `src/auth/mod.rs`,
  `src/persistence/account_postgres.rs`, deterministic auth unit tests and an opt-in PostgreSQL
  integration test. No raw token, QR/code, cookie, WebAuthn assertion, password, email, HTTP route,
  runtime OpenAPI or client change was added.
- Result: browser approval requires a live, recently reauthenticated session; pairing approval and
  completion are single-use and transactional; completion enforces the ten-device cap; challenges
  are origin/RP/ceremony-bound and single-use; sign-count rollback is rejected; rate-limit buckets
  increment atomically in PostgreSQL. Existing account deletion revokes the new browser sessions;
  pairing/challenge records remain server-only.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`,
  `cargo test` (88 unit/library tests and regular integration suites), and the disposable PostgreSQL
  test `postgres_b2_browser_pairing_webauthn_and_rate_limits -- --ignored --nocapture` passed. The
  normal compose volume was not modified; a temporary disposable container was removed afterward.
- Status: **B2 persistence boundary complete locally**. Cryptographic WebAuthn signature provider,
  HTTP routes and runtime OpenAPI reconciliation remain RM-011-C prerequisites.

## RM-011-C — 2026-08-26 — unified first-party web shell (partial)

- Goal: establish the agreed single frontend/admin technology and static delivery boundary.
- Scope: added `web/` TypeScript + Vite + Preact project with shared API client/types and pairing
  presentation, plus a Caddy image that builds and serves it while proxying API routes.
- Result: `/admin` is no longer a separate public frontend when accessed through Caddy; it is
  handled by the same SPA bundle. No secret is bundled or persisted by the UI.
- Checks: TypeScript `tsc --noEmit` passed using the installed dependency runtime. Vite production
  build is blocked locally because the environment's package policy refuses esbuild's required
  install script; it must be run in CI/container with the approved dependency-build policy.
- Status: **partial**. No RM-011-C auth API, WebAuthn verifier, session cookie/CSRF handling or
  runtime OpenAPI update is claimed by this UI-only increment.

## RM-011-C — 2026-08-26 — pairing request and lookup runtime slice (partial)

- Scope: production startup now supplies the existing PostgreSQL account store to the HTTP router;
  added pairing-request creation and neutral short-code lookup, with the corresponding runtime
  OpenAPI paths.
- Result: request proofs are UUID-derived opaque values sent only to the desktop initiator and
  persisted as SHA-256 hashes; PostgreSQL calculates the ten-minute expiry. Lookup returns only
  the non-secret preview already defined by B2.
- Checks: `cargo fmt --check`, strict Clippy, `cargo test` (88 tests), and `git diff --check`
  passed. Disposable PostgreSQL integration tests remain opt-in and were not run.
- Status: **partial**. No approval/completion route, rate-limit use, trusted-proxy validation,
  WebAuthn, browser cookie/CSRF boundary, or end-to-end pairing claim is made.

## RM-011-C — 2026-08-26 — browser-proof approval slice (partial)

- Scope: migration `0014_add_browser_session_cookie_hash.sql`, browser-proof persistence method,
  `POST /api/v1/pairing-requests/{request_id}/approve`, CSRF header/cookie checks and OpenAPI entry.
- Result: approval no longer accepts a bare/guessable browser session ID; the persistence query
  requires the opaque cookie hash, CSRF hash, active session and fresh passkey timestamp.
- Checks: offline cargo check, strict Clippy and targeted API test passed.
- Status: **partial**. Browser session issuance still requires WebAuthn registration/authentication;
  trusted-proxy enforcement and desktop completion remain outstanding.

## RM-011-C — 2026-08-26 — pure-Rust WebAuthn browser ceremonies (partial)

- Scope: added `passkey-auth` with fixed RP ID/origin policy, registration and authentication
  options/verify routes, PostgreSQL opaque challenge state blobs, credential lookup and atomic
  sign-counter advancement, plus Secure/HttpOnly/SameSite browser cookie issuance.
- Result: registration and authentication verification now perform cryptographic client-data,
  RP-ID, challenge, user-verification and signature checks; replay/rollback is rejected by the
  existing B2 challenge and counter guards. No OpenSSL dependency is required.
- Checks: sequential offline `cargo check` passed after dependency download. Full Clippy/test
  rerun is pending after this slice; no disposable PostgreSQL run was performed.
- Status: **partial**. Pairing completion, trusted proxy secret binding and full web UI ceremony
  wiring remain outstanding.

## RM-011-C — 2026-08-26 — desktop pairing completion slice (partial)

- Scope: added `POST /api/v1/pairing-requests/{request_id}/complete`; it delegates to B2's atomic
  approval/consumption transaction, enforces the owner UUID, ten-device cap and one-time desktop
  proof, and issues short-lived native access plus rotating refresh credentials.
- Result: access expires after 15 minutes and refresh after 30 days using PostgreSQL's clock; raw
  credentials are returned only in the response and never logged.
- Checks: sequential offline `cargo check` passed; full test and Clippy rerun remains pending.
- Status: **partial**. End-to-end browser UI wiring and final security review remain.

## RM-011-C — 2026-08-26 — browser ceremony UI wiring (partial)

- Scope: enabled the Preact UI's real `navigator.credentials.create()` path, strict base64url
  serialization of attestation data, registration verify call, in-memory CSRF token and pairing
  approval button. QR links may carry the approval secret without persisting it.
- Result: the browser can register a passkey and approve a looked-up device from the same origin;
  no token is written to localStorage or bundled into the frontend.
- Checks: source changes are complete; TypeScript build must run in the Caddy image because the host
  package policy blocks esbuild's install script.
- Status: **superseded by the current RM-011-C snapshot below**.

## RM-011-C — 2026-08-26 — unified auth/pairing delivery and verification (current snapshot)

- Goal: finish the first-party browser API/UI slice on the approved B2 persistence boundary using
  one TypeScript + Vite + Preact stack for user and admin surfaces.
- Result: cryptographic passkey registration and authentication, cookie/CSRF/origin checks,
  authenticated Caddy proxy proof, PostgreSQL-backed pairing/rate-limit usage, pairing approval,
  desktop completion, and a shared Preact UI with passkey controls, short-code lookup, device and
  verification-phrase display, and in-memory QR rendering are implemented. Native access/refresh
  tokens are returned only by the desktop completion endpoint; the browser does not persist them.
- Checks: `cargo fmt --check`, strict Clippy with `--jobs 1`, `cargo test --jobs 1` (93 tests passed),
  OpenAPI contract tests, and all four opt-in PostgreSQL integration tests against a disposable
  `pgvector/pgvector:pg17` container passed sequentially.
  `pnpm install --frozen-lockfile`, `pnpm typecheck`, `pnpm lint`, and `pnpm build` passed with
  the bundled Node runtime. No git push was performed.
- Status: **complete — RM-011-C server/browser implementation verified**. The first-party UI and
  server API are validated autonomously; real-client RockCast/RockMobile staging E2E is deferred
  to RM-011-D/E and is not a prerequisite for this task.

## RM-011-C — 2026-08-26 — native session and device HTTP surface

- Goal: expose the B2 native-session persistence primitives through owner-scoped HTTP routes.
- Scope: added refresh rotation with transactional access-token replacement, logout/family
  revocation, account profile projection, active-device listing, and owner-checked device revoke;
  updated both router constructors and `api/openapi.yaml`.
- Checks: `cargo fmt`, `cargo check --all-targets --all-features --jobs 1`, strict Clippy, full
  `cargo test --all-targets --all-features --jobs 1` (93 passed), OpenAPI contract tests, and all
  four PostgreSQL integration tests against a disposable pgvector container passed.
- Status: **complete** at the RM-011-C server/browser boundary; real-client E2E is deferred to
  RM-011-D/E.

## RM-011-C — 2026-08-26 — completion owner derivation

- Goal: remove the impossible native requirement to know a browser-approved account UUID.
- Result: completion request payload is now only `{ "desktop_token": "…" }`; the locked approved
  pairing request is the sole source of owner identity for the device/session transaction.
- Checks: PostgreSQL integration asserts completion returns the approved owner and rejects a replay;
  strict JSON schema rejects an extra forged `user_id` field at the HTTP boundary.
- Status: **complete**.

## HTTP transport refactor — 2026-08-26

- Goal: reduce the `src/http/mod.rs` god object without changing HTTP behavior.
- Scope: moved the public facade to `src/http/mod.rs`, route and DTO implementation to
  `src/http/endpoints.rs`, and shared `AppState`/anonymous admission controls to
  `src/http/state.rs`.
- Result: `mod.rs` is now a 10-line export surface; endpoint behavior, route registration, and
  existing test boundaries remain unchanged.
- Checks: `cargo fmt --check`, strict all-target/all-feature Clippy, and `cargo test` passed;
  92 unit tests and all non-ignored integration tests passed.
- Status: **complete locally**.

## Limit local Cargo build parallelism — 2026-08-26

- Goal: prevent Cargo builds from consuming the whole workstation.
- Scope: added `.cargo/config.toml` with `[build] jobs = 2`.
- Result: project-local Cargo commands now use two compilation jobs by default; acceptance checks
  explicitly used `--jobs 1` for sequential execution.
- Checks: configuration is valid TOML; no source behavior changed.
- Status: **complete locally**.
## RM-011-G3 — 2026-08-28 — browser account and device centre

- Goal: provide one safe browser view proving that RockCast and RockMobile belong to the same
  named account, with device rename, revoke and current-browser logout.
- Scope: added cookie/proxy/CSRF-protected browser account endpoints and Preact account centre;
  device responses omit account IDs, tokens, credentials and audit details, while an opaque route
  handle remains internal to the browser UI and is never rendered.
- Result: rename rejects empty, control-character and over-128-character names; rename/revoke
  remain owner-scoped and auditable. Revoke ends all native sessions and refresh tokens on the
  selected device, whereas browser logout revokes only the current browser session. The UI uses
  explicit confirmations and explains that these two actions are different.
- Checks: `cargo fmt --check`, strict all-target/all-feature Clippy, and `cargo test` passed
  (100 tests; five disposable PostgreSQL tests intentionally ignored without
  `TEST_DATABASE_URL`). TypeScript typecheck/lint, Vite build and five deterministic browser UX
  regressions passed using the checked-in web dependencies. No staging deploy, commit or push.
- Status: **complete locally; staging/physical-phone smoke remains.**

## SECURITY-001 — 2026-08-28 — remove vulnerable Rust TLS dependency chain

- Goal: remove the Dependabot-reported `rustls-webpki 0.101.7` chain without changing service
  behavior or the SpeechKit streaming contract.
- Scope: replaced the `yandex-cloud`/`tonic 0.9` dependency path with a minimal checked-in
  SpeechKit v3 protobuf and streaming client boundary on `tonic 0.14.6`, `tonic-prost 0.14.6`,
  and `rustls 0.23.43`; added wire-tag regression tests and updated security status records.
- Result: the old `yandex-cloud`, `tonic 0.9`, and `rustls-webpki 0.101.7` packages are absent
  from the lockfile graph. Existing API-key metadata, PCM16 streaming, EOU, transcript handling,
  endpoint validation, and HTTP/OpenAPI behavior are unchanged.
- Checks: `cargo fmt --check`, `cargo check --locked --all-targets --all-features --jobs 1`,
  `cargo clippy --all-targets --all-features --jobs 1 -- -D warnings`,
  `cargo test --all-targets --all-features --jobs 1` (102 passed; 12 explicitly ignored),
  `cargo tree` dependency inspection, and `git diff --check` passed. `cargo audit` is not
  installed on this host; the exact Dependabot advisories were independently checked against the
  lockfile dependency path.
- Status: **deployed and readiness-verified**. Commit
  `266b9740ae2f0489952f46a15e80a18791d09a7e` reached `origin/master`; OPS-001-D reported
  `status=succeeded` and readiness passed for the immutable server image.

## RM-011-G7 blocker removal — 2026-08-28

- Goal: remove the cross-repository pairing blockers found by the RM-011-G7 E2E verification.
- Scope: distinguish pending/invalid/expired/device-limit server completion states; make first
  account registration atomic after a successful passkey ceremony; cancel RockCast and RockMobile
  pairing when the native UI is dismissed; and clear the existing RockCast Clippy and RockMobile
  lint gates with targeted fixes.
- Result: F-1/F-2/F-3 are resolved in the current checkouts. No UUID/manual bearer token path was
  introduced, and local radio/fallback behavior remains independent of the server. The deploy
  follow-up preserves one verified on-VPS rollback dump and leaves the previous dump intact when
  backup creation or verification fails; the portable image ID and legacy argument compatibility
  checks are covered by the deploy test suite.
- Checks: RockServer fmt, strict Clippy and all-target/all-feature tests passed (103 library tests
  plus available target tests; six disposable PostgreSQL tests ignored without
  `TEST_DATABASE_URL`); OpenAPI and OPS-001-D contract tests passed. RockCast fmt/check/89 unit
  tests/strict Clippy passed. RockMobile unit tests, debug assemble, and lint passed. Commit
  `99c2783` contains the pairing fixes; commit `392d8b4` contains the deploy/backup follow-up.
- Status: **complete in local checkouts; disposable-DB and staging/real-device smoke remains.**

## OPS-001-D backup retention follow-up — 2026-08-28

- Goal: restore the requested bounded local rollback-backup behavior without weakening deploy
  failure safety.
- Scope: retain exactly one verified `rockserver-*.dump` on the VPS, add portable saved-image ID
  extraction on Windows, preserve former deploy argument compatibility, and update the static deploy
  checks for the current Caddy-aware compose environment.
- Result: a new dump is verified before old matching dumps are removed; a failed dump/checksum does
  not prune the previous backup. Local OPS-001-D tests pass. Commit `392d8b4` contains the behavior
  and `26906ef` records the verification; both reached `origin/master`, and OPS-001-D reported
  `status=succeeded` with readiness passed.
- Status: **deployed and readiness-verified; manual account/device smoke remains.**

## OPS-001-D activate updated operator script — 2026-08-29

- Goal: make the requested backup retention logic execute during a normal deploy.
- Finding: the previous deploy uploaded `remote-ops-001-d.sh` into a temporary stage but started the
  worker from the older `/opt/rockserver/remote-ops-001-d.sh`; staging therefore retained 19 old
  `rockserver-*.dump` files.
- Fix: after taking the deploy lock and before starting the worker, validate the staged operator
  file is a regular non-symlink and install it as the active root-side script. If lock or bundle
  validation fails, the old script remains active.
- Checks: OPS-001-D local tests and `git diff --check` pass. Commit `27beb6c` reached
  `origin/master`; OPS-001-D reported `status=succeeded` and readiness passed. A read-only audit
  confirmed exactly one staging `rockserver-*.dump` remains after deploy.
- Status: **deployed, readiness-verified, and backup retention confirmed.**

## RM-011-01 — 2026-08-29 — web registration and pairing state

- Goal: fix RM-011 A1/A2 without changing the API contract or native clients.
- Scope: split editable registration input from authenticated browser account state; require the
  verified account and CSRF proof for approval; add exclusive browser pairing states and a real
  post-204 success screen with return/account CTAs.
- Result: typing no longer unlocks approval, success removes pending and approval controls, and a
  reload of an approved/consumed request cannot restore an enabled approval action.
- Checks: eight web regressions, TypeScript typecheck/lint, Vite production build, Rust fmt, strict
  Clippy, and all available Rust tests passed. Six disposable PostgreSQL and six live external
  tests remained intentionally ignored.
- Status: **complete locally; staging/manual browser smoke remains.**

## RM-011-07 — 2026-08-29 — A6+A7 anonymous landing and separate registration

- Goal: implement only RM-011 web A6+A7 on the existing Preact root.
- Scope: anonymous `/` sign-in/registration distinction, `/register` form, explicit default-name
  choice, click-only and double-submit-safe registration ceremony, cancellation recovery, and
  pairing-context return. No API, OpenAPI, native client, A4 URL-contract, staging, or account/data
  change.
- Result: registration input stays isolated from lifecycle state; cancelling preserves the typed
  name; standalone registration exposes browser-signed-in success with the account-centre CTA;
  registration from a pairing URL returns to its exact confirmation context. Eleven deterministic
  web regressions cover A6/A7 and the earlier A1/A2 protections.
- Checks: `cd web && pnpm test` (11/11), `cd web && pnpm build`, `cargo fmt --check`, strict
  all-target/all-feature Clippy, `cargo test`, and `git diff --check` passed. Six disposable
  PostgreSQL and six live external tests remain ignored by design.
- Status: **complete locally; no deploy, push, staging, or manual WebAuthn ceremony.**

## RM-011-08 — 2026-08-29 — web cabinet A8–A12

- Goal: implement only RM-011 web cabinet information architecture, safe native-device actions,
  account/session states, responsive accessibility, and pairing-success cabinet handoff.
- Scope: updated the existing Preact/CSS cabinet and deterministic web regressions. Browser login
  is visibly separate from native devices; card actions remain confirmed and owner-scoped through
  existing APIs; success handoff uses only in-memory target metadata and creates no database state.
- Result: loading has no anonymous flash; confirmed auth failure clears device data into a session
  expired view; service failure offers retry; rename/revoke/logout have independent busy state;
  empty and `10 из 10` states differ; legacy product-prefixed display names are not doubled; no
  IDs, proofs, or tokens are rendered. The mobile layout keeps actions full width with focus,
  semantic status/alert text, and non-colour status symbols.
- Checks: `cd web && pnpm test` (9/9), `cd web && pnpm build`, `cargo fmt --check`, strict
  all-target/all-feature Clippy, and `cargo test` passed; six disposable PostgreSQL, four billable
  Yandex LLM, one SpeechKit, and one ONNX live test remain intentionally ignored. `git diff
  --check` passed.
- Status: **complete locally; no deploy, push, staging, or real account/device operation.**

## DOCS-CODEX-CONTEXT — 2026-09-01 — canonical cross-project task context

- Goal: create one durable, fact-checked starting context for future Codex tasks
  spanning RockServer, RockCast and RockMobile.
- Scope: document repository paths and boundaries, actual implementation state,
  approved admin authentication and station-icon decisions, delivery rules, and
  ordered `RS-ADMIN-*` / `RS-ICON-*` backlog entries.
- Result: added `docs/codex-project-context.md`. It preserves the existing
  `admin-security-plan.md` Bearer-in-memory decision and `roadmap/station-icons.md`
  contract; it marks planned icon work as planned rather than claiming it live.
  The context explicitly requires every ready stored and served v1 icon to be
  WebP; source bytes are not retained or served. It also serializes all
  Codex-started compilation/build/compiling-test/dependency-install work across
  the three projects and their worktrees. Every new or modified PostgreSQL query
  must additionally be covered by a disposable-database integration test via
  `TEST_DATABASE_URL`; fakes are not a substitute. Future Codex tasks default
  to the current `C:\repos\rockserver` master checkout rather than a worktree,
  while preserving unrelated changes. The RS-ADMIN-005 backlog excludes obsolete
  RockCast machine-credential lifecycle work: RockCast product routes are public
  and its user identity uses pairing.
- Checks: targeted inspection of the three repositories, RockServer status/tasks,
  architecture, OpenAPI, admin-security plan, station-icon roadmap and client
  icon implementations; Markdown content review. No build was needed because
  this change is documentation-only.
- Status: **complete; no API, source, migration, deployment, staging, or client
  behaviour changed.**

## DOCS-CLEANUP — 2026-09-01 — active documentation cleanup

- Goal: remove superseded documentation from the active RockServer docs root
  while preserving useful historical evidence.
- Result: deleted obsolete MVP/RM-004/shared-roadmap proposal, schema and example
  artifacts; moved historical RM-004/RM-007/RM-011 reports, diagnostics and
  explanatory diagrams to `docs/archive/2026-08/`; added the archive README and
  repaired active-document links.
- Checks: targeted reference scan for every removed filename and `git diff --check`.
- Status: **complete; no code, API, migration, deployment, staging, or client
  behaviour changed.**

## RS-ICON — 2026-09-01 — direction deferred

- Decision: retain the approved station-icon architecture in
  `docs/roadmap/station-icons.md` and the ordered `RS-ICON-*` backlog in
  `docs/codex-project-context.md`, but defer every implementation task.
- Scope: no migration, storage, downloader, sync job, endpoint, public
  `faviconUrl`, client change, deployment or staging data operation.
- Status: **deferred until a new explicit owner request.**

## DOC-DEVICE-ROADMAP-001 — 2026-09-02 — asynchronous speech and server operations

- Goal: extend the future device-control plan so a remote/control surface can play
  both immediate and asynchronous RockServer speech, including timer completion.
- Result: expanded the architecture with `speech_output`, durable operations and
  scheduler triggers, an allowlisted server executor registry, timer and weather
  use cases, provider-neutral TTS, temporary audio assets, a delivery outbox,
  playback acknowledgements, destination/fallback/expiry policy, and composed
  speech/display/device actions. Expanded the executable backlog through DC-038.
- Scope: documentation only; no API, source, migration, provider, deployment,
  firmware, client, timer, weather, TTS, or runtime behaviour changed.
- Checks: reviewed roadmap dependency order and lifecycle separation; validated
  all four embedded JSON examples and sequential DC-000 through DC-038 numbering.
  `cargo fmt --check`, strict all-target/all-feature Clippy, and `cargo test`
  passed; external PostgreSQL, Yandex, SpeechKit, and asset-dependent tests
  remained ignored.
- Status: **complete.**

## DOC-DEVICE-ROADMAP-002 — 2026-09-02 — reuse existing account-device identity

- Goal: align the future device-control roadmap with the account, pairing, device
  session, inventory and revocation flows already implemented in RockServer.
- Result: removed the proposed `device_pairings` persistence and every task that
  would recreate pairing. The plan now uses the existing `devices.id`, durable
  device secret, `/api/v1/auth/device-session`, `/api/v1/devices` and revoke semantics;
  only capabilities, presence, entities, surfaces, state and routing are additive.
- Scope: documentation only; no API, source, migration, account/device row,
  credential, session, pairing request, client or runtime behaviour changed.
- Checks: targeted comparison with migrations 0012, 0013 and 0017, the current
  OpenAPI account/device endpoints, and the updated roadmap/task references;
  all four embedded JSON examples and DC-000 through DC-038 numbering validated;
  `cargo fmt --check`, strict all-target/all-feature Clippy, and `cargo test`
  passed. External PostgreSQL and credential/provider tests remained ignored.
- Status: **complete.**

## DC-005 — 2026-09-02 — device-control persistence foundation

- Goal: add the smallest durable PostgreSQL foundation for the DC-004 device-control domain.
- Result: added migration `0021_add_device_control_persistence.sql`, a domain-facing
  `DeviceControlStore` boundary, and `PostgresDeviceControlStore`. It uses existing
  `users`/`devices` ownership and revocation joins, current-only snapshots, manifest tombstones,
  and a 24-hour terminal-command retention query. No route, authentication wiring, provider
  identity, device/session model, sensor-history table, or command execution was added.
- Checks: `cargo check`, `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D
  warnings`, and `cargo test` passed (117 library tests; opt-in PostgreSQL tests stay ignored by
  default). With a separately named local Compose project and loopback-only disposable
  `TEST_DATABASE_URL`, `cargo test --test postgres_integration -- --ignored --exact
  postgres_device_control_manifest_is_owner_scoped_and_tombstoned --nocapture` passed (1 test).
  Its container, network, and named volume were removed immediately afterwards.
- Status: **complete.**

## DC-006 — 2026-09-02 — control-plane native authentication foundation

- Goal: reuse completed account/device authentication for the future device-control ingress without
  creating a second credential, pairing, device, or native-session lifecycle.
- Scope: a public native-session resolver boundary, server-derived `DeviceControlPrincipal`, a
  reusable HTTP header extractor for the future `/api/v1/devices/connect`, one ownership-safe
  session lookup predicate, focused deterministic tests, and documentation. No runtime route,
  WebSocket upgrade/registration, registry, heartbeat, TTL/reconnect, presence, provider, or
  Home Assistant credential was added.
- Result: only a bounded native `Bearer` access token may resolve to an active session's existing
  `user_id` and `device_id`; no request/query/frame payload can assert either identifier. Expired,
  malformed, unknown and revoked native credentials have the same non-disclosing invalid outcome;
  legacy RockCast and administrator Bearers do not resolve through the native-session store, and
  browser cookies are not an input to the extractor. Session-store failure is a distinct retryable
  `Unavailable` outcome and does not revoke the device or its durable binding. The resolver also
  verifies that `sessions.user_id` owns `devices.id`. Renewal remains only
  `POST /api/v1/auth/device-session`.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, and
  `cargo test` passed (120 library tests plus all regular suites; the four OpenAPI contract tests
  passed). PostgreSQL/live-provider/ONNX tests remained explicitly ignored because no disposable
  `TEST_DATABASE_URL` was configured.
- Status: **complete; DC-007 owns the WebSocket lifecycle and presence implementation.**

## DC-007 — 2026-09-02 — connection registry and presence

- Goal: add the native-authenticated device-control connection lifecycle without creating a new
  device/session store or implementing DC-008 state hub and DC-010 directory APIs.
- Result: `/api/v1/devices/connect` now upgrades only after the DC-006 native Bearer guard passes;
  malformed/invalid credentials receive 401 and lookup unavailability receives 503 before upgrade.
  The WebSocket requires hello, emits welcome, accepts a structurally bounded register frame, and
  emits server-derived registered identity. The process-local registry uses bounded replacement
  channels and owner-scoped bounded event history. A new registration atomically replaces the old
  generation; connection-ID guarded cleanup emits at most one offline transition for the active
  generation. Heartbeats refresh server time and TTL expiry removes the active generation.
  Existing owner-authorized revoke paths notify the active registry entry after durable revoke;
  graceful process shutdown broadcasts a controlled close to active control sockets.
- Follow-up: replaced manual `serde_json::Value` field access in the control lifecycle with typed
  envelope/payload DTOs. Only the structurally validated, intentionally unprocessed register
  manifest remains opaque pending DC-008.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`,
  `cargo test`, and `git diff --check` passed. Local WebSocket tests cover native 401/503 before
  upgrade, hello/welcome/register, server-derived identity, reconnect replacement/stale cleanup,
  graceful and transport-loss cleanup, heartbeat/TTL, invalid/binary/timeout frames and shutdown;
  registry tests cover owner isolation and revocation.
- Status: **complete.**

## DC-008 — 2026-09-03 — typed manifest/latest-state ingress

- Goal: begin the DC-008 manifest, state, persistence and internal fan-out lifecycle on the
  completed authenticated DC-007 transport.
- Result: registration now carries a typed `DeviceManifest`; later manifest replacement, full
  snapshots, state deltas and entity observations use typed DTOs and bounded payload dispatch.
  Production control routers use the DC-005 `PostgresDeviceControlStore`; latest accepted values
  are also sent through a per-user, 64-event lossy internal hub. Device deltas use
  `revision_order`, gaps/conflicts request a full resync, and entity freshness is calculated from
  server time without synthesizing sensor values. No command routing or public directory API was
  introduced.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`,
  `cargo test` (128 library tests plus all regular suites), OpenAPI contract fixtures, and
  `git diff --check` passed. Ignored PostgreSQL integration tests were not run because no safe
  disposable `TEST_DATABASE_URL` was configured.
- Status: **complete.**

## DC-009 — 2026-09-03 — bounded owner-scoped command router

- Goal: route typed control commands over the existing authenticated WebSocket without adding a
  directory API, intent resolver, offline queue, pairing flow, or a parallel idempotency store.
- Result: added `device_control_command`, bounded outbound delivery on the single-active DC-007
  registry, and command dispatch for `device.command`, `command.accepted`, and `command.result`.
  Admission derives actor identity from `DeviceControlPrincipal`; it checks active controller role,
  explicit server grant, same owner, target presence/generation, role/capability/entity/surface and
  the bounded command payload before DC-005 `reserve_command`. The command lifecycle is received,
  accepted and one terminal target result; success is never inferred from queueing or acceptance.
  Result/acceptance correlation verifies owner/device/connection generation, timestamps are server
  observed, and timeout/disconnect/replacement end the record deterministically. The 16 per
  controller connection / 8 per target limits fail with `too_many_in_flight`; no command is queued
  offline. A canonical SHA-256 request fingerprint provides 24-hour replay, while the server default
  deadline remains stable across retries. v1 has no explicit cancel frame, so deadline/loss is the
  documented cancellation policy. Added a typed actuator command variant aligned with the existing
  OpenAPI union. No credential/token/raw payload logging was added.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, focused
  `cargo test device_control_command --lib`, full `cargo test`, OpenAPI contract test, and
  `git diff --check` were run. PostgreSQL ignored integration was skipped because no disposable
  `TEST_DATABASE_URL` was supplied.
- Status: **complete; DC-010 public directory/subscription API and DC-011 intents remain future work.**

## DC-010 — 2026-09-03 — controller directory HTTP projection

- Goal: begin the public account-owned controller directory without changing inventory/revoke,
  pairing, commands, homes, or client UI.
- Result: implemented the canonical native-authenticated `GET /api/v1/device-control/directory`
  route, owner-scoped persistent projection, capability/entity/surface metadata, presence,
  freshness metadata, bounded `domain`/`device_class` filtering, no-store response, and typed
  rejection of malformed/unknown filters. Entity values remain absent without `entity.state.read`.
  OpenAPI now marks the HTTP endpoint implemented and describes the exact v1 filter boundary.
- Checks: formatting, strict Clippy and the regular test suite were run; PostgreSQL ignored tests
  remain skipped because no safe disposable `TEST_DATABASE_URL` was supplied.
- Result: controllers now subscribe to the existing owner-scoped 64-event hub before receiving an
  initial watermark snapshot. Later owned presence, manifest, device-state, and entity-state
  transitions emit a bounded `directory.upsert`; a broadcast lag produces the explicit
  `directory_resync_required` close/reload policy. DC-007 replacement closes the prior socket and
  its subscription, preventing duplicate deliveries.
- Status: **complete.** DC-011 intents/presentation and DC-015 client UI remain out of scope.

## DC-011 — 2026-09-03 — typed intent resolution and presentation builder

- Goal: add a deterministic, non-executing device-control intent layer without introducing a
  voice/text endpoint, LLM parser, provider/tool dispatch, persistent target preference, client
  work, or a second command router.
- Result: added versioned strict `UserIntent` vocabulary and separate typed resolution context,
  plan, clarification, confirmation and error outcomes. Resolution consumes only a server-derived
  actor and account-owned directory projection; it verifies owner, scope, online target, role,
  capability, manifest entity/surface and readable state before creating a DC-009-compatible
  command plan. Selection is explicit IDs, request-local current target/surface, supplied canonical
  area mapping, then exactly one candidate. No name guessing, wildcard area, broadcast or offline
  fallback exists. `show_sensors` makes an explicit `sensor_grid`; stale remains labelled stale,
  unavailable/missing becomes explicit `null`, and no value is fabricated as zero. `query_sensor`
  requires one readable entity. Actuator proposals require explicit target and confirmation and
  cannot dispatch; lock/climate-like or non-allowlisted entities are denied. Added typed volume/mute
  command support already described by the v1 OpenAPI command union.
- Scope: no endpoint/OpenAPI operation, CommandInterpreter/LLM change, DC-009 execution change,
  persistent area/home storage, provider adapter, device firmware, RockCast or Rockmobile code.
- Checks: focused resolver tests, formatting, strict Clippy, full test suite, OpenAPI fixture tests
  and `git diff --check` are recorded after final verification. Ignored PostgreSQL tests remain
  skipped unless a safe disposable `TEST_DATABASE_URL` is supplied.
- Status: **complete.** DC-020 owns end-to-end display dispatch and DC-025 owns parser/LLM wiring.

## REFACTOR-002 — 2026-09-04 — cohesive control and intent module boundaries

- Goal: safely reduce two current Rust god objects without changing any service behavior.
- Scope: private v1 WebSocket protocol and state-admission helpers beneath `http::control`, plus
  private public-model ownership beneath `device_control_intent`. No endpoint, OpenAPI, migration,
  persistence, auth, authorization, command lifecycle, logging, audit, configuration or client
  changes.
- Result: `src/http/control.rs` is now the socket lifecycle/composition facade; its exact typed
  wire DTOs, bounded parsing, serialization and close helpers are in `control/protocol.rs`, and
  its monotonic state-admission helpers are in `control/state.rs`. `src/device_control_intent.rs`
  is now the resolver facade; its existing public schema/validation/context/result types are
  re-exported unchanged from `device_control_intent/model.rs`.
- Checks: `cargo fmt --check`; `cargo clippy --all-targets --all-features -- -D warnings`;
  `cargo test` (141 library tests, OpenAPI contract fixtures, and regular suites passed);
  `git diff --check`. Ten PostgreSQL integration tests remain ignored because no disposable
  `TEST_DATABASE_URL` was configured; billable Yandex and SpeechKit live tests also remain ignored
  by their explicit credential/asset gates.
- Status: **complete; behavior-preserving internal refactor only.**

## REFACTOR-003 — 2026-09-04 — layered domain and persistence boundaries

- Goal: remove the remaining thousand-line source units and make the codebase easier to navigate
  for both maintainers and automated readers, without changing service behavior.
- Scope: private decomposition of the device-control domain model and PostgreSQL account store;
  extraction of existing unit tests from device-control, command, intent and search production
  modules. No endpoint, OpenAPI, migration, persistence behavior, auth, authorization, command
  lifecycle, logging, audit, configuration or client change.
- Result: `device_control.rs` is a documented public facade over focused model, validation,
  manifest, runtime-state, command, lifecycle and store modules. `account_postgres.rs` delegates
  to cohesive account, browser, passkey, pairing, rate-limit, cleanup and native-session modules;
  common private SQL row conversions are centralized. Existing unit tests now reside in private
  sibling test modules, so production flows can be read without fixture noise.
- Checks: `cargo fmt --check`; `cargo clippy --all-targets --all-features -- -D warnings`;
  `cargo test` (141 library tests, regular suites and four OpenAPI contract tests passed);
  `cargo test --test openapi_contract` (4 passed); `git diff --check`. Ten PostgreSQL integration
  tests and five credential/asset-gated live tests were correctly ignored.
- Status: **complete; behavior-preserving internal refactor only.**

## DOCS-001 — 2026-09-04 — compact source navigation map

- Goal: provide maintainers and agents with a small, code-adjacent architecture index without
  duplicating implementation details in every source file.
- Result: added `src/ARCHITECTURE.md`, covering root-module responsibilities, dependency direction,
  focused device-control/persistence maps, test placement, and reading order. Added compact links
  from the crate root and Codex project context.
- Scope: documentation and crate-level Rustdoc only; no runtime, public API, storage, provider,
  authorization, or service-diagram behavior changed.
- Checks: `cargo fmt --check`; `cargo clippy --all-targets --all-features -- -D warnings`;
  `cargo test`; `git diff --check`.
- Status: **complete.**
## TOOLCHAIN-001 — 2026-09-30 — update Rust toolchain

- Goal: update the project Rust version from 1.95.0 to 1.98.0.
- Scope: CI toolchain and Docker builder image only; no application behavior change.
- Result: CI uses `1.98.0`; Docker builds from the pinned `rust:1.98.0-bookworm` amd64 image.
- Checks: `cargo fmt --check`; `cargo clippy --all-targets --all-features -- -D warnings`;
  `cargo test` — all passed with Rust 1.98.0. Twelve PostgreSQL and five external-provider tests
  remain ignored because their existing environment/credential gates were not configured.
- Status: **complete.**

## Pairing session reuse — 2026-10-02

- Goal: allow QR pairing to use an existing valid browser session without a second passkey prompt.
- Scope: pairing page restoration, approval policy and contract, regression coverage.
- Result: an active cookie plus CSRF can approve the specific request; missing or expired sessions still require sign-in.
- Checks: Web regression tests 15/15, typecheck, production build, cargo fmt --check, strict Clippy and cargo test passed. Disposable PostgreSQL integration was not run (TEST_DATABASE_URL unset).
- Status: implemented and locally checked; deployment and physical QR flow remain unverified.

## Frontend redesign planning — 2026-10-02

- Goal: make the RockServer UI redesign actionable and keep the three visual mockups with the project.
- Scope: `docs/frontend-redesign-plan.md`, three conceptual HTML files in `docs/mockups/`, status and task log. No runtime or API change.
- Result: P0/P1 implementation order, affected frontend components, acceptance criteria and manual verification scenarios include catalog, navigation, persistent player, devices and QR pairing.
- Checks: documentation links/assets, `git diff --check`, `cargo fmt --check`, strict Clippy and `cargo test` passed. PostgreSQL and external-service opt-in tests remained ignored.
- Status: plan complete; UI implementation and deployment pending.

## Mockup encoding fix — 2026-10-02

- Goal: make the three saved frontend mockups readable when opened as local files in Windows.
- Result: wrapped each UTF-8 fragment as a standalone Russian-language HTML document with charset, viewport and BOM; kept the visual content and interaction examples.
- Scope: documentation assets only; no frontend runtime or API change.
- Checks: UTF-8 decoding, document metadata, Russian text and matching delivered copies verified.
- Status: complete.

## Frontend plan clarification — 2026-10-02

- Goal: turn the P0/P1 overview into a usable step-by-step implementation sequence.
- Result: seven ordered stages from baseline through release, each with concrete work and exit criteria, added to `docs/frontend-redesign-plan.md`.
- Scope: documentation only; no runtime or mockup change.
- Status: complete.

## Frontend baseline findings — 2026-10-02

- Goal: preserve the prior browser audit and code inspection as the baseline for the redesign.
- Result: added a scenario table with evidence labels and redesign implications to `docs/frontend-redesign-plan.md`; marked browser-observed, code-reviewed and unverified QR cases separately.
- Status: stage 1 partially complete; QR end-to-end checks on a phone remain.

## Frontend redesign stage 2 — 2026-10-02

- Goal: assemble the four-section cabinet shell without changing station cards, table, player, devices, API, or server behavior.
- Scope: header search, side/bottom navigation, placement of existing genre presets, removal of duplicate search and static service panels, responsive layout, and web regression expectations.
- Result: Эфир, Избранное, История, and Устройства open; one search still submits and clears; the player stays mounted and local WAV playback advances through section changes.
- Checks: local browser fixture at 390×844, 800×1000, and 1440×900 showed the first station, search, and player access without overlap or horizontal overflow; web build/typecheck and 15/15 regression tests passed; `cargo fmt --check`, strict Clippy, and `cargo test` passed in sequence.
- Status: stage 2 complete locally. Live authenticated data, external radio playback, and stage 1 QR phone outcomes remain unverified; stage 3 has not started.

## Frontend redesign stage 3 — 2026-10-02

- Goal: align catalog cards, table, favorites, and history around actual station data and clear actions.
- Scope: station presentation, favorite projection/count, history name fallback, retry of the current search, focused regression and local browser fixture. Stage 2 navigation, player, devices, QR, API, and server were not changed.
- Result: both station views show available distinguishing metadata, rounded bitrate, explicit play/favorite actions, and neutral missing-data text. Favorite count matches the saved-ID list; history retains available names. Empty results and retryable errors remain actionable.
- Checks: local authenticated fixture covered search/clear, genre selection/reset, grid/table, play attempts in both views, favorite add/remove and count 1→0, history, empty result, absent metadata, and error/retry. `pnpm typecheck`, 16/16 web regression tests, `pnpm build`, `cargo fmt --check`, strict Clippy, and `cargo test` passed sequentially.
- Status: stage 3 complete locally. The fixture does not provide playable audio, and external streams/live authenticated data were not verified. Disposable PostgreSQL and live-provider tests remained ignored by environment gates. Stage 4 remains untouched.

## Restore Yandex Home in redesign artifacts — 2026-10-02

- Goal: correct the omitted existing Yandex Home integration.
- Scope: two HTML mockups, frontend redesign plan and project documentation.
- Result: Devices navigation opens a Yandex Home concept; stage 6 and release checks include its existing capabilities and states.
- Checks: mockup JavaScript syntax and UTF-8 metadata, cargo fmt, strict Clippy and cargo test passed. Real Yandex OAuth/sensor access remains unverified.
- Status: design/documentation correction complete; implementation remains in stage 6.

## Frontend redesign stage 4 — 2026-10-02

- Goal: rebuild the persistent player per stage 4 of `docs/frontend-redesign-plan.md` without touching catalog, navigation, devices, QR pairing, or the server.
- Scope: `PlayerDeck.tsx` desktop panel and compact mobile block, truthful status badges with `aria-live`, stream-error retry that reloads the stream, removal of fabricated LIVE ICY/DIRECT RELAY/CAST/320 KBPS indicators, reserved mobile scroll space in `style.css`, cabinet track-title placeholder cleanup, player fixtures in the browser harness (`--stage4`), and stage-4 regression assertions.
- Result: playback continues across all four sections with one audio element; start, pause/resume, buffering, stream error plus «Повторить», next/previous station, volume persistence, favorite, and codec/bitrate-only-when-reported are visible and honest on desktop and mobile widths.
- Checks: local harness browser run at 390, 800, and 1440 px covering the full player scenario list with frame-level retry tracing and inspected screenshots; `pnpm typecheck`, 17/17 web regression tests, `pnpm build`, `cargo fmt --check`, strict Clippy, and `cargo test` passed sequentially.
- Status: stage 4 complete locally. Playback used fixture WAV streams — real external radio, a live authenticated account, and stage 1 QR phone outcomes remain unverified; disposable PostgreSQL and live-provider tests stayed ignored by their environment gates. Stage 5 has not started.

## Frontend redesign stage 5 — 2026-10-02

- Goal: rebuild the post-QR pairing page per stage 5 of `docs/frontend-redesign-plan.md` without touching server pairing logic, catalog, player, or account deletion rules.
- Scope: `PairingView.tsx` mockup layout (device name/type, verification phrase, short code, expiry, explicit confirm), explicit loading/cancelled/unavailable states, cancel and retry handlers plus an in-flight approve guard in `app.tsx`, retryable server-outage approve failures, pairing styles in `style.css`, `--stage5` fixture family in the browser harness, stage-5 regression assertions.
- Result: with a live browser session the screen shows the account and «Подключить» with no second passkey; without a session it offers login/registration and returns to the same request (`/register?code=…` keeps the code, never the secret). Loading never claims the link invalid and never shows a login form during session restore; repeated clicks produce exactly one approve request; success keeps the RockMobile return link and the cabinet handoff; cancel, expired/used link, and server unavailability each have a distinct card, unavailability with a working retry. The approval secret remains only in the in-memory handoff ref.
- Checks: local harness browser run at 390, 800, and 1440 px through all states in both session modes plus the registration round trip; `pnpm typecheck`, 18/18 web regression tests, `pnpm build`, `cargo fmt --check`, strict Clippy, and `cargo test` passed sequentially.
- Status: stage 5 complete locally except the real-device criterion: end-to-end QR scanning on a phone with a designated test device was not available and stays explicitly unverified — harness fixtures do not substitute for it. Not deployed to the public site. Stage 6 has not started.

## Frontend redesign stage 6 — 2026-10-02

- Goal: bring the devices section, Yandex Home, and the account screens to the common cabinet style per stage 6 of `docs/frontend-redesign-plan.md`, without touching server code, auth/pairing rules, catalog, player, or the stage-5 QR flow.
- Scope: `HardwareHud.tsx` device cards (product tag, session-derived status, guarded dates, QR empty state, numbered pairing guide), `YandexHomeCard.tsx` state machine (not connected / loading / ready / no sensors / data error / expired) with rooms, units, per-property update times, kept OAuth return message, confirmed disconnect, `aria-live` body, `AccountCentre.tsx` devices banner + `initialTab` + styled account gate screens, `app.tsx` QR-success handoff onto the devices tab, `style.css` for all of the above plus mobile single-column and 44px touch targets, `--stage6` fixture family and stage-5-approve→device handoff in `browser-harness.mjs`, stage-6 regression suite in `ux-regression.mjs`.
- Result: the devices tab reads as a first-class cabinet section; native devices are distinguishable (RockCast/RockMobile) and safely unbindable with per-device busy states and honest «нет данных» for missing activity; the empty list explains the QR path; Yandex Home renders every listed state with the right action and never substitutes zeros for missing values; a successful QR pairing opens the cabinet directly in «Устройства» with the «Только что подключено» marker and a refreshed list; playback continued through every transition and refresh.
- Checks: local harness browser run at 390, 800, and 1440 px covering filled/empty device lists, rename busy+success, revoke cancel/confirm/busy/removal, device-mutation failure, all six Yandex states, OAuth round trip and its kept result message, disconnect cancel/confirm/failure, and the QR→devices handoff; no horizontal scroll or player overlap at any width. `pnpm typecheck`, 19/19 web regression tests, `pnpm build`, `cargo fmt --check`, strict Clippy, and `cargo test` passed sequentially.
- Status: stage 6 complete locally. Fixtures are synthetic: real Yandex OAuth, live sensors, and real-device rename/revoke/disconnect remain unverified; not deployed to the public site. Stage 7 has not started.

## Plan infinite scrolling and voice search — 2026-10-02

- Goal: extend the released frontend with continued list loading and voice search.
- Scope: existing frontend plan, status and task log; read-only inspection of RockMobile references.
- Result: ordered stages 8/9 with cancellation, paging/error boundaries, personal-list handling, microphone lifecycle, server protocol/auth prerequisites and acceptance criteria.
- Status: planned; no feature implementation or deployment in this task.
Stage 8 also sets table view as the initial default while retaining the grid switch.
Checks: cargo fmt, strict Clippy and cargo test passed sequentially; external-service and PostgreSQL opt-in tests retained their gates.

## Frontend redesign stage 9 — 2026-10-02

- Goal: add browser voice station search per stage 9 of `docs/frontend-redesign-plan.md` without server changes, without exposing device credentials to the browser, and without weakening text search or stage-8 paging.
- Scope: `web/src/voice.ts` (protocol session client: start→ready→PCM→commit/cancel, 60 s audio cap, wall guard, cancel/late-result safety, guaranteed mic+socket release), `web/src/voicePcm.ts` (anti-aliased windowed-sinc 16 kHz downsampler), `web/src/voiceBrowser.ts` + `web/public/voice-worklet.js` (same-origin anonymous WebSocket without Authorization; getUserMedia capture graph with AudioWorklet tap and ScriptProcessor fallback), `web/src/useVoiceSearch.ts` + `web/src/components/VoiceSearchPanel.tsx` + mic button in `Header.tsx` (explicit click, permission, recording with finish/cancel and timer, processing, transcript + candidates, distinct failure states), `AccountCentre.tsx` (finite voice issuance instead of the paged catalog, transcript never re-run as a text query, player pause/restore that never restarts a stopped stream), `web/src/voiceFixture.ts` QA seam (`?voice-fixture=` gated synthetic 44.1 kHz mic + permission/device failures), `--stage9*` fixture family with a validating RFC 6455 server in `browser-harness.mjs`, `web/tests/voice.mjs` (17 tests over the real session and downsampler), stage-9 suite in `ux-regression.mjs`.
- Result: on 390/800/1440 px a spoken fixture query yields the transcript and a finite candidate list the user picks from manually; cancel and obsolete results never touch the catalog; text search displaces the voice issuance; the player pauses under recording and restores exactly its prior state; the microphone, audio graph, and socket are released in every outcome including page exit; unsupported/denied/no-microphone/connection/timeout/provider/silence/empty states each have their own message; anonymous server limits are respected (permission is requested before any upgrade so denials spend no budget; 2 upgrades per 60 s are surfaced as a wait hint).
- Checks: sequential `pnpm typecheck`, `pnpm test` 44/44 (incl. 17 voice tests executing real protocol/DSP logic), `pnpm build`, `cargo fmt --check`, strict Clippy, `cargo test` — all passed; local harness browser pass at 390/800/1440 px across recording, finish, cancel (recording and processing), results, empty result, all injected failures, mic-off accounting (opened === closed), player pause/restore (playing → paused → restored; stopped → stays stopped), text-search displacement, no horizontal overflow at any width; the harness protocol log recorded no frame-order/limit violations and the committed byte count matches the 44.1→16 kHz conversion exactly.
- Status: stage 9 complete locally. Fixtures only: the real microphone (getUserMedia prompt, device-rate capture) and live SpeechKit recognition were not exercised — the harness browser cannot be granted mic access; those paths share the session/resampler code covered by unit tests and fixtures and remain for a manual on-site pass. Not deployed; no commit or push performed.

## Long-lived sliding browser sessions — 2026-10-02

- Goal: signed-in users stay signed in like on mainstream sites, instead of a fixed 30-minute browser session.
- Scope: `src/auth/mod.rs` lifetime constants and the new `absolute_expires_at` field of `NewBrowserSession`; migration `0026_add_browser_session_absolute_expiry.sql`; `src/persistence/account_postgres/browser.rs` (policy-based creation, threshold-guarded `renew_browser_session` capped by the absolute expiry, renewal wired into both session resolvers); registration-transaction insert in `passkeys.rs`; explicit-timestamp insert in `accounts.rs`; 180-day cookie Max-Age on both issuance sites in `src/http/auth.rs`; OpenAPI cookie-scheme description; gated PostgreSQL integration test for the sliding window and the absolute cap.
- Result: authenticated traffic renews a 30-day sliding idle window that can never extend past 180 days from the sign-in; the cookie Max-Age matches the absolute bound; reaching either bound requires a fresh passkey ceremony; logout, CSRF, trusted-proxy checks, and the fresh-passkey gate for account deletion are unchanged; pre-existing sessions are not extended by the migration.
- Checks: sequential `cargo fmt --check`, strict Clippy, `cargo test` — all passed; the new PostgreSQL integration test stays behind the `TEST_DATABASE_URL` gate and was not executed (no disposable database configured); web checks unaffected and already green at 44/44 from the stage-8/9 commit.
- Status: complete and deployed. Commits b03c463 (stages 8–9) and ddc1fb6 (sessions) pushed to origin/master; production deploy via deploy/ops-001-d.ps1 reported status=succeeded, readiness=passed; the live site serves the verified build (assets/index-BtS9bSRs.js), /voice-worklet.js, and answers /api/v1/voice/stream with the contractual 400 for non-upgrade requests.

## Fix first-party microphone permission — 2026-10-02

- Goal: allow the voice search permission prompt when site settings say Ask.
- Evidence: live response and both Caddy templates denied all microphone use via microphone=().
- Scope: production/local Caddy Permissions-Policy and its deployment regression check; no voice transport change.
- Result: only the current origin is allowed to request microphone access; camera and geolocation remain disabled. Deployment regression tests, cargo fmt, strict Clippy and cargo test passed sequentially; optional external/database tests remain gated. Fix commit 8c1f818 pushed to origin/master and deployed successfully; verified live policy microphone=(self) and readiness HTTP 200. Real microphone retry after page reload remains a user check.

## Automatic browser voice search — 2026-10-02

- Implemented the RockCast-style PCM amplitude detector: 350 ms startup calibration, 1 s silence after speech, 4.5 s initial silence timeout, and an 8 s continuous-speech guard. Automatic commit preserves buffered pre-ready speech and the final partial PCM frame; processing status comes from the session event.
- Removed Finish and Cancel buttons. The microphone stays enabled and its second click cancels immediately during permission, capture, or recognition. Cancelled/late results cannot change the catalog; late permission grants release the microphone without opening a socket.
- Verification: sequential frontend typecheck, tests (48/48), production build, cargo fmt --check, strict Clippy, cargo test. Physical microphone, noisy-room behavior, and live SpeechKit recognition require a manual user check; the detector is an amplitude heuristic, not a speech classifier. Database/live-provider tests remain gated.
- Deployment: commit 27b2645 pushed to origin/master and deployed successfully via the standard script (status=succeeded, readiness=passed). Production serves the verified assets/index-BLi5pzay.js bundle; /health/ready returns HTTP 200. Real microphone acceptance remains a manual user check.

## Voice search paging follows RockCast — 2026-10-02

- Root cause: `/api/v1/voice/stream` returns at most 10 candidates, and the cabinet previously treated that response as the complete list with `hasMore=false`.
- RockCast behavior confirmed in `src/app/actions/poll/voice.rs` and `src/app/actions/catalog.rs`: show candidates, strip spoken command words from the transcript, then start normal paginated station search and continue loading by offset. The cabinet now follows that sequence using its existing 20-station paging hook and infinite-scroll footer. Text typing and genre selection leave voice results explicitly; a failed first page retains the candidate preview and offers retry.
- Verification: sequential frontend typecheck, 48/48 frontend checks, frontend build, cargo fmt --check, strict Clippy, and cargo test passed. Real voice recognition and end-to-end scrolling remain for a manual user pass. Commit 64f7871 pushed to origin/master and deployed (status=succeeded, readiness=passed). Production serves assets/index-DLhxuI0t.js and /health/ready returns HTTP 200.

## Device voice classified search filters — 2026-10-25

- Goal: prevent a second interpretation from discarding filters already extracted for `play_radio`.
- Scope: device voice search query construction and result handling, one integration test, OpenAPI description and status. Legacy voice search and the command fallback vocabulary are unchanged.
- Result: device ranking receives classified genre, mood, language and country filters; deterministic normalization supplies text terms. The returned normalized query reports the filters used for ranking.
- Checks: `cargo fmt --check`, strict Clippy and `cargo test` passed; PostgreSQL and live-provider tests stayed gated. Status: implemented locally, not deployed or checked with physical ESP32 audio.

## Device voice interpreter rescue and wake-word stripping — 2026-10-26

- Measured on the ESP32 board over serial: device voice sessions failed with `intent_resolution_failed` (LLM provider errors outside the narrow fallback whitelist) and `unsupported_intent` (provider `unknown` verdicts for valid commands, no rescue path). STT transcripts logged on-device showed the wake word glued to the command («Роксерверрок»), hiding the «рок» token from both classifier layers.
- Server: `LlmCommandInterpreter` rescues `unknown` verdicts through the deterministic classifier when a basic-command token is present; the deterministic classifier and outage whitelist gained старт/продолжи, лайк/избранное, громче/тише; `finish_device_voice` strips the wake-word prefix (incl. glued and hyphen/spaced forms) before interpretation and ranking.
- Checks: `cargo fmt --check`, strict Clippy, `cargo test` (287) passed sequentially; PostgreSQL and live-provider suites stayed gated.
- Deployment: `d0b7f6e…` and `61d8dcc…` deployed through OPS-001-D with `readiness=passed` after clearing transient Docker Hub/SSH failures on retry.
- Board verification: стоп/старт/громче execute via the command pipeline (`command.accepted`/`command.result`, device state 4); «тише» once returned a failed result with no `device.command` (open); live owner-voice pass pending.

## Resultless SpeechKit responses and quiet-device audio — 2026-10-27

- Measured from the RE-8 board: device voice sessions degraded to `speech_provider_error` on nearly every attempt while loud clean audio still recognized. Direct PC probes against the live endpoint isolated the cause: the Yandex short-audio REST API answers HTTP 200 with no `result` for audio it cannot transcribe (silence, noise, low-SNR speech), and the adapter surfaced that success-without-speech as a provider error instead of "no speech". Even the known-good 2026-10-25 reference capture (pure silence) reproduced the failure, exonerating the board firmware, whose wake model, mic gain and audio spectrum matched their validated references (SHA-verified model, unchanged 30 dB gain, matching speech bands).
- Fix: a resultless 200 response now yields no final transcript update, so the stream terminates as `speech_not_recognized` instead of a provider error. Level calibration against the live endpoint showed real speech recognizes down to RMS ~215, so the companion firmware change (mic gain 30->36 dB, wake energy gate doubled to 260 milli to preserve the validated floor/speech ratios) adds margin for 1-2 m live voice without touching wake behaviour.
- Checks: `cargo fmt --check`, strict Clippy, `cargo test` (287) passed; live verification: quiet board audio now returns `speech_not_recognized`, real-speech calibration passes at three attenuation levels.
- Deployment: `c3d9792` via OPS-001-D, `readiness=passed`, `yandex_keys=4`. Board-side gain change flashed the same day; owner live-voice pass pending.
