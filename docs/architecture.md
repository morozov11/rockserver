# Architecture outline

## Scope and boundaries

RockServer owns remote station discovery: accepting a natural-language query, interpreting it, searching a catalog, ranking candidates, and returning stream metadata. It does not own the Windows UI or audio playback. Those remain in RockCast, which also retains a local catalog fallback.

## Search request flow

1. RockCast sends a request to the versioned search endpoint.
2. The HTTP layer validates the DTO and assigns a request ID.
3. `QueryParser` receives only validated request text and locale and returns provider-neutral terms, tags, language, and country intent. `LlmQueryParser` receives its JSON through provider-neutral `LlmProvider`; `YandexLlmProvider` is selected only with both Yandex environment settings. The deterministic parser is the default and failure fallback; no parser or LLM provider receives catalog rows.
4. The optional `EmbeddingProvider` receives only query text. The current concrete provider is an explicitly development-only deterministic fixture selected by environment; production query parsing is available through the separate Yandex LLM adapter, while production embeddings remain future work.
5. The search domain owns hard language/country filters, exclusions, the fixed hybrid formula, stable ordering, and limit.
6. `StationRepository` executes those rules. The in-memory backend ignores embeddings and uses the shared metadata ranker. PostgreSQL applies hard filters and exclusions first, optionally joins only model/version/dimension-compatible station embeddings, computes exact cosine hybrid scores, orders score descending then station ID ascending, and applies limit last.
7. Provider failure or absent/incompatible embeddings degrade to metadata ranking without changing the HTTP result shape. Repository failure still maps to the existing 500 behavior.
8. The HTTP layer maps normalized intent and ranked domain results to the contract DTO.
9. RockCast selects a result and passes its stream URL to the existing playback controller after the next integration stage.

Provider failures degrade predictably today. Query parsing and embeddings live behind traits and tests use deterministic fakes. The request path never crawls Radio Browser, writes station embeddings, or probes streams; importing, embedding backfill, and future health checking are controlled background concerns.

## Current catalog import flow

Radio Browser import is a separate one-shot process, not part of the HTTP router, search service, readiness probe, or server startup:

1. `import_radio_browser` validates that `DATABASE_URL` is present and loads bounded Radio Browser configuration.
2. `PostgresImportStore` connects and applies the same embedded versioned migrations used by the HTTP PostgreSQL backend.
3. `CatalogImporter` creates a durable `started` run through the import-only persistence trait.
4. `RadioBrowserClient`, behind the import-provider trait, requests bounded pages from `/json/stations/search` with `hidebroken=true`, stable name ordering, absolute offset, explicit limit, timeout, response-size cap, and descriptive User-Agent.
5. The provider maps each upstream DTO into the provider-neutral `ImportedStation` model or increments the skip count. Mapping validates provider UUID, last upstream check, name, and resolved stream URL; it deterministically normalizes optional homepage, tags, language code, country code, codec, and bitrate. Language selection scans all valid codes, prefers the first two-letter code, and falls back to the first three-letter code only when no two-letter code exists.
6. Before persistence, `CatalogImporter` requires every record source to equal the provider source that owns the run. A mismatch rejects the whole normalized page, increments failed counts, records a sanitized terminal failure, and performs no upsert.
7. `PostgresImportStore` transactionally upserts each page by `(source, source_station_id)` and the matching stream identity. It verifies that the explicit source belongs to the still-started run and uses that argument for writes instead of trusting record source fields. Only Radio Browser-owned rows are updated; built-in rows use a separate `builtin` ownership namespace.
8. A short upstream page or the configured maximum page count ends a successful run. Provider or persistence failure records a terminal failed run with partial counts and a sanitized summary. Missing upstream rows are retained; RS-006 performs no deletion or disable sweep.

The provider does not depend on `StationRepository`, and HTTP search does not depend on the provider client. PostgreSQL search sees imported rows through the existing catalog schema after a successful transaction, without introducing network I/O into the request path.

## Current HTTP service

The crate is split into a reusable library and a thin process entry point. The library builds the Axum router, owns configuration and telemetry setup, and exposes the serving boundary so application behavior can be tested without starting a process. The binary loads configuration, binds the listener, and supplies the Ctrl+C shutdown signal.

The operational routes remain outside the versioned public API:

