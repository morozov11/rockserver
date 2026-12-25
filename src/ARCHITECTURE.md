# Source map

Use this file to choose a starting module before reading implementation details. It is a navigation
aid, not a second API contract: `AGENTS.md`, `api/openapi.yaml`, migrations, and the code remain
authoritative.

## Dependency direction

`main.rs` composes configured implementations. `http` maps transport to domain contracts. Domain
modules define validated models, decisions, and provider/storage traits. `persistence` and
`providers` implement those contracts and contain SQL or external-service mechanics. Transport,
SQL, credentials, and provider DTOs must not leak into domain models. Public HTTP behavior belongs
in `api/openapi.yaml`; request handling must not crawl catalog providers or perform background
import work.

## Root modules

| Module | Responsibility | Read first when changing… |
| --- | --- | --- |
| `account_cleanup` | Preview-first, exact-target staging cleanup boundary. | Operator cleanup behavior. |
| `admin`, `admin_bootstrap` | Administrator credentials, sessions, and one-shot bootstrap. | Admin identity or access. |
| `auth` | Passkey account, browser session, device pairing, and native-session contracts. | User/device authentication. |
| `catalog` | Catalog records, shared release validation, and controlled imports. | Station catalog ownership or imports. |
| `config`, `telemetry` | Process configuration validation and safe structured logs. | Startup configuration or operational logging. |
| `dashboard` | Owner-scoped bounded Weather/PC/Home snapshot contract, content ETag/monotonic revisions, deterministic normalization, PC card config, and read service. | Dashboard read model, provenance/dedup, delivery revisions, or limits. |
| `grpc` | Vendored `embed.v1`/`llm.v1`/`stt.v1`/`google.rpc` schemas compiled by `build.rs` into tonic/prost types. | Neural-service contract types. |
| `integration_reads` | Shared owner-scoped HA and Yandex Smart Home server reads reused by browser projections and dashboard snapshots. | Owner integration read paths, allowlist/revocation boundaries. |
| `device_control` | Transport-free protocol-v1 models, validation, lifecycle, and store contract. | Any control model or persisted control record. |
| `device_control_auth` | Server-derived native principal for control ingress. | Control authentication only. |
| `device_control_command` | Owner-scoped command admission, idempotency, delivery, and terminal results. | Executing a typed control command. |
| `device_control_intent` | Deterministic, non-executing intent-to-plan resolution. | Text/voice intent planning; never dispatch here. |
| `device_control_presence`, `device_control_state` | Bounded live connection registry, presence, state cache, and internal fan-out. | Connection lifetime or observed device state. |
| `http` | Axum DTOs, authentication at transport boundaries, routing, errors, and WebSocket lifecycle. | HTTP/WebSocket behavior or OpenAPI changes. |
| `listening` | Relay listening-history domain (sessions, ICY observation intervals, owner-scoped station/song read models, limits, validation, `ListeningStore` read/write trait), bounded non-blocking recorder with ordered writer, stuck-session maintenance sweeper (no automatic history purge), in-memory fake, and unit tests. | Relay listening records, history persistence/read semantics, or maintenance. |
| `mobile_export` | Deterministic SQLite export for RockMobile offline catalog use. | Mobile catalog export. |
| `personal_data` | Account-owned favourites and playback-history sync domain: validated records, last-writer-wins merge, bounds, retention, and the store contract. | Personal-data sync records, limits, or persistence. |
| `recording` | Owner-only track-recording domain (formats/storage modes, validation, settings and finalized metadata `RecordingStore`), bounded MP3/AAC-ADTS passthrough frame cutters, Ogg/Vorbis/Opus page/CRC/packet parser and standalone Ogg writer, `TrackRecorder` state machine, safe relative paths, in-memory fake, and unit tests. | Recording metadata, codec sniffing/repacking, title boundaries, discard/finalize semantics, or persistence contracts. |
| `persistence` | PostgreSQL implementations, migrations, and startup backend selection. | SQL, durable state, or repository wiring. |
| `providers` | Bounded adapters for Radio Browser, Yandex, and the neural-service clients. | External-service request/response mechanics. |
| `providers/embedder/` | gRPC client of the embedding service (`embed.v1`): config, deadline/breaker client, error mapping, switchable search adapter, versioned-table backfill, and the startup lifecycle. | Embedding-service calls or the versioned vector table. |
| `providers/llm/` | gRPC client of the LLM service (`llm.v1`): config, deadline/breaker client, response mapping, query-parser and command-interpreter adapters with deterministic fallback, and the language source. | Intent or command parsing against the LLM service. |
| `providers/stt/` | gRPC client of the STT service (`stt.v1`): config, deadline/breaker client, error classification, the WebSocket-to-`Recognize` proxy session, and the language source. | Audio recognition against the STT service. |
| `search` | Normalized query, parsing/embedding traits, filters, ranking, and station repository contract. | Search meaning, ranking, or repository-neutral behavior. |
| `station_icons` | Persistent storage, normalization, and coordinator for station-icon artifacts. | Station icons, storage, or background icon import. |
| `voice` | Provider-neutral voice-command models with their validation invariants, and the transcript DTO shared by the STT proxy and the voice transport. | Recognized-command flow. |

