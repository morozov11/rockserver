# OPS-001-A — проект production-развёртывания

**Статус:** OPS-001-A одобрена 2026-08-25; локальный OPS-001-B foundation реализован и проверяется
через `verify-compose.ps1`. Этот каталог не содержит production `.env`, секретов, VPS, DNS или
registry credentials.

## OPS-001-B local foundation

`Dockerfile` builds the locked Rust dependency graph in a pinned Rust toolchain image and runs the
service as an unprivileged user. `compose.yaml` defines the three-service topology with no host
ports for RockServer or PostgreSQL. `compose.local.yaml` publishes only loopback HTTP through Caddy
for a disposable local check; `compose.production.yaml` publishes only Caddy TCP 80/443 and swaps
in the HTTPS template. `.env.example` contains safe markers only. Run the local check from the
repository root after Docker Engine is available:

```text
docker build --tag rockserver:local .
powershell -ExecutionPolicy Bypass -File deploy/verify-compose.ps1 -Mode local -Start
```

The script validates rendered Compose configuration without printing environment values, starts a
disposable project, checks `GET /health/ready` through Caddy, and removes only that project's
containers, network and volumes by default. A production launch still requires the manual inputs
listed below; this repository does not substitute a fake domain or secret.

## Граница и фиксированные значения дизайна

Проект предназначен для одного VPS и трёх контейнеров в одном Compose project:
`caddy`, `rockserver` и `postgres`.  Единственная записанная здесь endpoint-цель —
`api.rockserver.example.invalid`. Это зарезервированный, не маршрутизируемый placeholder
(RFC 2606), выбранный специально потому, что для этой задачи не разрешено использовать
реальный домен или выполнять deployment. До ручного запуска владелец должен заменить его в
секретной production-конфигурации на принадлежащий ему домен; такая замена является частью
OPS-001-D, а не публикацией из этого репозитория.

| Граница | Точный порт | Доступ |
| --- | --- | --- |
| Internet → Caddy | TCP 80 | public; только HTTP→HTTPS redirect и ACME challenge |
| Internet → Caddy | TCP 443 | public; HTTPS API |
| Caddy → RockServer | TCP 3000 | только сеть Compose `edge` |
| RockServer → PostgreSQL | TCP 5432 | только сеть Compose `database` |
| Internet → RockServer/PostgreSQL | любые | запрещено |
| SSH → VPS | TCP 22 | только утверждённые администраторские source addresses/ключи; password login disabled |

`caddy` подключён к `edge`; `rockserver` подключён одновременно к `edge` и изолированной
`database`; `postgres` подключён только к `database`. В production Compose не публикует `3000`
или `5432` через `ports:`. Caddy reverse-proxy направляет трафик исключительно на
`rockserver:3000`; HTTPS завершается у Caddy. Внутри контейнерной сети приложение слушает
`0.0.0.0:3000`, но это не делает порт публичным.

## Persistent data и ownership

| Ресурс | Владелец | Хранение | Восстановление/удаление |
| --- | --- | --- | --- |
| PostgreSQL cluster | RockServer service owner | named volume `rockserver-postgres-data` | восстанавливается только из проверенного encrypted logical backup |
| Caddy certificates/account state | VPS operator | named volumes `caddy-data`, `caddy-config` | восстанавливается с VPS volume; повторная выдача сертификата допустима только для реального домена |
| RockServer JSON logs | RockServer service owner | host bind mount `/home/rockserver/logs` → `/var/log/rockserver` | RockServer создаёт новый файл ежедневно и сам удаляет свои файлы старше 14 дней |
| Images и Compose/config templates | release owner | staging: checksummed SSH artifact; production policy is separate | immutable commit-SHA image; не редактируется в работающем контейнере |
| Backups | backup owner, отдельный от runtime VPS | зашифрованное off-VPS storage | доступ проверяется restore rehearsal; retention и encryption key custody требуют human approval |