- `GET /health/live` reports that the process is running.
- `GET /health/ready` returns 200/`ok` for the in-memory backend and checks `SELECT 1` for PostgreSQL, returning 503/`not_ready` if the database is unavailable.

Liveness always returns the stable JSON model `{"status":"ok"}` and never depends on PostgreSQL. Request spans are produced by the HTTP tracing middleware and application events use structured JSON tracing; logs never contain request text, transcripts, or audio (guarded by `tests/logs_no_request_text_api.rs`). The listener defaults to `127.0.0.1:3000` and can be overridden with `ROCKSERVER_BIND_ADDR`.

Process metrics (roadmap E10) live in the bounded `src/metrics/` registry: service calls, failures (by contract reason), latencies, and circuit-breaker rejections per neural service and operation; parser and embedding fallbacks; search stage and total latency histograms by language; recognition sources (service-reported provider/model/fallback, with client-claimed transcripts labeled as claims); embedding-table coverage gauges; per-endpoint search-timeout counters; the voice `commit`→result histogram; and rate-limit rejections. The export is a Prometheus text document at `GET /api/v1/admin/metrics` behind the administrator Bearer session plus a periodic snapshot in the log, so no new deployment service is required.

Admission control is layered: process-wide anonymous budgets, then per-client limits on `POST /api/v1/search`, the voice WebSocket, and `POST /api/v1/voice/command` (E10). The per-client scope is the forwarded identity a trusted proxy reported, an authenticated principal, or the shared fail-closed `direct-peer` bucket — identity forwarded by direct peers is never trusted. Limits are environment-configurable with safe defaults (search 30/min, voice stream 4/min, voice command 8/min) and rejections answer `rate_limited` with `details.limit_scope=client` and `Retry-After`.

## Search and voice-command APIs

`api/openapi.yaml` is the source of truth for `POST /api/v1/search` and the voice-command boundary. `POST /api/v1/search` keeps its established schema and behavior. `POST /api/v1/voice/command` accepts a client-supplied, already-recognized `transcript`; it is available anonymously under public limits or with the legacy deployment Bearer or a current native-session Bearer. The route accepts the same locale, result-limit, and exclusion controls, then invokes the existing `SearchService` rather than a parallel search implementation. Its response returns the trimmed transcript, normalized query, ranked station list, and `selected_station`, which is the first result or `null` when no station matches.

The JSON voice boundary deliberately accepts no audio. The WebSocket `GET /api/v1/voice/stream` begins with a validated `start` event, accepts PCM signed 16-bit little-endian mono binary chunks, emits transcript updates from the STT service, and commits the final transcript into the same `SearchService`. It admits anonymous sessions under public limits, legacy deployment-Bearer sessions, and current native-device sessions; the latter can enter the explicit `voice.main` device-command flow. Each chunk is limited to 32 KiB, a session to 2 MiB or 60 seconds of audio, provider operations to 15 seconds, and final search to five seconds. Protocol and provider failures use terminal `error` events with the standard `code`, `message`, `request_id`, and `details` fields.