The `voice_command` module in `lib.rs` is a compatibility re-export; new code uses `voice` directly.

## Focused submodule maps

- `station_icons/` separates domain models/normalization, filesystem atomic storage, external HTTP/HTML favicon fetching, and PostgreSQL import job coordination. Its root is a stable facade.
- `device_control/` separates foundation IDs/time, validation, manifest metadata, runtime state,
  command payloads, command lifecycle, revision ordering, and the store contract. Its root is a
  stable facade; add a new concept to its owning file rather than to the facade.
- `persistence/account_postgres/` groups account, browser, passkey, pairing, rate-limit, cleanup,
  and native-session flows. `rows.rs` owns private SQL row conversions; it is not a domain-model
- `persistence/embedding_version/` owns the versioned `station_embeddings_v{N}` storage: the canonical `stations.fields_hash` format, `ensure_table` schema verification, pending reads, and import-race-safe vector writes on one advisory-locked connection.
  home.
- `http/control/` keeps protocol framing/serialization (`protocol.rs`), revision admission and validation (`state.rs`), client-claimed structured voice commands and their per-connection in-flight budget (`voice_ingest.rs`, tests in `voice_ingest_tests.rs` with `support.rs`, `ws.rs`, and thematic suites), off-loop owner-scoped dashboard subscription delivery (`dashboard.rs`, `dashboard.subscribe`/`dashboard.snapshot`/`dashboard.unchanged`), and transport/unit tests (`tests.rs`) apart from the WebSocket ingress lifecycle (`control.rs`).
- `http/endpoints/` separates Axum route definitions (`routes.rs`) and state assembly via
  `RouterBuilder` (`builder.rs`) from endpoint convenience facades and unit tests (`tests.rs`).