Docker volumes не являются backup. PostgreSQL не должен получать host bind mount с неясным
ownership; backup-файлы не должны храниться в repository, image или обычном service volume.
Production bootstrap/deploy creates `/home/rockserver/logs` and
`/home/rockserver/station-icons` with ownership for the container UID `10001` before Compose
starts. Both the RockServer service and the one-shot catalog/vector seed job write their
structured file logs there; console output remains available through Docker logs. The icon
directory is mounted only into RockServer, so administrator-imported WebP artifacts survive
container replacement; deployment itself never starts an icon import.
RockServer rotates its own JSON file daily and removes only files named `rockserver.log.*` that are
older than 14 days. Set the non-secret `ROCKSERVER_LOG_RETENTION_DAYS` outside Git to choose a
different retention period from 1 to 3650 days.

## Production environment contract

Production values находятся вне Git: например, в root-owned env-file на VPS с правами чтения
только у deploy operator, либо в одобренном secret store. В Compose можно ссылаться только на
имена ниже; логи, `docker compose config` в общем канале и ticket attachments не должны печатать
значения. Значение `__INJECTED_OUTSIDE_GIT__` ниже является маркером документации, не рабочим
секретом.

| Переменная | Класс | Назначение / правило |
| --- | --- | --- |
| `ROCKSERVER_DOMAIN` | non-secret deployment setting | точное имя Caddy site; пока только `api.rockserver.example.invalid` в этом дизайне |
| `ROCKSERVER_BIND_ADDR` | non-secret | `0.0.0.0:3000` внутри сети `edge` |
| `DATABASE_URL` | secret | URL к `postgres:5432`; содержит отдельные DB credentials и не выводится |
| `POSTGRES_DB`, `POSTGRES_USER` | restricted configuration | отдельные production names, не development defaults |
| `POSTGRES_PASSWORD` | secret | `__INJECTED_OUTSIDE_GIT__`; не повторяется в URL, shell history или YAML |
| `ROCKSERVER_API_BEARER_TOKEN` | secret | `__INJECTED_OUTSIDE_GIT__`; случайный уникальный production credential минимум 32 bytes |
| `RUST_LOG` | non-secret | безопасный уровень без request body, credentials или personal data |
| `YANDEX_AI_API_KEY`, `YANDEX_FOLDER_ID` | optional secret/restricted configuration | оба задаются вместе; сам `rockserver` их больше не читает (после E6/E7 их читают только контейнеры сервисов из `rockmodules`), launcher по-прежнему переносит пару в `release.env` |
| `ROCKSERVER_STT_ADDR`, `ROCKSERVER_STT_TOKEN` | optional non-secret / secret | адрес (`host:port`) и общий bearer токен gRPC STT-сервиса (`stt.v1`); пустой адрес = голосовой ввод недоступен, текстовый поиск работает (E7) |
| `YANDEX_HOME_CLIENTID`, `YANDEX_HOME_SECRET` | optional OAuth client configuration | задаются вместе для пользовательского read-only подключения Яндекс Дома; не выводятся и не хранятся в Git |

The service now requires `ROCKSERVER_API_BEARER_TOKEN` and `DATABASE_URL` at startup. It does not
select the in-memory catalog when `DATABASE_URL` is absent; that repository remains available only
to isolated deterministic tests. The local launcher reads both values from the ignored `.env` and
never prints the credential.

## Health, release и rollback

* Контейнерный liveness check RockServer: `GET http://rockserver:3000/health/live`.
* Readiness gate Caddy/release: `GET https://<domain>/health/ready` возвращает HTTP 200 только
  после доступности repository/database. Это единственный success criterion rollout.
* PostgreSQL healthcheck использует `pg_isready` внутри `database`; его порт не проверяется с
  Internet.
* CI сначала выполняет format, strict Clippy, tests и строит immutable image с commit-SHA tag.
  Публикация в private registry и deployment требуют отдельного ручного approval.
