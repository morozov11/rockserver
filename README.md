# RockServer

RockServer is the Rust 2024 backend for [RockCast](https://github.com/morozov11/rockcast) radio discovery, voice search, accounts, and account-owned device control. It runs as a deployed service at [rockplatform.win](https://rockplatform.win) and exposes a versioned HTTP/WebSocket API. The implementation lives here; playback UI and firmware live in their own repositories.

## Ecosystem

RockServer is part of the RockCast internet radio suite:

- **[RockCast](https://github.com/morozov11/rockcast)** — Desktop internet radio player for Windows and Linux with Google Cast (CASTV2), local playback, and spectrum visualizer.
- **[RockMobile](https://github.com/morozov11/rockmobile)** — Android companion app and radio player with background Media3 playback, offline catalog, and remote playback control.
- **[RockServer](https://github.com/morozov11/rockserver)** *(this repository)* — Rust 2024 backend for semantic search, streaming voice recognition proxied to the neural-service STT, and WebSocket device control ([rockplatform.win](https://rockplatform.win)).
- **[rock-esp32](https://github.com/morozov11/rock-esp32)** — Standalone hardware radio player and display firmware based on ESP32-P4.
- **[RockCast Station Catalog](https://github.com/morozov11/rockcast-station-catalog)** — Curated baseline station catalog, JSON schema, and offline validation tools.

## License

RockServer is licensed under the [Apache License, Version 2.0](LICENSE).

## Current product

- **Radio discovery:** POST /api/v1/search interprets a natural-language request, applies catalog filters, and returns ranked playable stations. The service imports the shared RockCatalog baseline and Radio Browser data; RockCast keeps its local catalog as an offline fallback.
- **Voice:** POST /api/v1/voice/command searches from already-recognized text. GET /api/v1/voice/stream accepts bounded PCM16 mono chunks and proxies each session to the neural STT gRPC service (`stt.v1`); the service selects the recognition mode per communication language. Without a configured STT address voice answers `speech_provider_unavailable` while text search keeps working. Already-structured voice commands are accepted only on the authenticated device-control channel.
- **Accounts and administration:** browser passkeys, paired native devices, an administrator console, station catalog and icon operations, and a user cabinet are implemented.
- **Device control:** native-session authentication, a bounded WebSocket transport, presence, manifests and current state, an owner-scoped directory, and typed command routing are implemented. RockMobile-to-RockCast playback control is deployed. The owner-scoped directory projects confirmed station ID, playback status, volume, and optional current `track_title` published by RockCast; RockMobile resolves station names through the exact catalog lookup. Two station switches and changing track titles were verified on a connected phone and desktop.
- **Home Assistant bridge and track recording:** the `rockserver_bridge` custom HA component sends selected sensors/weather to an owner-bound outbound WSS bridge and exposes them in the browser cabinet. The working tree adds owner-only track recording (protocol v2, opt-in «Сохранять треки» switch, finalized «Записи» cabinet tab): MP3/AAC relay streams are saved as-is, OGG Vorbis/Opus are repacked server-side and transcoded to MP3 in the owner's HA by ffmpeg, and only metadata is stored by RockServer. This increment is verified locally/on `alex-center` and not yet committed, deployed, or synced to the live HA component; see [Home Assistant bridge](docs/home-assistant-bridge.md) and the [track-recording roadmap](docs/roadmap/ha-track-recording.md).
- **Yandex Smart Home:** signed-in users can link an account and view current sensor properties in the browser cabinet. This is separate from the Home Assistant device-control adapter.

The project journal records the search-latency and multi-metric Yandex Home releases on 2026-09-24. The SRCH-001 ONNX runtime work is complete in the current repository; its production rollout is not recorded as a release. See [project status](docs/status.md) for the deployment and verification history.

## Architecture and boundaries

- The [OpenAPI contract](api/openapi.yaml) is the source of truth for the public HTTP API.
- HTTP DTOs, search and device-control domain types, PostgreSQL persistence, and provider adapters are kept behind separate boundaries.
- PostgreSQL is the production backend. Migrations cover station catalog/search, accounts, administration, Yandex Home connections, and device-control state.
- Radio Browser imports, stream probes, catalog imports, and embedding backfills run as explicit maintenance commands, outside HTTP startup and request handling.
- LLM providers translate a request into bounded structured intent; they do not scan the station catalog.
- RockCast retains its local station catalog for offline search fallback. Client and firmware changes belong in the [RockCast](https://github.com/morozov11/rockcast), [RockMobile](https://github.com/morozov11/rockmobile), and [rock-esp32](https://github.com/morozov11/rock-esp32) repositories.

PostgreSQL now combines lexical and E5 HNSW candidates. Playable-stream filtering, trigram prefilter ordering, and explicit station-language filtering are implemented. The service relevance threshold still hides candidates supported only by vector similarity; calibration and embedding lifecycle work remain in the [voice-search roadmap](docs/roadmap/voice-search-improvements.md).

See [architecture notes](docs/architecture.md), the [source map](src/ARCHITECTURE.md), [Home Assistant bridge](docs/home-assistant-bridge.md), the [track-recording roadmap](docs/roadmap/ha-track-recording.md), the [device-control roadmap](docs/roadmap/device-control-tasks.md), and the offline [service diagrams](docs/service-diagrams.html).

## Current priorities

1. Review the labelled language/catalog mismatch, then calibrate visibility of pure-vector matches with a larger reviewed set. The completed E5 format experiment did not justify changing runtime preprocessing.
2. Complete the remaining physical acceptance matrix for authoritative RockMobile/RockCast playback state, including volume, stale/offline recovery, and voice microphone input. The UI already reads revisioned device state rather than inferring playback from command acceptance.
3. Improve voice-path cancellation and error states, then measure search quality before further ranking changes.
4. Continue ESP32 display/sensor and Home Assistant work when their dependencies and hardware are ready. ESP32 sensor-display end-to-end acceptance is paused pending physical sensors.

The active, ordered backlog and cross-repository pointers are in [TODO.md](TODO.md).

## Build and verify

Use a stable Rust toolchain that supports edition 2024.

~~~text
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
~~~

Regular tests use deterministic fakes and do not call live providers or external services. PostgreSQL, ONNX, and provider-backed checks are opt-in and require their documented disposable database, local model assets, or explicit credentials.

## Run locally

For the local PostgreSQL-backed Compose setup, copy .env.example to an ignored .env, review its development-only values, then run:

~~~text
powershell -ExecutionPolicy Bypass -File deploy/verify-compose.ps1 -Mode local -Start
~~~

This starts an isolated local Compose project, checks readiness through Caddy, and removes its containers, network, and volume unless -Keep is supplied. To run the service directly, use run-rockserver-local.ps1 after starting the local database.

Production configuration is managed through the protected deployment workflow described in [deploy/README.md](deploy/README.md). Do not commit secrets or pass production credentials on command lines. The service requires the configured application Bearer and trusted-proxy credentials and does not log their values.

Useful local checks after startup:

~~~text
curl http://127.0.0.1:3000/health/ready
curl -X POST http://127.0.0.1:3000/api/v1/search -H "content-type: application/json" -d '{"query":"calm instrumental jazz"}'
~~~

The API contract describes voice, browser, administrator, account, and device-control routes, limits, and errors.

## Catalog and operator commands

- import_shared_catalog activates the vendored RockCatalog baseline.
- import_radio_browser performs a bounded, explicit Radio Browser import.
- probe_streams checks catalog stream health.
- backfill_embeddings updates only missing or stale embeddings for the configured provider; run it explicitly after catalog imports when vectors are needed. ONNX E5 requires the onnx-local feature and local model assets.
- export_mobile_catalog builds the documented RockMobile SQLite catalog artifact from PostgreSQL.
- account_cleanup is a preview-first staging operator tool. Follow [administrator operations](docs/admin-operations-runbook.md); never use cleanup against production.

See [RockMobile catalog export](docs/rockmobile-extended-catalog.md) and [deployment operations](deploy/README.md) for detailed procedures. PostgreSQL integration tests are explicitly gated; they are not part of the ordinary deterministic test run. Voice runs against an in-process fake of the STT service contract and never calls a real recognizer.