- `personal_data/` separates domain sync records, limits, and the `PersonalDataStore` trait (`domain.rs`) from the in-memory merge/retention implementation (`in_memory.rs`) and unit test coverage (`tests.rs`). Its root is a stable facade.
- `listening/` separates listening-history domain models, validation, and `ListeningStore` read/write methods (`domain.rs`) from the bounded queue/background writer (`recorder.rs`), periodic stuck-session sweeper (`maintenance.rs`, no automatic retention/purge), deterministic in-memory store (`in_memory.rs`), and unit tests (`tests.rs`, `read_tests.rs`); SQL persistence and owner-scoped PostgreSQL reads live in `persistence/listening_postgres.rs`.
- `http/relay/` keeps transport/access routing in `relay.rs`, bounded ICY parsing and metadata snapshot reads separate, and per-connection listening tracking/event emission in `listening.rs`. `http/browser_listening.rs` owns the owner-scoped browser read endpoints' trusted-proxy/cookie authentication, strict query parsing, pagination lookahead, and identity-free DTOs; routes are registered in `http/endpoints/routes.rs`.
- `http/recording_tap/` (with facade `http/recording_tap.rs`) is the owner-only relay recording coordinator: `types.rs` (bounded producer queue and forged `ListenerIdentity` gate), `service.rs` (app wiring and ~2 s settings poll), `worker.rs`/`lifecycle.rs` (verified start, settings/capability handling, active slots, cleanup), `finalize.rs` (ready/commit validation then bounded metadata insert), `telemetry.rs` (bounded recording counters), and `tests.rs`/`worker_tests.rs`; `http/relay.rs`/`listening.rs` call the tap only for authenticated owner relay sessions.
- `http/ha_bridge/` implements the Home Assistant bridge protocol behind the `http/ha_bridge.rs` facade: `protocol.rs`/`types.rs` (v1/v2 frames, strict capability/payload validation), `connection.rs`/`handlers.rs`/`session.rs` (WebSocket loop, hello/welcome/heartbeat, close priority), `registry.rs` (one active v2 bridge per owner, outbound queue/limits/epochs), `recording_transport.rs`/`manage.rs` (recordings start/chunks/finish/ready/commit/discard and sticky remote errors, `start_recording_verified`, settings push), `read.rs` (browser overview `recording` block/status reads), `io.rs`, and hub/protocol unit tests (`tests.rs`, `tests_hub.rs`, `tests_protocol.rs`).
- `http/browser_recording.rs` owns the owner-scoped `GET /api/v1/browser/recordings` list and `PUT /api/v1/browser/home-assistant/recording`; `http/browser_query.rs` holds shared strict percent-decoding/UTF-8 query validation, bounded integer parsing, fallible RFC3339 formatting, and browser error helpers also used by `browser_listening.rs`.
- `recording/` separates the facade/domain/validation (`domain.rs`, `validation.rs`, `in_memory.rs`), safe path generation (`paths.rs`, checked UTC offsets, full-UUID names), the codec pipeline (`audio.rs`; `audio/sniff.rs`, `audio/mp3.rs`, `audio/adts.rs`; `audio/ogg.rs` with `ogg/{page,vorbis,vorbis_setup,opus,demux,writer}.rs`), and the transport-free composition lifecycle (`recorder.rs`/`recorder/{types,session,pipeline}.rs`, `track.rs`). Unit suites are split into `tests.rs`, `read_tests.rs`, `paths_tests.rs`, `recorder_tests.rs`, `recorder_stream_tests.rs`, `ogg_recorder_tests.rs`, `ogg_recorder_edge_tests.rs`, and `audio/{tests,ogg_tests,writer_tests,ogg_validation_tests}.rs`; synthetic header fixtures live in `tests/fixtures/recording/`. SQL persistence is `persistence/recording_postgres.rs` (also exports the migration 0033 schema semantics through the shared migrations directory).
- `dashboard/` separates the versioned bounded contract and device envelope (`model.rs`), content ETag/monotonic owner revisions (`revision.rs`), server-configurable PC mapping (`config.rs`), deterministic normalization (`builder.rs` over `builder/cards.rs` and `builder/util.rs`), and owner-scoped read orchestration (`service.rs`); unit tests are split under `tests/{support,snapshots,bounds}.rs` plus `revision_tests.rs`. `http/dashboard/` separates browser (`browser.rs`), device HTTP ETag/304 (`device.rs`), and shared service composition (`common.rs`).
- `admin/` separates administrator identity models, DTOs, and the `AdminStore` trait (`domain.rs`) from deterministic in-memory session and credential tracking (`fake.rs`) and unit tests (`tests.rs`). Its root is a stable facade.
- `device_control_command/` separates station catalog resolution (`catalog.rs`), target capability and role validation (`target_validation.rs`), and the stateful in-flight command router lifecycle (`router.rs`) with dedicated unit test coverage (`tests.rs`). Its root is a stable facade.
- `http/voice/` is a thin transport facade: `stream.rs` runs one voice WebSocket session
  (admission, the STT proxy, the `select!` loop over client frames and service events), `search.rs`
  resolves the final transcript of legacy sessions, `transcript.rs` serves the transcript-only
  endpoint, `protocol.rs` holds wire DTOs and the frozen error vocabulary, and `mapping.rs` maps
  STT service failures onto those public codes.