* Перед migration release owner создаёт encrypted off-VPS `pg_dump` backup и фиксирует image tag,
  migration versions, backup checksum и timestamp в защищённом release record. Если preflight,
  migration или public readiness не проходит, traffic не считается переключённым.
* Rollback приложения означает возврат Caddy/Compose к предыдущему **проверенному** image tag.
  Он разрешён только когда migrations backward-compatible. При несовместимой migration rollback
  включает остановку writer, восстановление проверенного `pg_restore` backup в чистый PostgreSQL
  cluster, validation, затем запуск прежнего image и readiness check. Нельзя откатывать image
  поверх более новой несовместимой schema.

## OPS-001-C: CI, release gate и deploy script

`.github/workflows/ci-release.yml` выполняет `cargo fmt --check`, strict Clippy, `cargo test` и
собирает image с label `org.opencontainers.image.revision=$GITHUB_SHA` и tag
`sha-$GITHUB_SHA`. В job выполняется локальный Compose readiness smoke через loopback Caddy;
временные CI credentials генерируются только внутри job. Публикация в GHCR запускается только
через `workflow_dispatch` с input `publish_image=true` и environment `release-gate`, где approval
должен быть настроен владельцем репозитория. Workflow не содержит registry или application secret.

`deploy/release.ps1` — единственный описанный rollout entry point. Он принимает только immutable
image reference с digest (`...@sha256:<64 hex>`), рендерит production Compose без вывода значений,
проверяет, что host ports есть только у Caddy, а затем в режиме `deploy`:

1. ждёт healthy PostgreSQL;
2. создаёт `pg_dump --format=custom` во внешнем backup directory и записывает checksum в соседний
   release record;
3. запускает конкретный image без build/ручной правки контейнера, что применяет embedded migrations;
4. проверяет переданный approved `-ReadinessUrl` и принимает rollout только при HTTP 200.

`-Mode rollback -Image <previous-digest>` повторно поднимает предыдущий проверенный image и
проверяет тот же readiness URL. Такой rollback разрешён только для backward-compatible migrations;
для несовместимой схемы сначала требуется восстановление backup по recovery procedure. Скрипт не
принимает production env-file из репозитория и не печатает его значения. Пример безопасного dry-run:

После применения миграций `0027`/`0028` предрелизный image `930d31dd` не стартует:
старый SQLx migrator возвращает `VersionMissing(27)`, хотя сами SQL-изменения добавочные.
Без backup нельзя восстановить старую schema; для операционного отката нужен новый
совместимый image, содержащий эти миграции. Владелец явно отказался от backup для выпуска
2026-11-10, поэтому прежнюю image-пару нельзя считать готовым rollback target.

```text
powershell -ExecutionPolicy Bypass -File deploy/release.ps1 `
  -Mode preflight `
  -Image ghcr.io/example/rockserver@sha256:<64-hex-digest> `
  -DryRun
```

## OPS-001-C: pg_dump/pg_restore rehearsal

`deploy/restore-rehearsal.ps1` принимает backup-файл, поднимает отдельную disposable PostgreSQL
сеть без host port, выполняет `pg_restore --clean --if-exists --no-owner --no-privileges`,
проверяет наличие RockServer tables и запускает указанный local RockServer image against the
restored database. Readiness проверяется только внутри disposable network; после завершения
контейнеры и сеть удаляются, если не указан `-KeepArtifacts`. Временные database/API credentials
генерируются процессом и не выводятся. Dry-run проверяет только непустой backup и checksum:

```text
powershell -ExecutionPolicy Bypass -File deploy/restore-rehearsal.ps1 `
  -BackupFile C:\outside-repo\rockserver-backup.dump `
  -DryRun