Audio recognition is proxied to the neural STT service over the `stt.v1` gRPC contract (E7); `rockserver` calls no speech recognizer itself and holds no SpeechKit credentials. `SttService` is the provider-neutral boundary, `SttClient` the tonic implementation (bearer auth, correlation id, a `grpc-timeout` of the whole session, one circuit breaker), and `SttVoiceSession` the per-connection proxy: audio goes through a bounded request queue (backpressure on the socket reader), service events through a bounded event queue, `Commit` half-closes the request side, and a drop or cancel releases the stream without a final. The public limits are enforced before a chunk is queued, and every service failure maps onto a code the voice protocol already had. The session language is resolved through the E5 communication chain (account setting, then the start frame's locale, then `en`, restricted to published languages). The deprecated `recognizer_mode` start field is validated against its frozen vocabulary and otherwise ignored. Startup wires the client only when `ROCKSERVER_STT_ADDR` is set; otherwise every voice WebSocket session answers `speech_provider_unavailable` while text search and the transcript endpoint keep working. Tests inject deterministic fakes of the service contract and never call an external network.

Voice input has three forms (owner decision 8): audio through the proxy above; already-recognized text through `POST /api/v1/voice/command`, recorded with the source label `client_claimed`; and an already-structured `VoiceCommand`, accepted only on the authenticated device-control channel as a `voice.command` message from a device that declared the `voice_endpoint` role and the `voice.main` surface. Structured payloads are validated as untrusted data with the shared `VoiceCommand::validate` invariants and executed off the socket loop under a per-connection in-flight budget; the public voice WebSocket rejects them with `protocol_error`.

After STT yields final text, `CommandInterpreter` is the provider-neutral boundary for full player commands. `LlmCommandInterpreter` asks an `LlmProvider` for strict structured output and deserializes it directly into `VoiceCommand`/`Intent`/`RadioQuery`; local code only normalizes bounded values and validates intent-specific invariants. There is no second heuristic command parser. Search commands can subsequently be mapped into the established search path, while playback-control intents remain independent of catalog access.

The HTTP layer owns DTO deserialization, defaults, validation, request IDs, and `ErrorResponse` mapping. Query interpretation, embedding generation, ranking semantics, and persistence use separate boundaries. `LlmQueryParser` sends a fixed instruction and JSON-encoded command/locale to `LlmProvider`, requires an intent JSON Schema, and locally validates the bounded response; the Yandex implementation applies `Api-Key` authentication, status checks, response-size and timeout limits without logging its secret or raw upstream payload. The search domain owns the repository-neutral meaning of hard filtering, exclusions, deterministic scoring, score-descending/station-ID-ascending ordering, and final limit. `StationRepository` returns ranked domain models and exposes the readiness check. PostgreSQL executes those rules in SQL so it can filter, order, and limit before transferring rows; the in-memory fallback applies metadata rules in Rust. This avoids leaking SQL/vector types into the domain while keeping large-catalog work out of the HTTP and provider layers.

## Device-control playback projection

A paired RockCast publishes revisioned runtime playback state through the authenticated device WebSocket. RockServer validates an optional bounded `track_title`, stores the player state, and includes it in the owner-scoped REST/WebSocket directory projection. The title is display metadata only; `station_id` remains identity and command routing is unchanged. RockMobile resolves that ID through the exact station catalog endpoint, with its verified offline catalog as fallback, and renders the title only when present.

## Persistence

At startup, `DATABASE_URL` is required; the service connects through SQLx, applies embedded versioned migrations from `migrations/`, and selects `PostgresStationRepository`. The schema separates station metadata from playable stream URLs, enforces stable IDs, positive bitrates, valid health states, at most one primary stream per station, timestamps, and useful metadata/relationship indexes. A second idempotent migration seeds PostgreSQL with the same six development stations used by isolated tests. The RS-006 migration adds provider ownership to stations and streams, unique source identities for idempotent upsert, and `import_runs` with status, counts, timestamps, and safe error summaries. Existing seed rows are backfilled as `builtin`; Radio Browser rows use `radio_browser`.

Migration `0030_add_station_fields_hash_and_embeddings_v1.sql` introduces versioned embedding tables (`station_embeddings_v1`), indexed with cosine HNSW and keyed by `stations.fields_hash`. Candidates in the vector search branch are joined against current station fields. The gRPC `embed.v1` service handles embeddings. The legacy `station_embeddings` table and earlier indexes (0004/0005/0027/0028) remain in migrations history but are no longer accessed.

The controlled `backfill_embeddings` binary requires PostgreSQL and a running `embed.v1` service (`ROCKSERVER_EMBEDDER_ADDR`). It operates with `--version N` to incrementally backfill missing or stale vectors without table locks. It is not called during HTTP startup or `POST /api/v1/search`. Catalog import and backfill are separate maintenance commands; Radio Browser ownership/import semantics remain unchanged.

The `account_cleanup` binary is a separate staging operator boundary. Its default command is a
read-only inventory of account, passkey, identity, device, native-session, refresh-token,
browser-session, pairing, WebAuthn-challenge, and audit rows with secret and personal-data fields
redacted. An apply command accepts one UUID and an exact action-specific confirmation phrase;
account deactivation and device/passkey revocation are transactional, auditable, and retain rows
for recovery review. It never merges accounts, infers test ownership from names/age, or removes
browser/Google Password Manager entries. It requires the non-secret
`ROCKSERVER_CLEANUP_ENV=staging` guard, and the deployment wrapper exposes it only through the
existing root-scoped operator command path.

The RM-012-A migration adds account-owned personal data: `favourite_records` and
`history_records` keyed by `(user_id, record_id)` with nullable station and deletion markers,
plus one shared monotonic revision sequence used as the per-account sync cursor. Pushes apply
last-writer-wins on `updated_at` inside the synchronize transaction; live collections stay
bounded at 500 rows each, history past 90 days expires at push time, tombstones are
garbage-collected after 90 days, and rows of accounts deleted more than 30 days ago are purged
by the retention sweep. `POST /api/v1/sync` authenticates with the native device-session Bearer
and returns the account delta plus echoes of pushed records, so a rejected stale push never
loops.

The production process requires `DATABASE_URL` and connects its PostgreSQL station, account, and administrator stores at startup. In-memory repositories are retained for isolated tests and explicit library/router construction, not as a process-startup fallback. SQL uses runtime-checked queries rather than compile-time query macros, so normal builds do not require a live database. `compose.yaml` uses a pgvector-capable PostgreSQL 18 image with development-only defaults and a healthcheck. Import and embedding backfill always require `DATABASE_URL`.

The first listening-history increment persists authenticated relay listening in
`relay_listening_sessions` (verified `user_id`, optional native `device_id`, opaque `station_id
varchar(256)` without a catalog foreign key, server-stamped `started_at`, monotonic
`last_activity_at`, `ended_at`, and bounded technical `end_reason`) plus
`listening_track_observations` (closed/open ICY `StreamTitle` intervals with deterministic
`"Artist - Title"` split and one open observation per session enforced by a partial unique
index). The relay emits ordered `SessionStarted` (only after the first audio chunk is sent),
30-second-max `SessionActivity` checkpoints, `TitleObserved`/`TitleExpired` (120-second stale
window aligned with metadata freshness, refreshed by repeated identical titles), and `SessionEnded` (client disconnect, upstream error,
one-hour lifetime, cancellation/server interruption) through a bounded 1024-event queue written
by one background task; queue overflow and database errors never block audio and are counted in
`listening_events_total`, `listening_events_dropped_total`, and
`listening_record_errors_total`. Startup and periodic maintenance close stuck active sessions as
`server_interrupted` at their last confirmed activity; listening history has no automatic
retention purge (account deletion still cascades rows via foreign keys), while
`GET /api/v1/stations/{station_id}/now-playing|events` still only
read the process-local metadata snapshot. No public HTTP endpoint, OpenAPI shape,
`history_records` personal-data sync, or client protocol changed; consent/opt-out, search
history/personalization, and shared-upstream deduplication remain unimplemented.

Listening-history increment 2 adds two read-only first-party browser endpoints:
`GET /api/v1/browser/listening/stations` returns owner-scoped stations with observed song
titles ordered by `last_observed_at DESC, station_id ASC`, and
`GET /api/v1/browser/listening/songs` returns owner-scoped observation intervals ordered by
`observed_from DESC, id DESC`, optionally filtered by `station_id`. Both derive the owner
from the trusted-proxy browser cookie, validate `limit` (default 20, 1..=50) and `offset`
(default 0, 0..=10000), reject unknown/duplicate/malformed parameters with
`400 malformed_request`, use `limit + 1` lookahead for `has_more`, join the current catalog
for nullable station names without changing the listening schema, and answer no-store with
`X-Request-Id`. The read methods live on `ListeningStore`, implemented by PostgreSQL over
the same migrated pool as the recorder and by `InMemoryListeningStore`; the HTTP handlers
live in `src/http/browser_listening.rs` and never return or log user/device/session IDs,
cookies, tokens, stream URLs, or raw titles. History remains limited to validated relay
observations, ICY accuracy is approximate, repeated intervals are preserved, and no automatic
history retention/purge is applied, while
consent/opt-out, export, search history/personalization, and admin pages are
not part of this increment. The web cabinet adds a separate «Песни» section with «Все мои»
and «По станциям» paged lists using the same owner-scoped API and existing `ListFooter`.

Track-recording increment adds `GET /api/v1/browser/recordings`
(owner-scoped finalized metadata paginated with strict `limit`/`offset`/optional `station_id`
validation including strict percent-decoding/UTF-8 rejection, nullable current catalog station
names, `no-store` with `X-Request-Id`, and fallible timestamp formatting), extends
`GET /api/v1/browser/home-assistant` with a `recording` block (`enabled`, `bridge_online`,
`capabilities`, `ready`, `reason`) derived from one post-read registry snapshot, and adds
`PUT /api/v1/browser/home-assistant/recording` (trusted origin/proxy plus browser cookie and
CSRF; exact `application/json` media type, strict `{"enabled":bool}` body, persists the setting,
pushes `recording.settings` to an online v2 bridge, otherwise applies on the next welcome; a v2
hello re-reads after registration and pushes a differing successful value only to that exact
connection identity (second-read error/timeout keeps the welcome value and pushes nothing;
replaced connections never write into the new one; order relative to concurrent recording
frames is not strictly fixed); missing integration answers `404 integration_not_found`). The
list handler lives in `src/http/browser_recording.rs`, shared
strict query/error helpers live in `src/http/browser_query.rs` (also used by
`browser_listening.rs`), and the overview block and setting update live in
`src/http/ha_bridge/{read,manage}.rs`. `BrowserSessionResolver` also resolves mutation sessions
over the same account-store cookie/CSRF lookup so deterministic tests can inject a fake without
changing production CSRF checks.

## Owner-only track recording

Track recording is an explicit owner opt-in (`home_assistant_integrations.record_tracks`,
default `false`) implemented in the working tree and verified locally/on `alex-center`; it has not
been committed, deployed, or synced to the live Home Assistant component. Only authenticated owner
relay sessions are tapped, only when the owner's setting is enabled and an online v2 bridge exists.
No foreign listeners, unauthenticated relays, or offline/direct playback are recorded. RockServer
never stores audio: PostgreSQL holds only the setting and finalized metadata rows in
`track_recordings` (migration `0033_add_track_recordings.sql`), while bounded in-memory buffers hold
the active composition and its `relative_path`/size/SHA-256/format facts. Recording metadata is
owner-scoped; the station ID is intentionally not a foreign key, account deletion cascades rows,
and raw titles reject control characters. Missing, revoked, or soft-deleted integrations cannot
read or change the setting or insert rows; re-provisioning (including the browser «Replace key»
action and CLI `ha_bridge_admin provision`) resets `record_tracks` to `false` through the shared
store path, while CLI `ha_bridge_admin rotate` changes only the credential and keeps the setting.

The relay pump feeds an owner-only tap with clean ICY-stripped audio chunks and title-boundary
events through a bounded 128-event non-blocking queue. The producer path never awaits, parses
audio, or touches disk; queue overflow poisons the tap for that session while listener audio and
listening history continue. A per-session worker checks the setting and online bridge/capabilities
before creating a `TrackRecorder` and polls for setting/capability changes about every 2 seconds.
The first observed title is only a baseline; a recorded composition starts at the next title
transition, repeats of the same raw title do not split it, and every `recording.start` is gated by
`start_recording_verified` (live epoch + enabled setting under a bounded timeout). MP3 and
AAC-ADTS streams are cut on codec frame boundaries and sent as passthrough frames (`.mp3`/`.aac`,
source bitrate, no transcoding; accepted start artifacts from bit reservoir/first AAC frame).
OGG Vorbis and Opus streams are parsed and repacked server-side without decoding into a valid
standalone Ogg track (fresh header pages from a bounded ≤64 KiB session-start cache, sequential
pages, CRC, EOS, relative granule; O3) and sent to the bridge, which transcodes them with its own
fixed-argument `ffmpeg` to MP3 192 kbps CBR 44.1 kHz stereo (`.mp3`). HLS/m3u8, unknown, broken, or
non-constant-codec streams are skipped; OGG/Opus without the bridge `ogg_transcode` capability, or
without cached session-start headers, is skipped (`transcoder_unavailable`/`ogg_headers_missing`).
Compositions shorter than 20 seconds, stale titles, session end/interruption, upstream errors,
buffer overflow, bad ready reports, timeouts, or bridge errors discard the track and leave no
metadata row. A track is finalized only after a validated `recording.ready` and confirmed
`recording.committed`; the PostgreSQL insert is bounded by the settings-read timeout, so a timeout
records an error metric without guaranteeing that an idempotent insert is absent. Opus TOC packets
with code 2/3 are explicitly discarded; real HE-AAC and live `.aac` playback remain unverified.

The Home Assistant bridge protocol v2 in `src/http/ha_bridge/` preserves legacy v1 hello, sensors,
weather, snapshots, and heartbeat behavior (v1 connections are not registered for recording and
reject any `recording_capabilities` field). V2 `integration.hello` carries
`recording_capabilities` (`passthrough`; `ogg_transcode` only when the bridge probe succeeded);
v2 `integration.welcome` adds `capabilities: ["recordings"]` and `recording_enabled`; optional v2
heartbeat capability updates apply to future starts. Server-to-bridge text frames are
`recording.settings`, `recording.start`, `recording.finish`, `recording.commit`, and
`recording.discard`; binary chunks are `[version=1][recording_id 16][seq u32 BE]` plus a
non-empty payload of at most 16 KiB. Bridge-to-server frames are `recording.ready`,
`recording.committed`, and `recording.error` (stored as sticky `remote_error` for later operations).
The process-local `RecordingBridgeHub` keeps one active v2 connection per owner keyed by
integration/epoch identity; replacement, browser provision/selection changes/revocation, or a
stale epoch close the older connection with 1008 `stale_session` and prioritize the close over
queued outbound frames. Out-of-process CLI rotate/revoke is detected on the next heartbeat/ingest
(up to about 30 seconds), which the verified-start check prevents from starting a track. Bounds are
128 outbound frames per connection, 8 pending recordings per bridge, ready/commit waits of 10
seconds, a 2-second settings read, a 10-second outbound write, source duration 20 seconds–24 hours,
byte sizes 1 byte–1 GiB, and bounded `[a-z0-9_-]{1,64}` codes/reasons. Malformed JSON/unknown fields
close with 1007, semantic/protocol violations with 1008, binary frames from the bridge with 1003,
oversized text frames with 1009, and the existing text-frame rate limit still applies to bridge
text ingress.

The owner browser API exposes `GET /api/v1/browser/recordings` (owner-scoped finalized metadata
with strict `limit` 1..50, `offset` 0..10000, optional `station_id`, nullable current catalog
station names, `no-store`, `X-Request-Id`, and no digests or internal IDs) and extends
`GET /api/v1/browser/home-assistant` with a `recording` block (`enabled`, `bridge_online`,
`capabilities`, `ready`, `reason`) computed from one atomic post-read hub snapshot. `PUT
/api/v1/browser/home-assistant/recording` uses the existing trusted-proxy/cookie/CSRF boundary,
requires exact `application/json` and strict `{"enabled": bool}` (16 KiB cap; 400/401/403/404/413/
503 contract codes), persists the setting, and pushes `recording.settings` to an online bridge; a v2
welcome re-reads the setting after registration and pushes a differing successful value only to
that exact connection identity, keeping delivery order relative to concurrent recording frames
unspecified. The web cabinet adds a «Сохранять треки» switch (with enabled/online/capability/ready
hints and honest HA Media Browser scope text) to the Home Assistant card and a sixth «Записи» tab
with owner-scoped paging, loading/empty/error/retry states, `Artist — Title` fallbacks, date,
duration, size, and `MP3`/`AAC`/`MP3 (из OGG)`/`MP3 (из Opus)` badges; playback stays in HA Media
Browser and no preview/download exists in the cabinet. The cabinet has no station-filter control
(the API and hook accept `station_id`). Five bounded counters expose recording health:
`recording_started_total{storage_mode}`, `recording_finalized_total{storage_mode}`,
`recording_discarded_total{reason}`, `recording_bytes_total{storage_mode}`, and
`recording_errors_total{stage,reason,remote_code}`; labels are bounded enums/codes and logs never
include raw titles, media paths, audio payloads, hashes, credentials, or ffmpeg stderr.

The Python `rockserver_bridge` custom component (`home_assistant/custom_components/rockserver_bridge`,
manifest 0.2.0) connects with v2, always advertises `passthrough`, and advertises `ogg_transcode`
only after a bounded 6-second probe of `ffmpeg_path` (default `ffmpeg`; executable/version,
`libmp3lame`, Vorbis/Opus decoders, 0.25-second PCM-silence self-test parsed as valid MP3; each
probe command caps stdout at 128 KiB and kills on overflow; the version never goes on the wire).
Options `media_root` (default `/media/rockserver`) must be a dedicated absolute path; broad roots
(`/`, `/media`, `/config`, `/home`, `/root`, `/etc`, `/usr`, `/var`, `/tmp`, and other system roots)
are rejected with a subfolder guidance message. Existing sensors/weather/forecast/paced sender and
reconnect/401 behavior are preserved beside a concurrent reader and serialized sender; disk I/O,
SHA-256, fsync, cleanup, and the probe run in executor threads, and per-track ffmpeg runs as an
async subprocess with fixed no-shell arguments. Tracks write to `*.part`, validate path safety
(no traversal, absolute paths, backslashes, colons, controls, or extension mismatch; symlink
escapes rejected), verify expected size/SHA-256 for passthrough, and publish on commit with
atomic no-clobber hard-link + unlink (existing final → `target_exists`; no hard-link support →
explicit `commit_failed`). Discard/errors/timeouts/close kill and reap ffmpeg and remove only that
track's `.part`; `*.part` cleanup at startup/connect/close stays inside the resolved root and never
touches completed files. Commit is cancellation-safe: a shielded commit gets a bounded 1-second
grace and, if still stuck, a tracked background observer rolls back later; a successful
`recording.committed` send is the point of no return, while rollback before/without that
confirmation is best-effort because the protocol has no ack. Limits are 8 active tracks, 4
concurrent transcodes, 1 GiB output/size, 24-hour duration, 50 MiB free-space reserve checked at
start and every 1 MiB, and 32-chunk bounded queues. Offline Python tests (77 tests) and manual
temp-directory runs on host ffmpeg 8.0.1 pass; the live HA container (ffmpeg 8.1.2) was only
probed read-only during the spike, and the live component has not been upgraded or restarted.

Ranking is reciprocal-rank fusion (roadmap E9, implemented 2026-12-11 and accepted as the reference by the owner's decision of 2026-12-11): four candidate branches — tags, full text, name similarity, and the versioned vector table — each keep their own ranked budget of `max((limit + offset) · 20, 200)` best stations after hard filters, stream health, and exclusions, and `score = Σ (k + 1) / (k + rank) / M` with k = 60 over the branches the query executes; a genre-only request normalizes by its single tags branch. The PostgreSQL statement fuses in SQL and Rust recomputes the published score from the same ranks through the shared function, so both repositories publish bit-identical scores in `(0, 1]`. A word and its transliterations count as one text match. The relevance threshold (0.35, uncalibrated) applies before LIMIT/OFFSET; station ID ascending is the final deterministic tie-break. A missing or incompatible embedding disables only the vector branch.

The Radio Browser field selection follows the official [API usage guidance](https://docs.radio-browser.info/#using-the-api), [Station structure](https://docs.radio-browser.info/#station), [advanced search parameters](https://docs.radio-browser.info/#advanced-station-search), and [mirror discovery guidance](https://docs.radio-browser.info/#server-mirrors). RS-006 consumes `stationuuid`, `name`, `url_resolved`, `homepage`, `tags`, `languagecodes`, `countrycode`, `codec`, `bitrate`, and `lastcheckok`. The canonical UUID is the provider identity and resolved URL is the only accepted stream field. The official implementation is maintained in the [Radio Browser API repository](https://gitlab.com/radiobrowser/radiobrowser-api-rust).

The standalone [service diagrams](service-diagrams.html) summarize the current, next, and future architecture in Russian and work locally without a server or network access.

## Planned modules

- **API:** Axum health and search routing, DTO validation, error mapping, and request IDs are present.
- **Domain:** normalized queries, filters, station candidates, scoring, and stable ranking are present.
- **Persistence:** PostgreSQL migrations, development seed, SQL search repository, pgvector embeddings with provenance, controlled embedding store, provider ownership, import-run history, import-only upsert store, startup backend selection, and in-memory fallback are present.
- **Providers:** bounded Radio Browser import, replaceable query-parser/LLM/embedding traits, deterministic parser fallback, Yandex AI Studio structured intent parsing, an explicit development-only deterministic embedder, and gRPC clients of the neural embedding, LLM, and STT services are present outside inappropriate catalog boundaries; speech recognition itself lives in the STT service.
- **Operations:** tracing, import and embedding backfill logs, process liveness, repository-aware readiness, configurable binding, pgvector-capable local Compose, Ctrl+C shutdown, the preview-first staging account-cleanup binary, the bounded metrics registry with its admin-scrapable Prometheus export and log snapshots, and per-client admission limits on search and voice are present; broader shutdown triggers and stream probing remain planned.

Dependencies should point inward toward domain concepts. HTTP, database, and provider-specific types must not leak into the core ranking model.