- `http/voice/device/` starts from `device.rs`, the device session on the public voice WebSocket
  (admission against the manifest, interpretation, framing). `execution.rs` executes one structured
  command for both input channels, `intent_mapping.rs` translates intents and errors onto the
  device-control vocabularies, `query.rs` holds the wake-word and ranking-term text rules, and
  `favourites.rs` implements the `add_favorite` intent.
- `providers/stt/` separates the tonic client with its stream-outcome recording (`client.rs`),
  environment configuration (`config.rs`), error classification (`error.rs`), the service trait and
  stream wrappers (`traits.rs`), the WebSocket-to-`Recognize` proxy session (`proxy.rs`), and the
  language source (`language_source.rs`), with unit tests in `tests/client.rs` (in-process tonic
  server) and `tests/proxy.rs` (trait fake).
- `search/` separates domain query and station models and the `StationRepository` trait (`domain.rs`), in-memory and unavailable pinned repository implementations (`in_memory.rs`), and the multi-stage search service and progressive genre fallback orchestration (`service.rs`). Its root is a stable facade.
- `tests/openapi_contract/` separates OpenAPI contract verification by domain area (`surface.rs`, `dashboard.rs`, `device_control.rs`, `device_catalog.rs`, `voice_stream.rs`, `search.rs`, `personal_sync.rs`, `ha_bridge.rs`, `relay.rs`, `listening.rs`, `recording.rs`) with shared schema validators and fixture specifications in `common.rs`.
- Bridge/recording integration suites live in `tests/ha_bridge_protocol_api.rs` (+ thematic `tests/ha_bridge_protocol_api/` modules), `tests/recording_api.rs` (+ `tests/recording_api/`), `tests/recording_api_logs.rs`, and `tests/relay_recording_api.rs` (+ `tests/relay_recording_api/`); all use deterministic fake stores/bridges and local synthetic streams, not live HA or external audio.
- `tests/voice_stream_api.rs` and `tests/voice_command_api.rs` keep the frozen public voice
  expectations, driven by an in-process fake of the STT service contract; `tests/voice_stt_proxy_api.rs`
  covers the E7 proxy behavior itself through thematic submodules under
  `tests/voice_stt_proxy_api/` (`fallback.rs`, `cycle.rs`, `service_errors.rs`, `transcripts.rs`,
  `compatibility.rs`, `limits.rs`) with the shared fake and WebSocket client in `common.rs`.
- `tests/postgres_integration/` separates database integration coverage into focused thematic submodules (`admin.rs`, `account.rs`, `account_cleanup.rs`, `yandex_home.rs`, `device_control.rs`, `migrations.rs`, `shared_catalog.rs`, `personal_data.rs`, `listening/`, `ha_bridge/`, `recording/`) behind a single test binary target with shared inspection helpers in `common.rs`.

## Tests and safe reading order

Unit tests sit in the owning module or its private `tests.rs` sibling and use deterministic fakes.
Cross-boundary API and PostgreSQL coverage is organized into thematic submodules under `tests/`
(e.g. `tests/openapi_contract/`, `tests/postgres_integration/`) behind minimal facades; integration
tests must not be merged into multi-thousand-line single files. Tests that need a real PostgreSQL or
reference data are explicitly ignored and must be run only with owner authorization; no test calls a
real recognizer, LLM, or external network. For a change, read the root module, its focused
submodule map, the nearest unit test, and then the external contract or integration test. Do not load
unrelated provider, SQL, or fixture code first.