```

Реальный rehearsal перед production registration обязателен; его результат фиксируется с
checksum, duration, readiness и cleanup в release record. Backup-файлы и release records должны
оставаться вне Git и вне application/container volumes.

## OPS-001-D: one-time bootstrap and one-command staging update

The Windows owner copies `deploy/private.inventory.example.psd1` to the ignored
`deploy/private.inventory.psd1` and fills only `SshUser`, `SshHost`, and `Domain`. A password is not
a field, is never read from config, and is never placed in argv or logs. On the first bootstrap the
launcher creates the ignored `deploy/.keys/rockserver_ed25519` key, and OpenSSH itself shows one
explicit interactive login-password prompt to append the public key. All later transfers use that
generated key.

Before the first deploy, the owner explicitly reviews the host prerequisites (supported automatic
path: Ubuntu/Debian with apt), then runs:

```text
Copy-Item deploy/private.inventory.example.psd1 deploy/private.inventory.psd1
powershell -ExecutionPolicy Bypass -File deploy/ops-001-d.ps1 -Action bootstrap -InstallDocker
```

Bootstrap allocates a TTY, so `sudo` may display its own interactive prompt when the account needs
one; the sudo password also stays exclusively in the remote terminal. The safer one-time host setup
is to have a VPS administrator run this bootstrap while watching the session, rather than granting
the account general passwordless sudo. Bootstrap can install Docker only with the explicit
`-InstallDocker` switch on apt-based Ubuntu/Debian, provisions `/opt/rockserver`, creates DB/API
secrets only when absent, and installs a `visudo`-validated rule limited to the root-owned
`/opt/rockserver/remote-ops-001-d.sh deploy *` command. Normal deploy uses `sudo -n` and stops with
an instruction to rerun bootstrap if this rule is missing; it never falls back to a password prompt.
The automation does not change SSH password-login policy or firewall rules.

After bootstrap, every staging update is exactly one local command:

```text
powershell -ExecutionPolicy Bypass -File deploy/ops-001-d.ps1 -Action deploy
```

The launcher requires a clean worktree, resolves the exact current `HEAD` full SHA, builds
`rockserver:sha-<SHA>` locally with the same SHA in `org.opencontainers.image.revision`, and verifies
the immutable Docker image ID. It creates a checksummed `docker save` artifact, copies it over SSH,
then the VPS verifies the transfer hash, activates the validated root-side operator script from the
bundle, runs `docker load`, and checks both the loaded image ID and revision label before Compose may
use that exact local tag. There is no `latest`, remote Git build/
pull, GitHub, GHCR, external registry, or registry credential in the staging path.

The launcher reads the ignored root `.env` and copies only allowlisted `YANDEX_AI_API_KEY`,
`YANDEX_FOLDER_ID`, `YANDEX_HOME_CLIENTID`, and `YANDEX_HOME_SECRET`; absent
optional values are omitted. It writes one UTF-8 env entry per line; the remote root-owned
`/opt/rockserver/release.env` is mode `0600`. Repeated runs replace only owner-controlled settings
and those four optional Yandex entries while preserving generated `POSTGRES_PASSWORD`,
`ROCKSERVER_API_BEARER_TOKEN`, and database settings. No secret value appears in summaries or
release metadata. Deploy-time `pg_dump` is disabled by operator decision
(2026-09-25): the small VPS does not dump the database on each release, and
backups remain a separate owner-managed duty. The VPS runs embedded migrations
and then imports the bundled checksum-pinned complete SQLite catalog after
PostgreSQL is healthy, before the service starts. The current pinned release contains 16,825 active playable stations and deployment refuses
a release below the 16,000-station gate. The only release
output/record fields are commit, image ID, artifact checksum, catalog version/count and readiness;
the release record keeps a `backup_sha256` continuity field with the value `-` while deploy-time
backups are disabled.

### Embedding service and versioned vector tables (E2 / E3)

> **Примечание (E3):** После удаления локального ONNX-рантайма в E3 деплой на прод БЕЗ поднятого эмбеддера (rockmodules) означает, что сервер работает в режиме без векторов (metadata-only); это осознанное переходное состояние до деплоя сервиса эмбеддера.

Query/station embeddings come from the `embed.v1` gRPC service of the modules repository
(`rock-llm-service`, fragment `deploy/compose.embedder.yaml`; pool 1 fits the shared 2 GiB
server). Vectors live in per-version `station_embeddings_v{N}` tables keyed by
`stations.fields_hash`; the legacy `station_embeddings` table and its indexes are no longer
read by search and are removed manually only after the transition.

Enabling the v1 path in production is a deliberate deployment step, separate from releasing
the E2 image:

1. Start the `embedder` container on the shared internal network with `ROCK_MODULES_TOKEN`.
2. Point `rockserver` at it with `ROCKSERVER_EMBEDDER_ADDR` (host:port) and the same token;
   remove the ONNX provider environment of the previous release. Without the address the
   process serves metadata search only — never enable the address before the service answers.
   Both variables live in the protected `/opt/rockserver/release.env` (they are not
   owner.env keys, so they survive every redeploy) and the compose `rockserver` service
   passes them into the container.
3. On startup the background lifecycle verifies `Info`, takes the per-table advisory lock,
   creates/verifies `station_embeddings_v1`, enables the vector branch (without waiting for
   full coverage), and backfills pending stations in batches; a manual
   `backfill_embeddings --version 1` run (same env) does the same without the server.

An embedding version change is a maintenance-window release: stop `rockserver`, stage
`backfill_embeddings --version N+1` beside the intact v{N} rows, release the image whose
`EMBEDDINGS_VERSION` points at the new table, and keep the old release for rollback (a
reverted binary simply keeps reading the old table). Do not import a changed catalog during
the window; imports never delete vectors, changed stations are re-embedded on the next
lifecycle run or manual backfill.

### Neural LLM service and intent/command parsing (E6)

Intent parsing (`ParseIntent`), voice commands (`ParseCommand`), and loaded language discovery
(`Languages`) are served by the `llm.v1` gRPC service of the modules repository
(`rock-llm-service`, commit `dfb9a76`+, container footprint ~256 MiB).

Enabling the LLM service in production:

1. Start the `llm` container from `rockmodules` (configured with `YANDEX_AI_API_KEY`,
   `YANDEX_FOLDER_ID`, and a shared bearer token).
2. Point `rockserver` at it via `ROCKSERVER_LLM_ADDR` (`host:port`) and `ROCKSERVER_LLM_TOKEN`
   in `/opt/rockserver/release.env`. Optional timeout overrides:
   `ROCKSERVER_LLM_INTENT_TIMEOUT_MS` (default 5000), `ROCKSERVER_LLM_COMMAND_TIMEOUT_MS` (default 4500),
   `ROCKSERVER_LLM_INFO_TIMEOUT_MS` (default 5000).
3. When `ROCKSERVER_LLM_ADDR` is empty, `rockserver` operates cleanly with deterministic query and command
   parsing without startup errors.
4. If the LLM service or its upstream provider fails, `rockserver` degrades gracefully to deterministic
   parsing and language-module dictionaries.

### Speech recognition service and the voice proxy (E7)

Audio recognition is served by the `stt.v1` gRPC service of the modules repository
(`rock-llm-service` at commit `9fab628`+, image `rock-stt:local`, compose service `stt`, gRPC `:8083`,
metrics `:9093`).
`rockserver` no longer calls Yandex SpeechKit itself and carries no SpeechKit credentials: the
public voice WebSocket proxies each session to `Recognize`, while the public limits
(2 MiB / 60 s / 32 KiB per chunk) stay enforced in `rockserver` before anything reaches the service.

Enabling the STT service in production (performed 2026-11-30 for the E7 release; kept here as the reference procedure):

1. Build the image from `rockmodules`: `docker build -f deploy/Dockerfile.stt -t rock-stt:local .`
   and start it with the `deploy/compose.stt.yaml` fragment on the shared network.
2. **Egress:** unlike the embedder, the STT container needs outbound internet access to Yandex
   SpeechKit (`https://stt.api.cloud.yandex.net`). The compose network must NOT be `internal: true`
   (the fragment uses `rock-net` without `internal`).
3. Pass the service environment from the protected environment only (never Git):
   `ROCK_MODULES_TOKEN` (the shared service token), `YANDEX_SPEECHKIT_API_KEY` and
   `YANDEX_SPEECHKIT_FOLDER_ID`, `PROVIDERS_DIR=/app/providers`, and `STT_MAX_BUFFERED_BYTES`
   (default `33554432` = 32 MiB, the shared pool for per-session audio buffers; a session exceeding
   it ends with `LIMIT_EXCEEDED` and new sessions are rejected while no space is free).
   The production container `rock-stt` reads these from the container-only
   `/opt/rockserver/stt.env` (root 0600), attached to `rockmodules-egress` plus
   `rockserver_database` with the alias `stt` — the same shape as `rock-llm`.
4. **Keys (owner decision from the E7-S acceptance):** production has no dedicated
   `YANDEX_SPEECHKIT_*` pair. Pass `YANDEX_SPEECHKIT_API_KEY` / `YANDEX_SPEECHKIT_FOLDER_ID` with the
   values of the shared folder key (`YANDEX_AI_API_KEY` / `YANDEX_FOLDER_ID`), which authorizes SpeechKit.
5. Point `rockserver` at the service via `ROCKSERVER_STT_ADDR` (`host:port`) and
   `ROCKSERVER_STT_TOKEN` (the same `ROCK_MODULES_TOKEN`) in `/opt/rockserver/release.env`.
   Optional deadline overrides: `ROCKSERVER_STT_SESSION_TIMEOUT_MS` (default 70000 = 60 s audio +
   10 s recognition, applied as the `grpc-timeout` of the whole `Recognize` stream) and
   `ROCKSERVER_STT_INFO_TIMEOUT_MS` (default 5000, for `Languages`).
6. When `ROCKSERVER_STT_ADDR` is empty, the process starts healthy, the public voice WebSocket
   (`GET /api/v1/voice/stream`) answers every session with `speech_provider_unavailable`, and text
   search plus the transcript endpoint (`POST /api/v1/voice/command`) keep working — this is the
   rollback scenario of the specification ("the only STT is down: voice is unavailable, text works").
   A set address without a token is a startup error.

Release order: the service first, then the `rockserver` release that points at it.

Local validation, with no VPS or credential/network use:

```text
powershell -ExecutionPolicy Bypass -File deploy/ops-001-d.ps1 -Action deploy -DryRun
powershell -ExecutionPolicy Bypass -File deploy/tests/ops-001-d-tests.ps1
```

## Backup и restore rehearsal

Backup owner выполняет scheduled encrypted `pg_dump --format=custom` в off-VPS storage. Частота,
retention, encryption mechanism, key custodian, target и RPO/RTO ещё не утверждены — roadmap
требует их определить до public registration, но не задаёт чисел, поэтому этот дизайн их не
выдумывает. До запуска нужно провести и записать non-production rehearsal:

1. получить конкретный backup без вывода credentials;
2. создать пустой disposable PostgreSQL cluster с совместимой major version;
3. выполнить `pg_restore`, проверить миграции и `GET /health/ready` через локальный reverse proxy;
4. зафиксировать checksum backup, duration, результат readiness и cleanup disposable resources;
5. удалить disposable cluster и убедиться, что production volume не был затронут.

## Требуемая ручная design review

Human reviewer должен утвердить: реальный owned domain и DNS owner; VPS/deploy, backup и incident
owners; SSH source allowlist; secret injection path; backup retention/encryption/key custody и
RPO/RTO; приемлемость Caddy ACME; а также migration compatibility/restore authority. После этого
можно открыть OPS-001-D и выполнить отдельные ручные staging inputs. До такой записи статус
production launch — не passed, а реальные VPS, DNS, production registry policy, firewall changes и
deployment остаются вне scope.
