# Запись прослушанных треков в Home Assistant

Статус: **Шаги 1–9 выполнены, проверены и задеплоены в production** коммитом `e55d6d2`
(2026-12-25): сервер `e55d6d2` с миграцией `0033`, HA-компонент v0.2.0 синхронизирован в живой
`homeassistant` на `alex-center` и перезапущен; запись по умолчанию выключена. Живая запись
реальных станций / воспроизведение в HA Media Browser / ffmpeg в живом HA-контейнере остаются
ручной проверкой владельца; см. release-запись в `docs/status.md`. План ниже сохранён как
история решений; актуальный чек-лист выката/отката — в разделе «Чек-лист выката и отката».

## Цель

Пользователь включает в кабинете RockServer настройку **«Сохранять треки»**. Когда он слушает станцию
через аутентифицированный relay RockServer, сервер вырезает композиции по границам ICY-метаданных
и отправляет их в **его собственный привязанный Home Assistant** по уже существующему исходящему
WSS-каналу `rockserver_bridge`:
- **MP3 и AAC-ADTS** передаются и сохраняются как есть, без перекодирования (`.mp3` / `.aac`);
- **OGG Vorbis и Opus** сервер перепаковывает в валидный самостоятельный Ogg на трек и передаёт в HA,
  где бридж перекодирует его своим `ffmpeg` в MP3 192 kbps CBR 44.1 kHz stereo (`.mp3`).

HA сохраняет файлы в своей медиатеке (`/media/rockserver/...`), откуда их видно в HA Media Browser и
можно проигрывать средствами HA. RockServer не хранит аудио на своём диске и не перекодирует его —
только метаданные записей, список для веб-кабинета и bounded-буферы в памяти.

## Зафиксированные требования

- Записывается **только то, что слушает владелец** через свои аутентифицированные relay-сессии
  (браузер и нативные устройства). Чужие прослушивания и станции без слушателя не записываются.
- Один файл на одну композицию.
- **MP3 и AAC-ADTS — без перекодирования (вариант D):** сохраняются исходные сжатые кадры станции
  (`.mp3` `audio/mpeg` / `.aac` `audio/aac`), качество и битрейт как у станции, без ffmpeg/LAME.
  Стартовые артефакты резки по кадру приняты владельцем: MP3 bit reservoir ~40–65 мс, AAC первый
  кадр ~23 мс; остальной трек — исходные байты без потерь.
- **OGG Vorbis и Opus — через HA-транскод (O3):** сервер без декодирования собирает валидный
  самостоятельный Ogg на каждый трек и передаёт его HA-бриджу; HA-бридж перекодирует **своим
  `ffmpeg`** в MP3 192 kbps CBR 44.1 kHz stereo (`.mp3`). Бридж обязан подтвердить capability
  (`ffmpeg` найден, `libmp3lame`, успешный self-test); если capability нет — OGG/Opus пропускается
  (discard с причиной), аудио слушателю не страдает.
- **HLS/m3u8, неизвестные, неподдерживаемые и битые потоки** в v1 пропускаются (запись не
  создаётся, аудио слушателя не страдает).
- Недописанные/битые файлы **удаляются**: композиция считается завершённой только при переходе
  метаданных к другой композиции; при остановке станции, обрыве потока, устаревании заголовка,
  переполнении буфера, ошибке записи/перекодирования/проверки файл (`.part`/временный Ogg) удаляется.
  Первая композиция после включения/старта сессии не сохраняется: первый наблюдаемый заголовок
  задаёт базовую границу, запись начинается со следующего перехода `StreamTitle` (защита от
  недописанного старта); последняя композиция перед остановкой всегда удаляется.
- Настройка включается/выключается владельцем в кабинете; по умолчанию выключена.
- Файлы пишутся только в HA пользователя; RockServer не использует диск под аудио.
- В MVP обязателен список записей в веб-кабинете RockServer (с форматом файла).
- Приватность и юридическая осторожность: только личная запись владельца, opt-in, никаких публичных
  ссылок, шаринга и общей библиотеки; сырые ICY-заголовки, токены и cookie не попадают в логи.

## Вне рамок MVP

- Воспроизведение записей из веб-кабинета RockServer или приложений RockCast (файлы слушаются в HA;
  проксирование через бридж — отдельный следующий этап).
- Запись станций без прослушивания владельцем и без ICY-метаданных.
- Перекодирование MP3/AAC-ADTS, перепаковка ADTS→M4A, поддержка HLS/m3u8, OGG/Opus без рабочего
  ffmpeg в HA (вместо этого — пропуск/discard).
- Серверное хранение аудио, дедупликация одинаковых композиций, шаринг, экспорт наружу.
- Автоудаление завершённых записей в HA по возрасту/квоте (пользователь управляет своими файлами;
  HA-бридж только не даёт заполнить диск и сообщает статус).

## Архитектура

```text
Владелец слушает станцию (browser / native device)
        |
        v
Relay (GET /api/v1/stations/{id}/stream)
  - pump читает upstream: чистые аудио-чанки + ICY-блоки
  - существующий трекер сайд-эффектов даёт границы заголовков
        |
        +--> ListeningRecorder (история, как сейчас)
        |
        +--> RecordingTap (только владелец, настройка включена, HA-бридж online/capable)
                 |
                 v
             TrackRecorder / AudioPipeline (bounded RAM, без диска сервера)
               - сниффер: MP3 / AAC-ADTS / OggS / неизвестно (HLS/unknown -> skip)
               - MP3/AAC: режет исходные кадры по границам ICY; считает size/sha256/duration
               - OGG/Opus: парсит страницы/пакеты/CRC, кэширует заголовки Vorbis/Opus,
                 собирает валидный самостоятельный Ogg на трек (O3), считает source duration
               - государственный автомат: граница = смена StreamTitle; повтор не режет;
                 финализация только при переходе к следующей композиции; иначе discard
                 |
                 v  bounded очередь, не блокирует аудио
        HA bridge WSS (protocol v2, исходящий из HA)
          - hello: capabilities ["recordings"] (+ "recordings.ogg_transcode" после пробы ffmpeg)
          - текст: recording.start/finish/commit/discard, recording.settings
          - binary: version + recording_id + seq + payload (<= 16 KiB)
                 |
                 v
        rockserver_bridge в HA пользователя
          - passthrough: пишет payload байты в `<root>/<relative_path>.part`
          - ogg_transcode: подаёт Ogg-байты в stdin ffmpeg (фиксированные args) -> MP3 192k
            в `.part`; finish -> закрывает stdin, ждёт exit, проверяет rc/выход
          - flush + sha256 (+ duration для transcode) -> ready -> commit ->
            atomic rename `.part` в `.mp3`/`.aac`
          - discard / ошибка / обрыв / timeout -> kill ffmpeg, удалить `.part`
          - при старте/реконнекте чистит оставшиеся `.part`; готовые файлы не трогает
                 |
                 v
        `/media/rockserver/...` на HA (alex-center)
        (видно в HA Media Browser; MP3/AAC — исходные байты, OGG/Opus — MP3 192k)

Метаданные завершённых записей:
  PostgreSQL `track_recordings` (owner, станция, artist/title/raw_title, storage_mode,
  source_codec, output_format, bitrate_bps, started_at/ended_at, duration_ms, byte_size,
  sha256, relative_path) -> GET /api/v1/browser/recordings -> вкладка «Записи».

Настройка:
  `home_assistant_integrations.record_tracks` -> GET/PUT browser API -> push `recording.settings`
  в активный WSS-бридж; без online-бриджа запись не идёт (настройка сохраняется до подключения).
```

## Ключевые инварианты

1. **Только владелец и только прослушивание.** Запись запускается из relay-сессии с проверенным
   `user_id`; настройка читается для этого же пользователя; чужой трафик не попадает в запись.
2. **Границы композиций.** Граница — позиция ICY-метаданных в потоке: аудио до блока метаданных
   относится к предыдущей композиции, после блока — к новой. Повтор того же `raw_title`
   продолжает текущую композицию и не режет файл. Нет ICY/пустой заголовок — записи нет.
   Первый наблюдаемый заголовок после включения/старта задаёт базовую границу; первый
   сохраняемый трек начинается со следующего перехода заголовка (недописанный старт не пишем).
3. **Честное завершение.** Текущая композиция финализируется только при переходе к другому
   `raw_title`. При завершении сессии (disconnect, upstream error, lifetime limit, server
   interrupted), устаревании заголовка (`title stale`), ошибке/переполнении/обрыве бриджа,
   ошибке ffmpeg/записи текущий файл удаляется. Последняя композиция перед остановкой всегда
   удаляется (консервативно, даже если фактически успела закончиться).
4. **Защита от мусора.** Слишком короткие записи (порог по умолчанию 20 с, константа модуля)
   считаются недописанными/джинглами и удаляются; ошибка кодека, CRC/continuity Ogg или
   неполный поток на границе отправляют discard. Для OGG нельзя полагаться только на `rc=0`
   ffmpeg: сервер обязан сам проверять CRC/полноту пакетов/страниц до `finish`.
5. **Форматы.** MP3/AAC-ADTS (`storage_mode=passthrough`): файлы `.mp3`/`.aac` содержат
   неизменённые исходные кадры, выровненные по границам кадров кодека, без ICY; стартовые
   артефакты (MP3 ~40–65 мс, AAC ~23 мс) приняты. OGG Vorbis/Opus (`storage_mode=ogg_transcode`):
   сервер отдаёт валидный самостоятельный Ogg на трек (O3), HA-бридж своим ffmpeg получает
   MP3 192 kbps CBR 44.1 kHz stereo (`.mp3`). HLS/unknown/битые потоки пропускаются.
6. **Диск сервера не используется.** Сервер держит только ограниченные буферы в памяти
   (неполный кадр/пакет, кэш Ogg-заголовков ≤ ~64 КБ на поток) и метаданные в PostgreSQL.
   Медленный HA/полный буфер обрывает запись, но не аудио слушателя. Перекодирование OGG/Opus
   идёт только на HA; сбой ffmpeg затрагивает только текущий трек.
7. **HA-путь и безопасность.** Имя и относительный путь формирует сервер из безопасного slug и
   id (не из сырого ICY-заголовка); бридж проверяет, что итоговый путь остаётся внутри
   настроенного media-root, отклоняет `..`, абсолютные пути и управляющие символы. Запись идёт
   во временный `.part`, финальный файл появляется только после commit. Для passthrough сервер
   заранее знает ожидаемые `byte_size`/`sha256` и сверяет отчёт бриджа; для ogg_transcode
   сервер проверяет границы/полноту источника и валидирует отчёт бриджа о размере/sha256/длительности.
8. **OGG/Opus ограничения.** Заголовки Ogg кэшируются с начала сессии; если запись включили
   посреди сессии после прохождения заголовков — OGG/Opus в этой сессии пропускается (MP3/AAC
   пишутся). Opus TOC code 2/3 должны поддерживаться по RFC 6716 или явно отправлять discard
   с причиной; ошибка разбора Vorbis setup → discard/пропуск OGG. Гранулярность границы OGG —
   ≤ одного пакета (~20–40 мс в спайке), не страницы.
9. **Совместимость.** Сервер принимает старый `protocol_version: 1` без записи; новый бридж
   использует v2. Порядок выката: сначала сервер, затем компонент HA (как и в прошлых релизах).
   Старый сервер с новым бриджем несовместим — это фиксируется в чек-листе деплоя.
10. **Логи и приватность.** В логах только безопасные коды/идентификаторы, без `raw_title`,
    путей с названиями, cookie, bearer-токенов, содержимого потоков и stderr ffmpeg.

## Контракты (ориентир для реализации)

### Миграция `0033_add_track_recordings.sql`

- `ALTER TABLE home_assistant_integrations ADD COLUMN record_tracks boolean NOT NULL DEFAULT false;`
  Настройка читается/меняется только для активного аккаунта с активной (не revoked) HA-интеграцией;
  отсутствие интеграции/revoked/soft-deleted аккаунт → чтение `false`, запись настройки и вставка
  записей отклоняются. Повторный provision/перепривязка сбрасывает `record_tracks = false`
  (включая CLI `ha_bridge_admin provision`, который делегирует в общий store-путь).
- Таблица `track_recordings` (только подтверждённые финализированные записи):
  `id uuid PK`, `user_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE`,
  `station_id varchar(256) NOT NULL`, `raw_title text NOT NULL` (1..512, без управляющих
  символов/NUL, CHECK `raw_title !~ '[[:cntrl:]]'`),
  `artist text NULL`, `title text NULL`,
  `storage_mode text NOT NULL CHECK (storage_mode IN ('passthrough', 'ogg_transcode'))`,
  `source_codec text NOT NULL CHECK (source_codec IN ('mp3', 'aac', 'vorbis', 'opus'))`,
  `output_format text NOT NULL CHECK (output_format IN ('mp3', 'aac'))`,
  `bitrate_bps integer NOT NULL CHECK (bitrate_bps > 0)`,
  `started_at timestamptz NOT NULL`, `ended_at timestamptz NOT NULL`,
  `duration_ms integer NOT NULL CHECK (duration_ms > 0)`,
  `byte_size bigint NOT NULL CHECK (byte_size > 0)`,
  `sha256 bytea NOT NULL CHECK (octet_length(sha256) = 32)`,
  `relative_path text NOT NULL` (1..512, без управляющих символов),
  `created_at timestamptz NOT NULL DEFAULT now()`,
  CHECK: `ended_at >= started_at`; для `passthrough` `source_codec IN ('mp3','aac')` и
  `output_format = source_codec`, `bitrate_bps` — фактический исходный битрейт;
  для `ogg_transcode` `source_codec IN ('vorbis','opus')`, `output_format = 'mp3'`,
  `bitrate_bps = 192000`; расширение `relative_path` согласовано с `output_format`
  (`.mp3`/`.aac`).
- Индекс `(user_id, started_at DESC, id DESC)` для owner-scoped страниц.
- Незавершённые записи в БД не попадают; состояние in-flight живёт в памяти и чистится при
  завершении/обрыве/рестарте. Если нужно диагностическое состояние — только как bounded in-memory
  метрики, без строк в списке.

### Протокол HA bridge v2

- `integration.hello` v2 добавляет ограниченный блок capability/status записи:
  `recording_capabilities: ["passthrough"]` (запись файлов в media root) всегда и
  `"ogg_transcode"` только после успешной пробы `ffmpeg` (файл найден, есть `libmp3lame`/
  декодеры Vorbis/Opus, успешный self-test 0.1–1 с PCM-тишины → непустой MP3 с frame sync;
  версия ffmpeg в протокол не передаётся — хранится/используется локально в бридже для
  capability/логов без путей/секретов). В v2 поле обязательно именно как массив
  (0..=2 уникальных значения); для v1 любое его присутствие (включая `null`/`[]`) отклоняется.
  В v2 `integration.heartbeat` может необязательно нести `recording_capabilities` — отсутствие
  сохраняет текущие capability, валидный массив обновляет их для будущих записей; `null`/дубли/
  неизвестные/длинные значения отклоняются. Сервер по-прежнему принимает v1 без записи.
- `integration.welcome` v2 возвращает `capabilities: ["recordings"]` и текущее значение
  `recording_enabled`; смена настройки владельцем пушится кадром `recording.settings`.
- Сервер -> бридж:
  - текст `recording.start`: `recording_id`, `relative_path` (с итоговым расширением
    `.mp3`/`.aac`), `storage_mode` (`"passthrough"` | `"ogg_transcode"`), `source_codec`
    (`"mp3"|"aac"|"vorbis"|"opus"`), `output_format` (`"mp3"|"aac"`), `mime`
    (`"audio/mpeg"|"audio/aac"`), `bitrate_bps` (исходный для passthrough, `192000` для
    ogg_transcode), `started_at`;
  - binary: `[version u8=1][recording_id 16 bytes][seq u32 BE]` + payload <= 16 KiB:
    для `passthrough` — готовые выровненные сжатые кадры MP3/AAC-ADTS; для `ogg_transcode` —
    байты валидного самостоятельного Ogg-потока трека (сначала header-страницы, затем
    audio-страницы; последняя с EOS, flush каждые 200–500 мс);
  - текст `recording.finish`: `recording_id`, `source_duration_ms` (длительность источника
    по кадрам/пакетам; используется для порога 20 с и валидации), для `passthrough` также
    `expected_byte_size` и `expected_sha256` (hex); для `ogg_transcode` эти два поля `null`
    (сервер не кодирует и не знает итоговый MP3);
  - текст `recording.commit`, `recording.discard` (bounded `reason`; `recording_id` только
    для стартовавшей записи — сервер не шлёт discard для never-started/zero-frame слота; бридж
    игнорирует discard/commit/error для неизвестного id).
- Бридж -> сервер (текст): `recording.ready` (`recording_id`, `byte_size`, `sha256` hex,
  `duration_ms` — фактическая длительность итогового файла; для `passthrough` достаточно
  `byte_size`/`sha256`/эха duration источника, для `ogg_transcode` обязательна длительность
  MP3 по кадрам/размеру CBR), `recording.committed`, `recording.error` (bounded `code`).
- Handshake и проверки:
  - `start` -> binary chunks -> `finish` -> бридж финализирует `.part`:
    - `passthrough`: проверить `byte_size`/sha256; отправить `ready`; сервер сверяет с
      ожидаемыми `expected_byte_size`/`expected_sha256` и `duration_ms` источника; `commit`;
      бридж атомарно переименовывает `.part` в `.mp3`/`.aac`; `committed`; сервер пишет строку
      `track_recordings` с проверенными значениями.
    - `ogg_transcode`: закрыть stdin ffmpeg, дождаться exit (таймаут ≥2–3 с, например 10 с),
      проверить `rc==0`, непустой вывод с MP3 frame sync, посчитать size/sha256/duration
      (бранность/таймаут); `ready`; сервер валидирует размеры/длительность/порог 20 с,
      полноту источника (CRC/Ogg packets) и `source_codec`; `commit`; rename в `.mp3`;
      `committed`; строка с фактическими значениями бриджа.
  - Любая ошибка/таймаут/дисконнект/превышение очереди -> `discard`/локальная очистка `.part`,
    kill ffmpeg, строка не пишется. Сервер не полагается на `rc=0` ffmpeg для обрезанного/битого
    Ogg — полноту гарантирует серверный Ogg-парсер до `finish`.
  - OGG/Opus при отсутствии capability `ogg_transcode`: сервер не стартует запись такого потока
    (`discard`/skip с причиной `transcoder_unavailable`), MP3/AAC и аудио слушателя не страдают.
- Backpressure: ограниченные очереди на сервере и в бридже (включая лимит одновременных
  `ogg_transcode` в HA-бридже); переполнение/таймаут = отмена текущей записи без влияния на
  relay-аудио. Существующий лимит частоты текстовых кадров сохраняется; серверные binary-кадры
  им не режутся, но ограничены размером/очередью/таймаутом.
- **Фактические лимиты/state machine протокола (Шаг 4):** `recording.finish.source_duration_ms`
  `20_000..=86_400_000` (20 с..24 ч; минимум 20 с проверяет сервер, бридж принимает/валидирует
  положительное значение в пределах до 24 ч); `byte_size`/`expected_byte_size`
  `1..=1_073_741_824`
  (1 B..1 GiB); `recording.ready.duration_ms` `1..=86_400_000` (для `ogg_transcode` ≥20_000,
  для `passthrough` точно равен source duration); `code`/`reason` соответствуют
  `[a-z0-9_-]{1,64}`; binary payload `1..=16 KiB` с заголовком
  `[version=1][uuid 16][seq u32 BE]`, seq с 0. Исходящая очередь 128 кадров на соединение,
  максимум 8 одновременных записей на бридж; таймауты по умолчанию: ready 10 с, commit 10 с,
  settings read 2 с, outbound send 10 с (`RecordingBridgeTimeouts`, настраиваются для тестов).
  `recording.error` сохраняется sticky в состоянии записи: последующие `send_chunk`/`finish`/
  `wait_ready`/`commit` возвращают `RemoteError { code }`/`remote_code()`, а не `Disconnected`;
  commit/discard для bridge-reported ошибок не отправляются. Ранний `recording.ready` до
  `finish` — `ProtocolError` (слот удаляется, один `discard` с reason `protocol_error`);
  `wait_ready` до `finish` — сразу `InvalidState` без таймаута/discard; повторный `wait_ready`
  после ready идемпотентно возвращает сохранённый `RecordingReady`; `commit` требует
  finish+ready. `recording.ready`/`committed`/`error` для неизвестных/устаревших id безопасно
  игнорируются; malformed/extra fields/JSON → 1007, невалидная семантика/capability/heartbeat/
  binary от бриджа → 1008/1003/1009 по типу.
- **Реестр/старт записи:** активный бридж регистрируется после v2 welcome; новое соединение
  того же integration заменяет старое, браузерные `provision`/`update_selection`/`revoke`
  закрывают активный сокет сразу; `revoke`/`rotate` через CLI в отдельном процессе закрывается
  на следующем heartbeat/ingest (окно ≤ ~30 с), поэтому Step 5 обязан стартовать запись через
  `RecordingBridgeHub::start_recording_verified(bridge_store, recording_store, user_id, spec)`
  (проверка активного epoch через `BridgeStore::heartbeat` и `RecordingStore::record_tracks_enabled`
  под bounded-таймаутом; подтверждённо устаревший epoch → снятие generation и `bridge_offline`,
  выключенная запись → `RecordingDisabled`/`recording_disabled` без разрыва сокета; при
  timeout/ошибке проверки heartbeat мост не снимается, старт отклоняется bounded-ошибкой).
  Реестр process-local, сбрасывается при рестарте процесса. Публичный API: `start_recording`,
  `start_recording_verified`, `send_chunk`, `finish`, `wait_ready`, `commit`, `discard`,
  `push_settings`, `disconnect_owner`, `is_online`, `active_capabilities`.
- HA-компонент пишет в `/media/rockserver` по умолчанию (настраиваемо в options), не блокирует
  event loop (диск и ffmpeg — через executor/потоки), сам проверяет свободное место/резерв и
  удаляет все `.part` при старте/реконнекте, завершённые файлы не удаляет. Аргументы ffmpeg
  фиксированные, без shell: `-hide_banner -loglevel error -nostdin -y -i pipe:0 -map_metadata -1
  -vn -ac 2 -ar 44100 -c:a libmp3lame -b:a 192k -write_xing 0 -id3v2_version 0 -write_id3v1 0
  -f mp3 pipe:1`; stderr не логируется (bounded/discard).

### Аудио-пайплайн и события записи (Шаг 3, фактические ограничения)

- **Форматы и постоянство потока:** MP3 (MPEG1/2/2.5, Layer I/II/III, CBR/VBR) и AAC-ADTS
  (7/9-байтовый заголовок, 1024 сэмпла, HE-AAC структурно как ADTS, но реальный HE-AAC не
  проверялся); `version/layer/sample_rate` MP3 и `profile/sample_rate_index/channel_configuration`
  ADTS должны оставаться постоянными на протяжении потока, иначе `InvalidStream` → discard.
  Средний битрейт passthrough считается по байтам/длительности (>0); для VBR/ADTS — средний.
- **Vorbis/Opus заголовки:** Vorbis ID ровно 30 байт, `blocksize` exponents `6..=13`,
  `bs0 <= bs1`; `sample_rate` только `1_000..=192_000`; Vorbis comment (`\x03vorbis`) и OpusTags
  валидируются по структуре/длинам/UTF-8 (OpusTags допускает RFC 7845 trailing padding/данные);
  OpusHead: family 0 — ровно 19 байт, channels 1/2; family 1 — channels 1..=8; прочие family —
  точная длина/stream+coupled/bounds; `mapping < stream_count + coupled_count` или `255`
  (silence), `stream_count + coupled_count <= 255`. Первый header-пакет (`Vorbis ID`/`OpusHead`)
  обязан целиком помещаться в одну BOS-страницу без continuation; остальные заголовки
  раскладываются по страницам с последовательным `seq`, `granule=0` на завершающей/ID-странице
  и `granule=-1` на промежуточных continuation-страницах OpusTags; кэш заголовков ≤64 KiB.
- **Ogg writer:** `flush_ms` клампится `10..=1000` (default `250`); `pending+held` ≤ 256 KiB и
  ≤ 512 пакетов; превышение → `BufferOverflow` (discard), арифметика checked. Ogg-трек отдаётся
  валидным standalone потоком (header pages, последовательный seq/CRC, относительный granule,
  EOS только при нормальном `Finish`; для Opus granule учитывает `pre_skip`). Opus TOC code 0/1
  поддержаны, code 2/3 явно → `UnsupportedOpusPacket` (discard).
- **Путь:** `build_recording_relative_path` fallible (`Result`), использует `checked_to_offset`
  (без паники на экстремальных `OffsetDateTime`), полный 32-hex UUID в имени (не 8 hex),
  безопасный ASCII-slug с fallback; результат проходит `validate_relative_path`.
- **События `TrackRecorder`:** `Start`/`Chunk` (≤16 KiB)/`Finish`/`Discard`.
  `DiscardReason`: `too_short`, `title_stale`, `session_ended`, `interrupted`, `invalid_title`,
  `invalid_timestamp`, `unsupported_format`, `invalid_stream`, `transcoder_unavailable`,
  `ogg_headers_missing`, `unsupported_opus_packet`, `buffer_overflow`.
  `Discard.recording_id = Some(id)` только если `Start` уже отправлен; never-started/zero-frame
  слот и session-level skip → `None`. При `ogg_transcode=false` любой Ogg-подобный исход
  (`Detected`/`OggHeadersMissing`/битый Ogg/с ведущим мусором) даёт `TranscoderUnavailable` без
  `Start`/чанков. `RecordingFinish.duration_ms = Some(source_duration_ms)` для passthrough и
  `None` для `ogg_transcode` (в протокол отдельно не сериализуется; `expected_*` только для
  passthrough). Для Ogg writer держит одну завершённую audio-страницу для возможного EOS.

### HTTP API (browser, owner-scoped)

- `GET /api/v1/browser/recordings?limit=&offset=[&station_id=]` — постраничный список
  финализированных записей владельца (`limit` 1..50, default 20; `offset` 0..10000;
  строгая валидация, 400 `malformed_request`). Поля элемента: `id`, `station_id`,
  `station_name` (nullable, LEFT JOIN каталога), `raw_title`, `artist`, `title`,
  `storage_mode`, `source_codec`, `format` (`mp3`/`aac`), `mime` (`audio/mpeg`/`audio/aac`),
  `bitrate_bps`, `recorded_at` (`started_at`), `duration_ms`, `byte_size`, `relative_path`
  (чтобы найти файл в HA). Ответ `{recordings, limit, offset, has_more}`;
  `Cache-Control: no-store`, `X-Request-Id`; ошибки 401/403/503 в существующем формате
  `code`/`message`/`request_id`/`details`; без user/integration/session id, токенов и
  лишних персональных данных.
- `GET /api/v1/browser/home-assistant` расширяется блоком `recording`:
  `enabled` (из БД под bounded-таймаутом; ошибка/отсутствие store → `false`),
  `bridge_online`, `capabilities` (подмножество `["passthrough","ogg_transcode"]`, `[]` offline),
  `ready` (`connected && bridge_online && enabled && capabilities содержит passthrough`),
  `reason` — enum/`null` (`store_unavailable`, `integration_not_connected` (нет/revoked/
  неактивный аккаунт), `disabled`, `bridge_offline`, `capability_missing`), вычисляется по
  единому атомарному снимку хаба.
- `PUT /api/v1/browser/home-assistant/recording` с телом `{"enabled": bool}` —
  та же owner-browser/trusted-proxy/CSRF-защита, что у `selection`/`credential` (Origin/
  x-forwarded-proto/cookie/X-CSRF-Token: `403 untrusted_request`/`csrf_failed` при отсутствующем
  или битом заголовке, `401 authentication_required` для неверного значения по общему
  механизму); строгое JSON-тело только `enabled: bool` (точный media type `application/json`
  с допустимыми параметрами, без дублей/лишних полей; ошибки → `400 malformed_request`,
  тело >16 KiB → `413 request_too_large`); сохраняет настройку через
  `RecordingStore::set_record_tracks_enabled`; при успехе пушит `recording.settings` активному
  бриджу (offline/переполнение очереди не ошибка; значение также видно в следующем welcome,
  гонка welcome/регистрация закрывается перечитыванием/доп. push); ответ `204 No Content` с
  no-store/request-id. Нет активной интеграции/revoked/неактивный аккаунт → `404 integration_not_found`;
  нет/ошибка recording store → `503 integration_unavailable`.
- `api/openapi.yaml` и контрактные тесты обновляются вместе с поведением.

### Веб-кабинет (MVP)

- В карточке «Home Assistant» — переключатель «Сохранять треки» с состояниями
  включено/выключено/сохранение/ошибка, статусом OGG/Opus-транскодера (поддержка ffmpeg) и
  честной подсказкой, что запись идёт только при подключённом HA и сохраняется в его медиатеку.
- Новая вкладка «Записи» в `SidebarNav`: постраничный список (loading/empty/error/retry,
  «показать ещё»), отображение `Artist — Title` с fallback на `raw_title`, станция, дата,
  длительность, размер, формат (`MP3`/`AAC`; для OGG/Opus — MP3 после транскода); адаптив под
  шесть вкладок на мобильных (без горизонтального скролла, `:focus-visible` сохраняется).
  Воспроизведение в MVP — в HA Media Browser, не в кабинете.

## План работ по шагам

Работаем по одному шагу: я выдаю промпт сабагенту-исполнителю, он делает код/тесты/документацию и
прогоняет проверки, затем отдельный код-ревью агент проверяет diff, я проверяю замечания и приёмку
и только после этого выдаю следующий промпт. Все сборки/тесты/замеры — только на `alex-center`
(см. разделы ниже). Коммиты, push, деплой и синхронизация HA — только по отдельному решению
владельца. После каждого шага обновляются `docs/status.md` и `docs/tasks.md`; обязательные
проверки — `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`,
`cargo test` (плюс gated PostgreSQL, если доступна тестовая БД), для web — `pnpm typecheck`,
`pnpm test`, `pnpm build`, для Python — `python3 -m unittest discover -s home_assistant/tests -v`,
всегда `git diff --check`.

### Шаг 1. Аудио-спайк и фиксация кодека/энкодера — ВЫПОЛНЕН 2026-12-25

- Цель: выбрать и проверить способ получения валидных самостоятельных файлов композиций из
  MP3/AAC/OGG радио-потоков по границам ICY.
- Результат и принятые решения: зафиксированы в разделе `## Решение по аудио` — основной путь D
  (MP3 + AAC-ADTS passthrough), OGG/Opus через HA-транскод O3 (серверный Ogg packet-repack +
  ffmpeg в HA), HLS/unknown/битые пропускаются; стартовые артефакты D приняты. Все замеры,
  альтернативы A/B/C и команды воспроизведения — там же. `alex-center`; черновики в `/tmp/spike`
  не в репозитории; код/зависимости/образ не менялись. Приёмка: документированное решение с
  цифрами и командами; проверки/замеры на `alex-center`; блокеров нет.

### Шаг 2. Миграция, домен и хранилище настроек/записей — ВЫПОЛНЕН 2026-12-25

- Цель: `migrations/0033_add_track_recordings.sql` (`record_tracks` + `track_recordings` с полями
  `storage_mode`, `source_codec`, `output_format`, `bitrate_bps` и CHECK из раздела «Контракты»),
  модуль `src/recording/` (facade + `domain.rs` + `validation.rs` + `in_memory.rs` + `tests.rs`),
  `src/persistence/recording_postgres.rs`.
- Работа: модели/валидация/ошибки (`RecordingFormat`, `StorageMode`, `SourceCodec`,
  `NewTrackRecording`, `TrackRecording`, `RecordingStation`/страницы),
  `RecordingStore` (чтение/запись `record_tracks` для владельца, вставка финализированной записи,
  owner-scoped страница списка с nullable именем станции через LEFT JOIN каталога, сортировка
  `started_at DESC, id DESC`), in-memory fake, подключение в `RouterBuilder`/`AppState` и
  `with_postgres_account_stores` (без HTTP). Никаких аудиоданных в БД/на диске сервера.
- Приёмка: unit-тесты валидации форматов/режимов/битрейта/времени, пагинации/сортировки/
  изоляции владельцев; gated PostgreSQL-тест миграции, CHECK-ограничений, каскада аккаунта,
  настроек без интеграции/после revoke, вставки/списка; существующие тесты зелёные.
- Результат/ревью: миграция/домен/`PostgresRecordingStore`/fake готовы; на `alex-center`
  `cargo fmt --check`, строгий `clippy`, `cargo test` (380 lib), 40/40 gated PostgreSQL.
  Код-ревью пройдено (исправлены soft-deleted/неактивные аккаунты в fake, запрет control/NUL в
  `raw_title` в домене и CHECK, отсутствие паники RFC3339, тесты NULL round-trip/soft-delete/CLI
  provision, делегирование CLI provision в store, `domain.rs` разбит до <400 строк).

### Шаг 3. Аудио-пайплайн и жизненный цикл композиции — ВЫПОЛНЕН 2026-12-25

- Цель: `src/recording/audio/` (модули небольших размеров: сниффер кодека/контейнера; парсер и
  резак MP3; парсер и резак AAC-ADTS; Ogg-парсер страниц/CRC/lacing/пакетов, Vorbis setup и
  Opus TOC-длительности, сборка самостоятельного Ogg (O3)) и `TrackRecorder`/state machine без
  привязки к транспорту.
- Работа: сниффер отличает MP3 / AAC-ADTS / Ogg Vorbis / Opus / HLS-unknown/битое и требует
  цепочку валидных кадров/страниц; для passthrough режет по границе ICY (кадр до/после, ≤ одного
  кадра), считает size/sha256/duration; для Ogg кэширует заголовочные пакеты с начала сессии
  (≤ ~64 КБ), при отсутствии/ошибке setup/Opus TOC code 2–3 (реализовать RFC 6716 или явный
  discard с причиной) не стартует; собирает валидный Ogg-трек (sequence/CRC/EOS/относительный
  granule) и отдаёт страницы по мере накопления (flush 200–500 мс); state machine: базовый
  первый заголовок, старт записи со следующего перехода `StreamTitle`, повтор не режет, смена
  заголовка финализирует предыдущий и начинает следующий, discard при конце сессии/stale/
  переполнении/ошибке/неполном потоке/битом CRC, минимум 20 с (по источнику), безопасный
  генератор `relative_path` с `.mp3`/`.aac` (без path traversal/управляющих символов), bounded
  память/очередь, никаких блокирующих операций и записи на диск сервера.
- Приёмка: детерминированные unit-тесты с синтетическими ICY-потоками MP3 CBR/VBR, AAC-ADTS
  44.1/48, OGG Vorbis и Opus (ICY-граница в произвольном байте, первая/повтор/смена заголовка,
  stale/обрыв/короткий трек, CRC-битая/обрезанная страница, неподдерживаемый Opus TOC, мусор/
  HLS), валидность выходов через структурные проверки; отсутствие path traversal; лимиты памяти;
  горячий путь не блокируется.
- Результат/ревью: реализованы `audio/{sniff,mp3,adts,ogg/*}` (`page`, `vorbis`, `vorbis_setup`,
  `opus`, `demux`, `writer`), `paths.rs`, `recorder/{recorder,types,session,pipeline}.rs`,
  `track.rs`; события `Start`/`Chunk`/`Finish`/`Discard`; 68 recording-scoped тестов (436 lib
  всего), synthetic-фикстуры `tests/fixtures/recording/{vorbis,opus}_headers.ogg`; на `alex-center`
  `fmt`/строгий `clippy`/`cargo test` зелёные; временный probe подтвердил валидные MP3/AAC/Ogg и
  перекодирование Ogg→MP3 192 kbps ffmpeg. Код-ревью (2 раунда) исправило: bounded память Ogg
  writer, отсутствие паники `OffsetDateTime`/`InvalidTimestamp`, полную валидацию Ogg-заголовков
  (OpusHead mapping по RFC 7845, OpusTags с допустимым trailing, granule continuation `-1`),
  постоянство формата MP3/ADTS, полный UUID в пути, приоритет `TranscoderUnavailable` для Ogg без
  capability, `Discard.recording_id=None` для never-started, Rustdoc ADTS `profile`; оставшиеся
  ограничения: Opus TOC code 2/3 → discard, HE-AAC реально не проверялся.

### Шаг 4. Протокол HA bridge v2 на сервере (без relay) — ВЫПОЛНЕН 2026-12-25

- Цель: расширить `src/http/ha_bridge*` до v2 с обратной совместимостью v1, реестр онлайн-бриджей
  (capabilities `passthrough`/`ogg_transcode`) и транспорт записей; при необходимости разбить
  `src/http/ha_bridge.rs` на подмодули под лимит ~500 строк.
- Работа: приём v1/v2, capability/status записи в hello/heartbeat, welcome с capabilities/
  recording_enabled, push `recording.settings`, текстовые control-кадры `recording.start/finish/
  commit/discard` с полями из «Контрактов», binary-формат `[version][recording_id][seq]+payload
  <=16 KiB`, ограниченные очереди/таймауты/seq-проверки, режимы `passthrough` и `ogg_transcode`,
  ожидание `ready`/`committed`/`error`, сверка `byte_size`/`sha256`/`duration_ms` для passthrough
  и валидация границ/порога для ogg_transcode, discard при ошибках/обрыве/переполнении/
  отсутствии capability/устаревшем epoch, снятие регистрации при дисконнекте; сохранение
  anti-abuse лимитов.
- Приёмка: интеграционные тесты с fake WebSocket-клиентом (v1-совместимость, happy path для
  passthrough `.mp3`/`.aac` и ogg_transcode, несколько записей параллельно, переполнение/
  медленный клиент, битый sha256/размер/длина, обрыв, некорректные кадры, отсутствие
  capability, `recording.error`, timeout finish), обновление `docs/home-assistant-bridge.md`
  по протоколу v2; существующие HA-тесты не сломаны.
- Результат/ревью: `src/http/ha_bridge.rs` — тонкий фасад; `connection.rs`, `handlers.rs`,
  `protocol.rs`, `registry.rs`, `recording_transport.rs`, `session.rs`, `types.rs`, `io.rs`,
  `manage.rs`, `read.rs` (все новые/разделённые модули <400 строк; существующие изменённые
  `endpoints.rs` 437/`builder.rs` 453 <500). Реализованы v1/v2 hello, presence-aware
  `recording_capabilities` в hello и опциональное обновление в v2 heartbeat, welcome v2,
  `push_settings`, `start_recording_verified` (epoch + `record_tracks_enabled`, различает
  подтверждённо stale epoch и transient timeout/ошибку без снятия живого моста, TOCTOU-безопасен),
  sticky `RemoteError`, строгая state machine ready/finish/wait_ready/commit, приоритет close над
  очередью outbound при revoke/замене (`biased` + проверка закрытия). Интеграционные тесты
  `tests/ha_bridge_protocol_api` (45 тестов) + gated `browser_close` (41 PostgreSQL gated всего).
  На `alex-center`: `fmt`/строгий `clippy`/`cargo test` (444 lib-теста) и gated PostgreSQL 41/41
  зелёные. Ревью пройдено в 3 круга (исправлены heartbeat capability, потеря `recording.error`,
  early ready/wait_ready, presence `null`, CLI revoke-окно через verified start, TOCTOU,
  приоритет close, docs/close-коды, тесты границ/медленного клиента/privacy). Ограничения:
  реестр process-local; CLI rotate/revoke закрывается на следующем heartbeat/ingest (≤~30 с), но
  Step 5 обязан стартовать запись только через `start_recording_verified`.

### Шаг 5. Relay tap и серверная оркестрация записи — ВЫПОЛНЕН 2026-12-25

- Цель: связать relay-сессию владельца, настройку, реестр бриджей (capabilities), аудио-пайплайн
  `TrackRecorder`/Ogg repacker, `RecordingStore` и метрики в единый поток.
- Работа: `RecordingService`/координатор в `AppState`/builder; tap только для
  `ListenerIdentity.user_id` с включённой настройкой и online-бриджем; сниффер формата по чистым
  аудио-чанкам relay (MP3/AAC/OGG/Opus; HLS/unknown — skip/discard); выбор режима:
  MP3/AAC → `passthrough`, OGG/Opus → `ogg_transcode` только при capability бриджа, иначе
  skip/discard с причиной; кэш Ogg-заголовков с начала сессии (если включили запись после
  прохождения заголовков — OGG/Opus в этой сессии не пишется); передача чистых аудио-чанков
  после успешной отправки слушателю (non-blocking `try_send`) и границ заголовков из единого
  трекера (включая stale/expire/сессию); базовый первый заголовок и старт записи со следующего
  перехода; финализация и запись строки только после подтверждённого commit; discard/удаление
  при любом обрыве/ошибке/переполнении; bounded метрики (`started/finalized/discarded{reason}/
  bytes/errors`) без сырых заголовков/путей в логах.
- Приёмка: интеграционные тесты relay с fake ICY upstream и fake bridge: включено/выключено/
  нет бриджа/чужой пользователь/нет ICY/повтор заголовка/первый заголовок без записи/смена
  заголовка/остановка на середине/upstream error/lifetime limit/медленный или упавший бридж/
  отсутствие `ogg_transcode`/mid-session OGG без заголовков (аудио слушателя не страдает, строки
  пишутся только для финализированных файлов); лог-гард на отсутствие `raw_title`/токенов.
- Результат/ревью: `src/http/recording_tap.rs` + `recording_tap/{types,service,worker,lifecycle,
  finalize,telemetry,tests}.rs` (все <400), изменения в relay/listening, state/builder,
  metrics (5 bounded-метрик: `recording_started_total{storage_mode}`,
  `recording_finalized_total{storage_mode}`, `recording_discarded_total{reason}`,
  `recording_bytes_total{storage_mode}`,
  `recording_errors_total{stage,reason,remote_code}`). Tap через bounded-канал 128 и
  `AtomicBool`-гейт, poll настройки ~2 с (инъекция для тестов), старт через
  `start_recording_verified`, `Finish` ждёт ready+commit и только потом вставляет запись;
  вставка в store ограничена таймаутом; смена capability пересоздаёт recorder (активный трек
  discard, Ogg без заголовков skip); после терминальной остановки tap деактивируется;
  zero-audio сессии не дают ложного `interrupted` discard; session-level `Discard(None, Interrupted)`
  подавляется детерминированно (стартовавшие слоты считаются один раз по `Some(id)`);
  `on_title` без клонирования при неактивном tap; флип capability у активной passthrough-записи
  не прерывает её (новый бит применяется после завершения трека/idle; Ogg/stopped пересоздаются).
  Тесты: `tests/relay_recording_api` (38 тестов, все модули <400), 452 lib-теста всего,
  gated PostgreSQL 41/41; на `alex-center` `fmt`/строгий `clippy`/`cargo test` зелёные,
  relay-набор прогнан 8 раз; sleep-флаки заменены ожиданием наблюдаемых событий (короткие
  settle-паузы только для негативных no-event проверок в `basics.rs`). Ревью пройдено
  (несколько кругов): добавлены timeout store, пересоздание/отложенное применение capability,
  деактивация tap после stop, отсутствие ложной метрики без аудио, тесты commit timeout/
  invalid_title/start-ошибок/poll-ошибок/ServerInterrupted/точного passthrough-фрагмента без
  ICY, мёртвая проверка `StreamTitle` исправлена, `failures.rs`/worker разбиты, docs уточнены.
  Ограничения: изменение настройки/capability замечается за ~poll-интервал; активная
  passthrough-запись продолжается при флипе capability (бит применяется позже); переполнение
  tap-очереди останавливает запись до конца сессии; таймаут вставки на реальном PostgreSQL —
  неизвестный исход (идемпотентная вставка по `id` может завершиться после таймаута, HA-файл
  уже закоммичен; метрика `store/timeout` не гарантирует отсутствие строки).

### Шаг 6. Python-компонент `rockserver_bridge`: запись в HA и OGG-транскод — ВЫПОЛНЕН 2026-12-25

- Цель: `home_assistant/custom_components/rockserver_bridge` умеет v2-протокол, запись файлов
  в медиатеку HA для `passthrough` и перекодирование `ogg_transcode` через ffmpeg.
- Работа: переработать event loop бриджа (отдельный reader/dispatcher, сериализованные отправки,
  sensor/heartbeat/forecast не блокируются входящими control/binary кадрами, дисковыми
  операциями и ffmpeg); capability-проба ffmpeg при старте/реконнекте (файл, `libmp3lame`,
  декодеры vorbis/opus, self-test PCM-тишины → MP3 frame sync; результат и версия в hello/
  heartbeat, без путей/секретов); настройки `media_root` (по умолчанию `/media/rockserver`),
  резерв свободного места/лимит, лимит одновременных `ogg_transcode`; запись через executor в
  `.part`: passthrough — проверка размера/sha256, ready/commit/atomic rename; ogg_transcode —
  запуск ffmpeg с фиксированными args (без shell), подача Ogg-байтов в stdin, сбор MP3 из stdout
  в `.part`, bounded stderr без логирования, на `finish` закрытие stdin, ожидание exit с
  таймаутом, проверка `rc==0`/непустого MP3, подсчёт size/sha256/duration, ready/commit/rename;
  discard/error/обрыв/таймаут → SIGKILL ffmpeg, удаление `.part`, очистка всех `.part` при
  старте/реконнекте (готовые файлы не трогать); проверка пути (внутри root, без `..`/абсолютных/
  управляющих символов); bounded очереди и безопасные логи без заголовков/путей/содержимого
  ffmpeg; обновить manifest/config_flow/strings (media_root).
- Приёмка: python unittest с fake WS, временным каталогом и fake-ffmpeg исполняемым файлом на
  happy path passthrough и ogg_transcode, commit/discard, битый sha256/размер, ошибка/таймаут/
  SIGKILL ffmpeg, отсутствие ffmpeg (capability false), переполнение/медленный диск, обрыв/
  реконнект, path traversal, нехватку места, параллельные записи, сохранность sensor/heartbeat/
  forecast поведения; существующие HA-тесты зелёные.
- Результат/ревью: компонент разбит на `connection.py`, `session.py`, `protocol.py`, `media.py`,
  `ffmpeg.py`, `recording_base.py`, `passthrough.py`, `transcode.py`, `recordings.py`, обновлены
  `__init__.py`/`config_flow.py`/`manifest.json` 0.2.0/`strings.json`; опции `media_root`
  (только выделенный каталог; запрещены `/`, `/media`, `/config`, `/home`, `/root`, `/etc`,
  `/usr`, `/var`, `/tmp`, `/mnt`, `/opt`, `/srv`, `/run`, `/boot`, `/dev`, `/proc`, `/sys`;
  вложенные каталоги вроде `/media/rockserver` разрешены) и `ffmpeg_path`;
  capability-проба с bounded stdout 128 KiB/команду, общий таймаут 6 с, self-test 0.25 с
  PCM-тишины, `output_too_large`; v2 reader/serialized sender/pacing/forecast/heartbeat/backoff
  сохранены; лимиты 8 записей, 4 одновременных `ogg_transcode`, 1 GiB, 24 ч, резерв 50 MiB,
  очередь 32×16 KiB; no-clobber commit через `os.link`+`os.unlink`+fsync (без hardlink —
  явный `commit_failed`, без перезаписи); поздние/битые кадры после finish/ready/commit
  игнорируются; отмена во время открытия `.part` безопасно закрывает/удаляет файл; cleanup
  `.part` при старте/реконнекте только внутри root. Commit атомарный no-clobber
  (`os.link`+`os.unlink`), cancel-safe: успешный возврат `send(recording.committed)` —
  точка невозврата (поздние closing/discard не удаляют final), при отмене/ошибке до
  подтверждённой отправки созданный финал откатывается, `commit_io` под shield с bounded
  grace и фоновым observer-cleanup при зависшем ФС-потоке (close остаётся bounded; observer
  не отменяется close и дожидается потока), `recording_enabled` — информационное зеркало
  (сервер авторитетен), откат при неоднозначном `send(committed)` задокументирован как
  best-effort. Тесты `home_assistant/tests` — 77/77 (5 прогонов подряд), `cargo
  fmt/check/clippy/test` зелёные (452 lib + 45 `ha_bridge_protocol_api` + 38
  `relay_recording_api`), ручная проверка реальным ffmpeg 8.0.1 в temp root на synthetic
  Vorbis/Opus: MP3 192 kbps CBR 44.1 kHz stereo, длительность 60029 мс, `ffprobe`/decode
  чистые, commit/cleanup корректны. Ревью исправило: обработку поздних кадров, отмену
  open-part, bounded stdout пробы, ограничение media_root, атомарный no-clobber commit,
  cancel-safe commit (откат только до подтверждённой отправки/фоновый observer),
  мёртвый код, флаки и тесты commit/discard/закрытия/ffmpeg stdin/медленного диска.
  Ограничения: hardlink обязателен для commit (иначе явный `commit_failed`), при зависшем
  диске close может ждать завершения дискового потока дольше 5-секундного окна, откат при
  ошибке/отмене `send(committed)` может оставить редкую строку БД без файла (нет ack);
  live HA не деплоился (сервер→HA порядок).

### Шаг 7. Browser API, OpenAPI и контрактные тесты — ВЫПОЛНЕН 2026-12-25

- Цель: owner-scoped `GET /api/v1/browser/recordings`, блок `recording` в
  `GET /api/v1/browser/home-assistant` и `PUT /api/v1/browser/home-assistant/recording`.
- Работа: новые обработчики/роуты по образцу `browser_listening`/`home_assistant` (trusted
  proxy + browser cookie + CSRF, строгая валидация, 400/401/403/503, no-store, X-Request-Id),
  DTO с полями из «Контрактов» (`storage_mode`, `source_codec`, `format`/`mime`, `bitrate_bps`,
  `duration_ms`, `byte_size`, `relative_path`, nullable имя станции) без внутренних id/секретов,
  статус capability и пушинг настройки в активный бридж, обновление `api/openapi.yaml`.
- Приёмка: HTTP-интеграционные тесты (авторизация/ошибки/пагинация/фильтр/изоляция владельцев/
  nullable имя станции/заголовки/отсутствие утечек, статус capability, PUT настройки),
  контрактные OpenAPI-тесты, существующие тесты зелёные.
- Результат/ревью: `src/http/browser_recording.rs` (167), новый общий `src/http/browser_query.rs`
  (136; строгий percent/UTF-8-разбор query, fallible RFC3339, используется также
  `browser_listening.rs`), `src/http/ha_bridge/{read,manage,registry,handlers}.rs`; DTO/ответы
  точно по контракту; overview `recording` вычисляется по единому атомарному снимку хаба после
  bounded-чтения настройки; гонка welcome/регистрация закрыта перечитыванием настройки и
  push `recording.settings` после регистрации; PUT проверяет точный `application/json`
  (параметры допустимы), strict body 400 `malformed_request`/413 `request_too_large`,
  404 `integration_not_found`, 503 при отсутствии/ошибке store, 204 no-store, push активному
  бриджу; CSRF/Origin/cookie как у существующих HA-мутаций; `format_rfc3339` без паники
  (503 на неформатируемое время); OpenAPI пути/схемы/ответы 400/413 с `ErrorResponse` и
  описанием Content-Type; privacy-гард проверяет реальные HA-токены. Тесты: `recording_api`
  16/16, `recording_api_logs` 1/1, `openapi_contract` 25/25, `ha_bridge_protocol_api` 48/48
  (включая welcome race и reconcile error/замена соединения), `listening_read_api` 5/5,
  `relay_recording_api` 38/38, lib 452, gated PostgreSQL 42/42; на `alex-center`
  `fmt`/строгий `clippy`/`cargo test` зелёные. Пост-регистрационное перечитывание настройки
  различает `Ok(value)` и ошибку/таймаут (`Option<bool>`, ложный `settings` не шлётся) и пушит
  только в конкретную активную identity (`push_settings_for_identity`); порядок с параллельными
  recording-кадрами не строго фиксирован.
  Ограничения: `reason="integration_not_connected"` покрывает отсутствие/revoked/неактивный
  аккаунт (отдельного revoked-признака в read-модели нет); неверное значение CSRF-токена даёт
  существующий combined 401, отсутствующий/битый заголовок — 403; welcome может выполнить
  второе bounded-чтение настройки и идемпотентный `recording.settings`.

### Шаг 8. Веб-кабинет: настройка и вкладка «Записи» — ВЫПОЛНЕН 2026-12-25

- Цель: переключатель «Сохранять треки» в карточке Home Assistant и страница списка записей.
- Работа: типы/методы `web/src/api.ts`; хук постраничной загрузки по образцу `listening`;
  компонент списка с loading/empty/error/retry, форматтерами, форматом (`MP3`/`AAC`) и
  статусом OGG/Opus-транскодера в карточке HA; новая вкладка в `SidebarNav` и `AccountCentre`;
  стили под 6 вкладок и брейкпоинты 900/760/390; обновление harness-фикстур и статических/
  UX-тестов; сохранение единственного `<audio>` и текущего поведения плеера.
- Приёмка: `pnpm typecheck`, `pnpm test`, `pnpm build` зелёные; тесты на переключатель, пейджер,
  пустые/ошибочные состояния, форматы, адаптив и подсказку про HA Media Browser.
- Результат/ревью: `api.ts` (128), `recordingPaging.ts` (293, вынесен исполняемый
  `createRecordingPagerController`), `homeAssistantRecording.ts` (249, чистая state-логика
  карточки), `useRecordingPages.ts` (76), `RecordingsView.tsx` (128),
  `HomeAssistantCard.tsx` (292), `DevicesView.tsx` (51), `AccountGate.tsx` (25),
  `AccountCentre.tsx` (488), `SidebarNav.tsx` (72), новые recording/HA-switch стили в
  `recordings.css` (133) через `@import`, `style.css` базовый (1101; pre-existing большой),
  `browser-harness.mjs` (638 pre-existing >500). UX: переключатель с `role=switch`/
  `aria-disabled`/`aria-busy`/focus guard, состояния saving/error/success, русские подсказки по
  всем `reason`/capability, путь медиатеки «по умолчанию /media/rockserver», причина OGG/Opus
  «нужен рабочий ffmpeg и поддерживающий бридж», ошибки API без серверных деталей; вкладка
  «Записи» с форматом/транскод-бейджем, Artist—Title fallback, станцией, датой, длительностью,
  размером, без playback/лишних полей; 6 вкладок на 768/760 (390 compaction), 900 — wrap
  записи. Исправлена major-гонка `load`/`toggleRecording` (loading снимается для актуального
  запроса, `busy`/`recordingBusy` взаимоисключающие, `superseded` сохраняет подтверждение);
  исполняемые тесты state-контроллера и пейджера (`state-controller.mjs`, `api-paging.mjs`,
  `ui-fixtures.mjs`, `recordings-harness.mjs`). Тесты: `pnpm typecheck`, `pnpm test` 67/67,
  `pnpm build`, `cargo fmt/check/clippy/test` (452 lib, 48 `ha_bridge_protocol_api`, 38
  `relay_recording_api`, 16 `recording_api`, 25 `openapi_contract`, 42 gated ignored) зелёные;
  DOM/React-хук и CSS/навигация проверяются статически (React DOM test runner отсутствует);
  фильтра по станции в UI MVP нет (хук/API поддерживают `stationId`).

### Шаг 9. Документация, итоговая проверка и чек-лист выката — ВЫПОЛНЕН 2026-12-25

- Цель: согласованная документация и проверяемый релиз без самовольного деплоя.
- Работа: обновлены `docs/architecture.md` (фактическая owner-only запись, аудио-пайплайн, протокол
  v2, persistence, HTTP API, веб-кабинет, метрики, HA-компонент и ограничения),
  `src/ARCHITECTURE.md` (карта модулей и тестов), `docs/home-assistant-bridge.md` (актуальный
  статус выката/живого HA, ссылки на API/кабинет/чек-лист), `docs/service-diagrams.html`
  (новая CURRENT-секция записи и потоков, обновлённые HA-заметки, UTF-8/HTML проверены),
  `README.md` (краткое описание и ссылки), этот roadmap (статус и чек-лист ниже),
  `docs/status.md`/`docs/tasks.md` (итоговая запись Шага 9). Код, тесты, зависимости, миграции
  и `Cargo.toml` не менялись.
- Результат/проверки (alex-center, 2026-12-25): документация актуализирована и синхронизирована;
  `cargo fmt --check`, строгий `clippy`, полный `cargo test` (452 lib, 48 `ha_bridge_protocol_api`,
  38 `relay_recording_api`, 25 `openapi_contract`, 16 `recording_api`, 5 `listening_read_api`,
  1 `recording_api_logs`, 1 `logs_no_request_text_api`, существующие наборы; 42 gated PostgreSQL
  ignored по умолчанию), disposable gated PostgreSQL **42/42**, web `pnpm typecheck` / `pnpm test`
  **67/67** / `pnpm build`, Python `unittest` **77/77**, `git diff --check` — зелёные; подробности в
  `docs/status.md`/`docs/tasks.md`. В документации отражено только проверенное поведение;
  непроверенное перечислено явно. Коммит/push/деплой и обновление живого HA не выполнялись.

## Чек-лист выката и отката

Выполняет владелец/оператор по отдельному решению. В этом репозитории шаги **не выполнялись**:
нет коммита/push, деплоя, синхронизации компонента и рестарта живого HA. Не вставлять в команды,
логи или документацию пароли, токены, приватные ключи и значения `.env`.

### (а) Предполётные проверки и бэкап

1. Убедиться, что текущее рабочее дерево/коммит прошли обязательные проверки (`cargo fmt
   --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test`,
   `pnpm typecheck/test/build`, `python3 -m unittest discover -s home_assistant/tests -v`,
   `git diff --check`) и что production/HA не затрагивались.
2. Снять и проверить restorable-бэкап production PostgreSQL перед любыми изменениями (миграция
   `0033_add_track_recordings.sql` применяется автоматически при старте нового сервера: добавляет
   `home_assistant_integrations.record_tracks` и таблицу `track_recordings`). На пустой/тестовой
   БД заранее проверить миграции тем же механизмом startup migrations; для gated-проверки
   использовать только одноразовый контейнер/тестовую БД, без production-данных и секретов.
3. Убедиться, что в релизном дереве нет `.env`, `logs`, `reports`, временных файлов, ключей и
   `__pycache__`; версия `rockserver_bridge/manifest.json` — `0.2.0`. Зафиксировать (не коммитить)
   хеши файлов компонента для сверки после копирования.
4. Порядок обязателен: **сначала новый сервер, затем HA-компонент**. Старый v1-компонент
   совместим с новым сервером (продолжает работать без записи); новый v2-компонент со старым
   сервером несовместим и требует v2 welcome.

### (б) Сборка и деплой сервера

1. По решению владельца закоммитить/собрать релиз и выполнить штатный деплой OPS-001-D
   (коммит, сборка образов, передача, миграции при старте, readiness). Без отдельного решения
   владельца эти действия не выполнять.
2. Проверить `GET https://rockplatform.win/health/ready` → HTTP 200 `ok`, отсутствие ошибок
   миграции/старта в логах, прежние endpoints (health, search, личный кабинет, HA-мост)
   продолжают работать, а старый v1-компонент HA остаётся подключённым.

### (в) Синхронизация HA-компонента на `alex-center`

1. Скопировать **весь каталог** `home_assistant/custom_components/rockserver_bridge/` (без
   `__pycache__` и локальных артефактов): обязательные файлы — `__init__.py`, `config_flow.py`,
   `manifest.json`, `strings.json`, `normalization.py`, а также новые модули `media.py`,
   `protocol.py`, `ffmpeg.py`, `recording_base.py`, `passthrough.py`, `transcode.py`,
   `recordings.py`, `session.py`, `connection.py`, `commit_observer.py` — в
   `/var/lib/homeassistant/custom_components/rockserver_bridge/` на `alex-center` (на практике:
   `scp` в `/tmp/...`, затем `docker cp` в контейнер `homeassistant:/config/custom_components/rockserver_bridge/`
   либо в bind-mount каталог; не использовать секреты/токены).
2. Сверить SHA-256 скопированных файлов и `manifest.json` (`version: 0.2.0`), убедиться, что
   старые/временные `.pyc` не мешают импорту.
3. Перезапустить контейнер `homeassistant` (по решению владельца; в рамках этой задачи рестарт
   не выполнялся, живой контейнер не перезапускался).
4. Порядок отката/совместимости: старый v1-компонент можно оставить с новым сервером; новый
   v2-компонент нельзя ставить на старый сервер.

### (г) Настройка и проверка в кабинете

1. В настройках интеграции HA (Configure/Options) проверить/задать `media_root` — выделенный
   абсолютный каталог, по умолчанию `/media/rockserver` (запрещены широкие корни `/`, `/media`,
   `/config`, `/home`, `/root`, `/etc`, `/usr`, `/var`, `/tmp` и другие системные корни; для
   запрещённого корня показывается подсказка про отдельную подпапку) и при необходимости
   `ffmpeg_path` (по умолчанию `ffmpeg`). Для legacy YAML те же ключи в `configuration.yaml`.
2. Открыть карточку Home Assistant в кабинете, обновить показания: переключатель «Сохранять
   треки» выключен по умолчанию; проверить отображение enabled/disabled, `bridge_online`,
   `capabilities` (`passthrough`, `ogg_transcode`), `ready`, всех `reason`
   (`store_unavailable`, `integration_not_connected`, `disabled`, `bridge_offline`,
   `capability_missing`), сохранение/ошибку без серверных деталей.
3. Включить «Сохранять треки» (PUT с CSRF/cookie), убедиться в отсутствии ошибок push/кабинета;
   при выключенном HA настройка сохраняется и применится при следующем подключении.

### (д) Живая проверка

1. **MP3 и AAC-станции:** прослушать станции с MP3 и AAC-ADTS потоками (не короткие джинглы,
   >20 с); убедиться, что после смены заголовка/следующей композиции в `/media/rockserver/...`
   появляются полные `.mp3`/`.aac` без потерь (исходный битрейт), видны в HA Media Browser и
   воспроизводятся средствами HA. Отдельно проверить сырой `.aac` в браузере/HA — известный
   риск (воспроизведение `.aac` в Media Browser не проверялось).
2. **OGG/Opus-станция:** при доступном рабочем `ffmpeg` в HA и capability `ogg_transcode`
   прослушать OGG Vorbis/Opus; дождаться `.mp3` (MP3 192 kbps CBR 44.1 кГц stereo) в
   `/media/rockserver/...` и проверить воспроизведение. Без ffmpeg/с capability false поток
   OGG/Opus должен пропускаться с причиной (`transcoder_unavailable`), аудио слушателя не
   страдает.
3. **Повтор/смена заголовка/остановка:** убедиться, что повтор того же `StreamTitle` не режет
   трек; смена заголовка финализирует предыдущий; остановка/обрыв/ошибка посреди трека удаляет
   `.part`, ffmpeg убивается (нет осиротевших процессов), строка `track_recordings` не
   появляется; первый трек после старта не пишется (старт со следующего заголовка).
4. **Короткий трек <20 с:** не создаёт файл/строку (discard по порогу 20 с).
5. **Выключенная настройка/оффлайн HA:** при выключенном переключателе запись не стартует; при
   оффлайне/разрыве HA активный трек отменяется/чистится, новое прослушивание не пишется, аудио
   слушателя не прерывается.
6. **Кабинет:** вкладка «Записи» показывает завершённые записи владельца, пагинацию/фильтры
   (фильтр по станции в UI MVP отсутствует, API поддерживает `station_id`), форматы
   `MP3`/`AAC`/`MP3 (из OGG)`/`MP3 (из Opus)`, loading/empty/error/retry; в карточке HA статус
   записи соответствует реальности. Воспроизведение — только в HA Media Browser, без preview/
   download в кабинете.
7. **Совместимость:** до синхронизации HA проверить, что старый v1-компонент продолжает
   работать с новым сервером (без записи); после синхронизации — что v2 hello/welcome,
   heartbeat и сенсоры/погода/прогноз работают. Live-проверка реальных станций и живого
   transcoding в HA-контейнере 8.1.2 в рамках разработки не выполнялась.

### (е) Откат

1. **Сначала HA:** вернуть предыдущую версию `rockserver_bridge` (старый v1-компонент) в
   `/var/lib/homeassistant/custom_components/rockserver_bridge/` и перезапустить контейнер
   `homeassistant`. Новый сервер совместим со старым v1-компонентом (запись просто не
   используется). Не откатывать сервер раньше HA: новый v2-компонент со старым сервером
   несовместим.
2. **Затем при необходимости сервер:** вернуть предыдущий проверенный образ/коммит через
   штатный OPS-001-D откат по решению владельца (учесть, что миграция `0033` уже могла
   применить изменение схемы; откат образа без отката БД безопасен для старого кода, но
   удаление таблицы/колонки выполнять только по отдельному решению владельца после бэкапа).
3. **Данные:** строки `track_recordings` и файлы в `/media/rockserver` не удаляются
   автоматически; владелец управляет файлами/строками вручную (автоудаления по возрасту/квоте
   нет). Повторное включение/выключение настройки не удаляет уже завершённые записи.
4. После отката проверить `health/ready`, подключение старого v1-моста (sensors/weather/
   forecast), отсутствие ошибок/зависших ffmpeg и `.part` в `media_root`.

### (ж) Известные ограничения и риски

- Не деплоить без проверенного бэкапа БД; миграция `0033` и необратимые операции с данными —
  только после бэкапа и по решению владельца.
- Commit файла в HA требует поддержки hard-link (`os.link`); на ФС без hard-link возвращается
  явная ошибка `commit_failed`, файл не публикуется. Существующий финальный файл не
  перезаписывается (`target_exists`).
- `ffmpeg` в HA не гарантирован во всех установках; проверено на хосте 8.0.1 и read-only пробе
  живого HA 8.1.2, но не в живом прогоне компонента 8.1.2. Нет ffmpeg → `ogg_transcode`
  отсутствует, OGG/Opus пропускается.
- CLI `ha_bridge_admin rotate/revoke` в отдельном процессе закрывает старый сокет на следующем
  heartbeat/ingest (окно до ~30 с); старт записи защищён `start_recording_verified`. Браузерные
  provision/selection/revoke закрывают сокет сразу.
- Opus TOC code 2/3 явно отправляют discard (`UnsupportedOpusPacket`); HE-AAC и сырой `.aac`
  playback не проверены; реальные станции/живое воспроизведение в production не проверялись.
- Веб-кабинет: React-хук/компоненты и адаптив шести вкладок проверены статически/чистыми
  контроллерами (DOM/браузерного test runner в репозитории нет).
- Живой HA-контейнер не перезапускался и не обновлялся; production не задеплоен; никакие
  секреты/токены/ключи не должны попадать в чек-лист, логи или документацию.

## Решение по аудио

Статус: спайк Шага 1 и фокусный спайк OGG/Opus выполнены на `alex-center` (2026-12-25).
Код, `Cargo.toml`/`Cargo.lock`, `Dockerfile`, тесты, production и HA не менялись; черновые
проекты и замеры лежат только в `/tmp/spike` на `alex-center`. Ниже — измеренные факты и
**принятые владельцем решения**: основной путь **D** (MP3 и AAC-ADTS без перекодирования),
стартовые артефакты D приняты, **OGG/Opus — через ffmpeg в HA** (схема O3, подраздел
«OGG/Opus через HA-транскод: проверка»), HLS/m3u8 и неизвестные/битые потоки пропускаются.
Шаги 2–9 обновлены под это решение (см. «Контракты» и «План работ по шагам» выше).

### Решения владельца (принято 2026-12-25)

- **Основной путь — D (без перекодирования):** MP3 и AAC-ADTS сохраняются как есть (`.mp3`,
  `.aac`); сервер режет исходные сжатые кадры MP3 / AAC-ADTS по границам ICY и отдаёт в HA
  готовый поток байтов; перекодирование/ffmpeg/LAME для них не используются.
- **Стартовые артефакты D приняты:** MP3 bit-reservoir (~40–65 мс) и ослабление первого кадра
  AAC (~23 мс) приемлемы; AAC-ADTS остаётся `.aac` (`audio/aac`), перепаковка в M4A не
  требуется.
- **OGG Vorbis и Opus поддерживаются**, но перекодируются **на хосте HA** официальным ffmpeg
  (на `alex-center` 8.1.2), а не на RockServer; при отсутствии рабочего ffmpeg/капабилити
  запись такого потока пропускается/удаляется без влияния на аудио слушателя. Выбранная схема —
  **O3** (сервер отдаёт валидный самостоятельный Ogg на трек с packet-границами, HA-бридж
  запускает per-track ffmpeg → MP3 192 kbps CBR 44.1 kHz stereo).
- **HLS/m3u8 и неизвестные/битые потоки** в v1 пропускаются (запись не создаётся, аудио
  слушателя не страдает).

Почему D:
- по ресурсам в 100–300 раз дешевле перекодирования: <0.01 % одного ядра и единицы МБ RSS на
  поток против ~2 % ядра и 40–59 МБ RSS у ffmpeg (A/C) и ~1.8 % / 5.3 МБ у Rust-крейтов (B);
- нулевой прирост runtime-образа/бинарника, чистые Apache-2.0-лицензии (парсер кадров — свой
  код на Rust, без новых зависимостей);
- трафик RockServer → HA равен битрейту станции (у большинства станций 128 kbps = 16 КБ/с,
  меньше 192 kbps = 24 КБ/с у A/B/C), файлы меньше и без потерь качества;
- не декодирует недоверенный поток в ffmpeg ни на сервере, ни в HA (нет поверхностей атаки
  декодеров и тяжёлых процессов);
- проверено на синтетике с настоящей вставкой ICY: извлечение без ICY, границы по кадрам,
  старт с середины потока/кадра, MP3 CBR/VBR и AAC-ADTS 44.1/48 кГц декодируются `ffmpeg`/
  `ffprobe` без ошибок и предупреждений (кроме штатного «Estimating duration from bitrate»).

Ограничения D, которые нужно принять или отклонить осознанно:
- **MP3: артефакт старта из-за bit reservoir.** Срез по границе кадра оставляет первый кадр
  без предыдущих данных резервуара: на 128 kbps (LAME 3.101, mdb≈494) кадр 0 — тишина (RMS 0
  против 1933), кадр 1 — искажён (RMS 303 против 1933), кадр 2 — частично (1931 против 2033),
  с кадра 3 — точное совпадение; это ~2.5 кадра ≈ 65 мс. На 192 kbps — кадр 0 тишина,
  кадр 1 неполный, ~1.5–2 кадра ≈ 40–50 мс. VBR ведёт себя так же; `ffmpeg` при этом не пишет
  ошибок. Свежий per-track декод+перекод (A/B/C) **тоже** даёт этот артефакт (проверено: у A/C/B
  на срезе MP3 первые 2 кадра выхода тишина, третий неполный), плюс задержку LAME; убрать его
  можно только непрерывным декодированием всей сессии с нарезкой PCM (усложняет A/B/C) — D
  этого не может, но и не хуже наивного A/B/C.
- **AAC-ADTS: первый кадр после среза ослаблен** (~63–84 % RMS от установившегося: 1846–2330
  против 2869–2908), без тишины и ошибок; ~23 мс (1024 сэмпла). Следующие кадры точные.
- **Граница композиции квантуется по кадру кодека**: ≤26.1 мс для MP3 44.1 кГц, 23.2 мс для
  AAC 44.1 кГц, 21.3 мс для AAC 48 кГц (плюс штатная задержка ICY-метаданных metaint).
- **OGG Vorbis/Opus в D без перекодирования не поддерживаются** (189 станций, 1.1 % каталога):
  по решению владельца они идут через **HA-транскод (O3)** — серверный Ogg-парсер/перепаковщик
  без кодека + ffmpeg в HA (см. отдельный подраздел ниже). Page-level вариант (кэш заголовков +
  исходные страницы) проще, но даёт ошибку границ до ~0.7 с на синтетике и/или невалидную
  continuity sequence.
- **AAC-ADTS сохраняется как `.aac` (`audio/aac`)** — владелец принял этот вариант; `ffprobe`/
  `ffmpeg` валидны, воспроизведение сырого ADTS в HA Media Browser/браузерах не проверено (MP3 —
  стандартно). Перепаковка ADTS→M4A не требуется. AAC+ (HE-AAC) структурно режется так же
  (ADTS), но реальный HE-AAC поток не сгенерирован (нативный `-profile:a aac_he` в ffmpeg
  отвечает «Profile not supported!»), поведение плееров с HE-AAC не проверено.
- **Неподдерживаемые/неизвестные потоки** (HLS/m3u8, FLV/MP4/FLAC/LATM, битые кадры)
  определяются сниффером и пропускаются: запись не создаётся, `discard`, аудио слушателя идёт
  как обычно. Наивный скан 0xFFF по OGG даёт ложные «AAC-кадры» (38 шт. в тесте), поэтому
  сниффер обязан распознавать `OggS`/чужие форматы и требовать цепочку валидных кадров.

Альтернативы A/B/C не выбраны (остаются как справка для сравнения): A — ffmpeg на сервере
(GPLv2+ в образе, +175 МБ compressed/+451 МБ unpacked), C — ffmpeg в HA (зависимость от
окружения HA и сложнее протокол/бридж), B — Rust-крейты (LGPL LAME при статической линковке,
нужен C-компилятор в builder, Opus не в прототипе). Для OGG/Opus выбран гибрид: парсинг и
перепаковка Ogg на сервере, ffmpeg — только в HA (как C, но без непрерывного декода).

### Сводная таблица (измерено на `alex-center`, 2026-12-25)

| Критерий | A: ffmpeg на RockServer (Debian 5.1.9) | B: Rust (symphonia 0.5.5 + mp3lame-encoder 0.3.0) | C: ffmpeg в HA (8.1.2) | D: без перекодирования |
|---|---|---|---|---|
| Где декод/энкод | сервер, процесс ffmpeg на трек | сервер, в процессе (нужен blocking pool) | HA, процесс ffmpeg на трек | нигде |
| Поддержка входа (проверено) | MP3, AAC-ADTS, OGG Vorbis, Opus | MP3, AAC-ADTS, OGG Vorbis; Opus нет в 0.5 (нужен symphonia 0.6.1 + symphonia-opus, не проверено) | MP3, AAC-ADTS, OGG Vorbis, Opus | MP3 CBR/VBR, AAC-ADTS 44.1/48; OGG/Opus — через HA-транскод (O3) |
| CPU на 1 поток | 1.65–2.23 % ядра (MP3/AAC/OGG/Opus), 60 с аудио | 1.23–1.97 % (MP3/AAC/OGG); 48k AAC с rubato 3.7 % (прототип) | 2.02–2.82 % ядра | ~0.006 % (1.7 мс на 30 с MP3, 3.4 мс на 60 с AAC) |
| RSS на 1 поток | 57–59 МБ (Debian), 56 МБ (host), 40–41 МБ в HA-образе для C | 5.3–5.7 МБ (44.1k); 82 МБ — артефакт прототипа при 48k буферизации всего PCM | 40–41 МБ (в контейнере HA) | процесс 3.1–4.0 МБ в спайке; буферы кадров на поток ≤ ~8 КБ |
| Оценка 10 потоков (16 vCPU, 43 GiB) | ~0.21–0.28 ядра (1.3–1.8 % хоста), ~570–590 МБ RSS | ~0.12–0.20 ядра (0.7–1.2 % хоста), ~53–60 МБ RSS (44.1k) | сервер ~0; HA-хост ~0.20–0.28 ядра, ~400 МБ RSS в HA | <0.001 ядра, память — только bounded очереди релея |
| Трафик RockServer → HA | всегда 192 kbps (24 КБ/с) | всегда 192 kbps (24 КБ/с) | исходный поток станции (128k=16 КБ/с, 320k=40 КБ/с) | исходный поток станции (как C) |
| Размер файла/качество | 192 kbps CBR, 1.441 МБ/мин, перекод с потерей | 192 kbps CBR, 1.440 МБ/мин, перекод | 192 kbps CBR, 1.441 МБ/мин, перекод | битрейт станции (128k=0.96 МБ/мин), без потерь качества |
| Латентность старта/финиша | 75–133 мс unpaced; 1.29 с paced без флагов → 0.26 с с `-probesize 32 -analyzeduration 0`; flush ~119 мс; kill ~9 мс | 4–5 мс до первого выхода (файл); стриминговый вход не замерен | как A (HA: 1.29 с → 0.26 с; unpaced 74–98 мс); kill/flush как A | первый байт через ≤1 кадр (~26 мс), финиш/дискард мгновенно |
| Размер runtime-образа/бинарника | +174.6 МБ compressed (28.2→202.8 МБ), слой 472 МБ, unpacked `/usr` +451 МБ | бинарник +3.55 МБ (прототип 3.55–3.57 МБ); runtime-образ без новых пакетов; builder: gcc уже есть | 0 для RockServer (ffmpeg уже в образе HA 3.44 ГБ) | 0; бинарник спайка 380 КБ, новых крейтов не требуется |
| Сборка/окружение | apt-пакет ffmpeg (`7:5.1.9-0+deb12u1` в bookworm) | собирается в `rust:1.100.0-bookworm` (gcc 12.2), 24 с cold; runtime `debian:bookworm-slim` без пакетов (ldd: libc/libm/libgcc_s) | нужен ffmpeg в HA пользователя (на `alex-center` 8.1.2, root, `/usr/bin/ffmpeg`, ffprobe есть); в других установках HA не гарантирован | ничего |
| Лицензии | Debian ffmpeg — GPLv2+ (отдельный процесс, не линкуется, но образ его распространяет; нужен учёт GPL-обязательств) | symphonia MPL-2.0, rubato MIT, mp3lame-encoder/mp3lame-sys LGPL-3.0 + LAME LGPL-2.0 (стат. линковка → LGPL-обязательства по relink/source) | ffmpeg уже в образе HA (GPLv2+), Apache-2.0 сервер не затронут | чисто Apache-2.0, без новых зависимостей |
| Сложность | ffmpeg-процесс + сниффер/выравнивание AAC/MP3, кэш OGG-заголовков, lifecycle; бридж пишет готовый MP3 | декодер/ресемплер/энкодер в процессе, blocking pool, те же выравнивания; новые крейты и лицензии | сниффер/выравнивание/кэш заголовков на сервере + raw-чанки в протоколе + ffmpeg в Python-бридже HA (subprocess, kill, drain stderr, cleanup) | свой парсер MP3/ADTS + Ogg/Vorbis/Opus парсер и packet-перепаковка на сервере (без декода) + raw-чанки/Ogg в протоколе; бридж пишет `.part`/sha256/commit/discard, для OGG запускает ffmpeg |
| Тестируемость | offline-тесты с fake-процессом/синтетикой; реальный ffmpeg в integration | unit-тесты с синтетикой; полный детерминизм (FFI LAME) | server-тесты с fake-бриджем; bridge-тесты с fake/реальным ffmpeg (на CI может отсутствовать) | детерминированные offline unit-тесты парсера; `ffmpeg`/`ffprobe` только как внешняя валидация |

Все CLI-флаги/подписи размеров: `docker image inspect` base `debian:bookworm-slim@sha256:8820…` =
28 239 780 Б, `spike-ffmpeg:bookworm` = 202 812 559 Б; `docker history` слой установки ffmpeg =
472 МБ; `du -sk /usr` 76 872 → 528 236 КБ. Пакет ffmpeg в bookworm — `7:5.1.9-0+deb12u1`,
`--enable-gpl --enable-libmp3lame --enable-libvorbis --enable-libopus`, encoders `libmp3lame`,
`aac`, `libvorbis`, `libopus`; decoders `mp3`, `aac`, `vorbis`, `opus`.

### Вариант A: ffmpeg на RockServer (измерено)

Команда получения MP3 192 kbps CBR 44.1 kHz stereo без тегов/ICY:
`ffmpeg -nostdin -hide_banner -loglevel error -y -i pipe:0 -map_metadata -1 -vn -ac 2 -ar 44100
-c:a libmp3lame -b:a 192k -write_xing 0 -id3v2_version 0 -write_id3v1 0 -f mp3 pipe:1`.

- Выход проверен на 60-секундных синтетических потоках MP3 128/320/64-mono, AAC 44.1/48,
  OGG Vorbis, Opus: 2298–2299 кадров, все кадры 192000 бит/с, 44.1 кГц, 2 канала (joint stereo),
  размеры кадров только {626, 627} Б, суммарно 1 441 332 Б (1 440 705 Б для OGG/Opus), 60.03–
  60.06 с по кадрам. Без флагов `-write_xing 0 -id3v2_version 0 -write_id3v1 0` muxer
  добавляет ID3v2 (`ID3 … Lavf`) и Xing/Info/LAME-кадр — флаги обязательны. ID3/Xing/Info в
  начале нет; строка `LAME` внутри аудиоданных — версия LAME в ancillary/данных (LAME 3.101
  svn), не тег. `-joint_stereo 0` доступен, если нужен явный plain stereo вместо joint stereo.
  Вывод Debian 5.1.9 и HA 8.1.2 побитово совпал; host 8.0.1 (LAME 3.101 svn) отличается
  байтами аудио при той же структуре/размере.
- Ресинк/старт: MP3 с середины кадра/потока декодируется без ошибок, но из-за отсутствующего
  bit reservoir первые ~2 кадра входа дают тишину/искажение (на выходе A срез 128k: первые 4
  кадра RMS 0, 0, 356, 1886 против 1979 в середине — это входной резервуар + задержка LAME).
  AAC-ADTS с произвольного байта: `ffmpeg` пишет ошибки `channel element … is not allocated` /
  `Error submitting packet`, теряет ~0.5 с (450 кадров = 11.76 с против 470 кадров = 12.28 с на
  выровненном сегменте); с выравниванием по границе ADTS — без ошибок, 12.278 с,
  но первый кадр входа/выхода ослаблен (LAME priming: RMS первого кадра 28 против 2804).
  OGG/Opus с середины без заголовков: `Invalid data found` (rc 183), файла нет. Если перед
  сегментом подложить кэшированные заголовочные страницы Ogg (Vorbis 4306 Б, Opus 136 Б) и
  начать с границы страницы — декодирует без ошибок (57.99 с Vorbis / 58.04 с Opus, 2220/2222
  кадра), но страница ~1 с, т.е. потеря/сдвиг до ~1 с на границе трека; для посессионного
  декода нужен непрерывный процесс с начала прослушивания.
- Ошибки/обрыв: мусор/неизвестный формат — rc 183, 0 байт выхода, ошибка `Invalid data found`,
  ~0.10 с, без зависания. Если подать сырой поток с ICY-блоками напрямую — `ffmpeg` пишет
  `Header missing`/`Error submitting packet` и теряет ~0.45 с; ICY обязан вырезать relay (tap
  получает чистые чанки). SIGKILL посреди потока: rc -9, ожидание 8.9 мс, файл заканчивается
  целым кадром в тесте, но `.part` всё равно удаляется по discard. Штатный flush после
  закрытия stdin (10 с буферизованных данных) — 119 мс.
- Латентность: первый байт выхода 75–80 мс (host 8.0.1), 129–134 мс (bookworm 5.1.9 контейнер),
  74–98 мс (HA 8.1.2) при быстрой подаче; при подаче 4-КБ чанками в темпе реального времени
  без флагов — 1.29 с (ожидание probe), с `-probesize 32 -analyzeduration 0` — 0.26 с (host
  1.2869→0.2594 с, HA 1.2904→0.2604 с), `-f mp3` с теми же флагами — 0.259 с.
- CPU/RSS (60 с аудио, без `-re`, реальное время = CPU/60): bookworm 5.1.9 — MP3 2.14 %,
  AAC 2.15 %, OGG 1.65 %, Opus 2.23 % одного ядра; RSS 57.4–59.0 МБ. Host 8.0.1 — 1.62–2.30 %,
  RSS 56.2–57.6 МБ. Все потоки 192k на выходе.

### Вариант B: Rust-крейты на RockServer (измерено)

Прототип `/tmp/spike/rustproto`: `symphonia 0.5.5` (MP3/AAC/Vorbis/OGG, MPL-2.0),
`mp3lame-encoder 0.3.0` (`mp3lame-sys 0.2.1`, статически собирает LAME C-исходники через `cc`,
LGPL-3.0/LGPL-2.0), `rubato 0.16.2` (MIT). Настройки LAME: 2 канала, 44100 Гц,
`Bitrate::Kbps192`, `Mode::Stereo`, `VbrMode::Off`, `with_to_write_vbr_tag(false)`
(по умолчанию true — иначе будет VBR/Xing-тег), без ID3.
- Сборка проверена на `alex-center` и внутри реального builder-образа
  `rust:1.100.0-bookworm@sha256:ade39a71…`: gcc/cc 12.2.0 присутствует, сборка release 24 с
  (с загрузкой/сборкой зависимостей), бинарник 3 553 640 Б (host 3 571 648 Б). В
  `debian:bookworm-slim@sha256:8820…` бинарник запускается без установки пакетов:
  `ldd` — только `libgcc_s.so.1`, `libm.so.6`, `libc.so.6`.
- Выход: MP3 2297 кадров (60.003 с), 1 440 078 Б, все кадры 192000 бит/с, 44.1 кГц, 2 канала
  (mode stereo), {626, 627} Б, без ID3/Xing/Info; 48k AAC 60 с с ресемплингом rubato → 2297
  кадров/60.003 с, 192 kbps; mono 64k апмикшен в stereo.
- Кодеки: MP3 — полный файл и произвольный срез с середины кадра работают (12.46 с на срезе
  200 КБ), но, как у A, первые кадры выхода тишина/искажение из-за входного резервуара
  (RMS первых 4 кадров 0, 0, 362, 1894 против 1947). AAC-ADTS — произвольный срез с середины
  кадра падает на probe (`end of stream`), выровненный по границе ADTS — работает
  (12.225 с), первый кадр выхода RMS 28 против 2765 (LAME priming/overlap). OGG Vorbis — полный
  файл работает (0.74 с CPU пользователя), срез без заголовков — `PROBE_ERROR`, с кэшированными
  заголовками + страницами — работает (57.94 с). Opus — `DECODER_ERROR: unsupported codec`
  (symphonia 0.5 не поддерживает; отдельный крейт `symphonia-opus 0.1.3` + symphonia 0.6.1 —
  MPL-2.0, чистый Rust, но в спайке не проверялся). Мусор — `PROBE_ERROR` за ~3 мс.
- CPU/RSS (60 с, `/usr/bin/time -v` и rusage): MP3 1.06 с user = 1.77 % ядра, RSS 5 252 КБ;
  AAC 1.17 с = 1.95 %, RSS 5 736 КБ; OGG 0.74 с = 1.23 %, RSS 5 652 КБ; 48k AAC с rubato
  2.14 с user + 0.09 sys = 3.7 % ядра, RSS 82 088 КБ — это артефакт спайка (прототип копит
  весь PCM для ресемплера; потоковый ресемплер в проде нужен, тогда RSS ~5–15 МБ — оценка).
  Первый байт выхода 4–5 мс после старта (файл целиком в памяти; реальный стриминг добавит
  ожидание первых пакетов). Бинарник +3.6 МБ к образу, новых runtime-пакетов нет; C-компилятор
  нужен только builder-образу (в `rust:1.100.0-bookworm` уже есть).
- Лицензии: symphonia MPL-2.0 (файловый copyleft, уведомления/исходники MPL-файлов),
  rubato MIT, mp3lame-encoder/mp3lame-sys LGPL-3.0, LAME `COPYING` — LGPL-2.0; статическая
  линковка LGPL в Apache-2.0 бинарник накладывает обязанности по предоставлению объектных
  файлов/возможности перелинковки и уведомлениям — требуется юридическая оценка владельца;
  альтернатива — динамическая линковка `libmp3lame` (пакет runtime + dev в builder).

### Вариант C: кодирование MP3 в Home Assistant (измерено)

- HA на `alex-center`: контейнер `homeassistant`, образ `ghcr.io/home-assistant/home-assistant:stable`,
  uid=0(root), `/usr/bin/ffmpeg` 8.1.2 (Alpine, gcc 15.2.0, `--enable-gpl --enable-libmp3lame
  --enable-libopus --enable-libvorbis …`), `/usr/bin/ffprobe`, Python 3.14.6, `/media` есть
  (root, 5 каталогов), `/media/rockserver` ещё нет; `/tmp` внутри образа доступен для записи.
  Проверки — read-only (`docker exec homeassistant sh -lc "id; ffmpeg -version; ffmpeg -encoders …
  | grep -E 'libmp3lame|aac|vorbis|opus'"`), live HA/`/media` не менялись; замеры — в
  одноразовом контейнере того же образа `docker run --rm --entrypoint python3 ghcr.io/…`.
- Кодек/энкодер/флаги: те же `libmp3lame -b:a 192k -write_xing 0 -id3v2_version 0
  -write_id3v1 0 -f mp3 pipe:1`; вывод на MP3 128 входе побитово совпал с Debian 5.1.9
  (`sha256 c07e5d25…`), параметры кадров идентичны (2299 кадров, 192 kbps, 626/627 Б, no
  ID3/Xing/Info). На входе работают MP3/AAC/OGG(Vorbis)/Opus; OGG с кэшированными заголовками
  с середины — без ошибок; мусор — rc 183, 0 байт, ~0.10 с.
- CPU/RSS внутри HA-образа (60 с аудио): MP3 128 — 2.59 % ядра / RSS 40 384 КБ; MP3 320 — 2.77 % /
  40 552 КБ; MP3 64 mono — 2.02 % / 40 892 КБ; AAC 44.1 — 2.60 % / 40 848 КБ; AAC 48 — 2.82 % /
  40 784 КБ; OGG — 2.09 % / 40 736 КБ; Opus — 2.66 % / 39 740 КБ. На 16-vCPU хосте 1 поток —
  ~0.16 % CPU хоста и ~40 МБ в контейнере HA; 4 потока — ~0.16 ядра (10 % одного ядра) и ~160 МБ.
  Сервер при этом не тратит CPU/RSS на аудио (только bounded-копия чистых чанков и событий
  границ), но трафик до HA — исходный битрейт станции (как у D), а на HA добавляется 192 kbps
  запись в `/media`.
- Бридж: `rockserver_bridge` — Python custom component в HA (root, Python 3.14.6), может
  запускать ffmpeg через executor/`asyncio.create_subprocess_exec` (проверено, что процесс
  ffmpeg из Python в образе работает); нужен fixed args (без shell), drain stderr (не логируя
  содержимое потока/заголовки), kill при discard/таймауте, удаление `.part`, проверка
  версии/наличия ffmpeg в capability/status; `/media` доступен root. Риски: ffmpeg есть не во
  всех вариантах установки HA (официальный контейнер/OS — есть, Core venv/слабые ARM-хосты —
  не гарантировано), версии/сборки ffmpeg могут отличаться (проверена только 8.1.2 на
  `alex-center`), загрузка слабого HA-хоста и парсинг недоверенного потока ffmpeg внутри
  root-контейнера HA.
- Протокол/сложность: сервер отдаёт в HA исходные очищенные от ICY чанки и события границ;
  для per-track процесса бридж/сервер должны согласовать кодек, выравнивание кадров (AAC с
  произвольного байта сыпет ошибками, MP3 ~2 кадра тишины из-за резервуара), кэшированные
  OGG-заголовки; либо бридж держит непрерывный decode-процесс на сессию. Лицензия RockServer не
  меняется (GPL-ffmpeg уже в образе HA пользователя; сервер его не распространяет).

### Вариант D: без перекодирования (измерено)

Алгоритм:
- Relay уже отделяет чистые аудио-чанки от ICY-блоков (`pump` в `src/http/relay.rs`,
  `src/http/relay/icy.rs`); tap получает только чистые байты и позиции смены `StreamTitle`.
- На границе смены заголовка: текущий файл закрывается на последнем полном кадре, начавшемся
  до границы; новый начинается с первого полного кадра, начавшегося на/после границы. Кадры
  не пересекаются и не теряются; смещение границы — ≤ одного кадра кодека. Первый наблюдаемый
  заголовок после включения/старта задаёт базовую границу; сохраняемый трек начинается со
  следующего перехода `StreamTitle` (недописанный старт не пишется); повтор того же
  `raw_title` не режет; нет ICY/пустого заголовка — записи нет. ICY-блоки и мусор до
  синхронизации в файл не попадают.
- Парсер MP3: валидный sync (11 бит), check MPEG1/2/2.5 + Layer I/II/III, bitrate/sample-rate
  индексы, длина кадра (`144*br/sr+pad`, для MPEG2/2.5 — `72*…`, Layer I — `12*…*4`), spf
  (1152/576/384), поддержка переменного размера кадров VBR. При старте с середины потока —
  скан до цепочки валидных кадров; проверка `main_data_begin` не требуется для нарезки.
- Парсер AAC-ADTS: sync 12 бит + layer=0, frame_length 13 бит, валидация длины/цепочки,
  1024 сэмпла на кадр (sample rate из заголовка). Выравнивание по границе кадра обязательно
  (иначе AAC-декодер сыпет ошибками и теряет ~0.5 с). Длительность = сумма spf/1024 по кадрам
  / sample_rate; размер = число байт кадров.
- Сниффер: MP3 vs ADTS vs `OggS`/HLS/прочее; неизвестное/неподдерживаемое → запись не
  стартует/`discard`, аудио слушателя не блокируется. Буфер на поток — только неполный кадр
  (≤ максимум кадра MP3 ~1441 Б / ADTS ≤8191 Б) + bounded очередь; диск RockServer не
  используется.
- Протокол HA и storage_mode поля: зафиксированы в разделе «Контракты → Протокол HA bridge v2»
  (итоговые `storage_mode`, `source_codec`, `output_format`, `mime`, `bitrate_bps`,
  `relative_path`, `expected_*`/`ready`/`commit`/`discard`); для D binary-кадры несут исходные
  сжатые кадры MP3/AAC, бридж для passthrough не запускает ffmpeg, только пишет `.part`,
  считает sha256/размер, commit/discard/cleanup.
- Производительность (Rust-прототип `/tmp/spike/rsdcut`, без зависимостей): бинарник 379 968 Б;
  разбор + копирование 30 с MP3 (1150 кадров, 480 653 Б) — 1.7 мс (≈0.006 % ядра),
  `/usr/bin/time -v` RSS 3 112 КБ; 60 с AAC (2585 кадров, 979 629 Б) — 3.4 мс (≈0.006 %),
  RSS 4 040 КБ; старт с середины: MP3 offset 12345 → 1120 валидных кадров/29.26 с, AAC
  offset 12345 → 2550 кадров/59.34 с; мусор → ошибка за 16 мс без выхода. Латентность — первый
  кадр (≤26 мс), финиш/дискорд — сразу; трафик/размер файла — битрейт станции (128k → 16 КБ/с,
  0.96 МБ/мин; 192k → 24 КБ/с, 1.44 МБ/мин; 320k → 40 КБ/с, 2.40 МБ/мин).
- Проверка ICY-нарезки (`scripts/d_icy_cut.py`, metaint 8192, 3 трека): `clean == audio`,
  `StreamTitle` в выходах отсутствует; MP3 128k — 353/353/424 кадра, 147 539/147 540/177 215 Б,
  `ffprobe` 9.221/9.221/11.076 с, 128000 бит/с, 44.1 кГц stereo; MP3 192k — 392/405/339
  кадров, 245 760/253 910/212 532 Б, 10.240/10.580/8.856 с; VBR (LAME -q:a 4) — 565/555
  кадров, `ffprobe` 79.7/79.7 kbps, декод rc=0; AAC 44.1 — 778/799/984 кадра,
  294 883/303 038/373 256 Б, 17.973/18.575/22.842 с, ~130–131 kbps, `ffmpeg -f null` rc=0;
  AAC 48 — 846/867/1076 кадров, 48 кГц, ~131 kbps. Ошибок декодирования нет.
- Bit reservoir/первый кадр: см. «Решения владельца» — MP3 128k: кадры 0–2
  (0/303/1931 RMS против 1933/2033), с кадра 3 точно; MP3 192k: кадр 0 тишина, кадр 1
  неполный; VBR так же (RMS 0, 0, 305–339, затем 1942–1968); AAC 44.1/48: первый кадр
  1846–2404 против 2869–2908, далее точно. `ffmpeg` ошибок/предупреждений (кроме оценки
  длительности по битрейту) не выдаёт.
- OGG/Opus: в D не перекодируются и идут через HA-транскод (O3, см. подраздел «OGG/Opus через
  HA-транскод: проверка»). Page-level «заголовки + страницы» в `ffmpeg` декодируется, но даёт
  ошибку границ до ~0.7 с и/или невалидную sequence continuity; packet-level перепаковка
  валидна и даёт ~packet-точность.
- Каталог (`release/mobile-catalog/rockmobile-extended-2026.08.2-mobile.1.sqlite`, 16 825
  станций, только агрегаты): объявленный кодек — MP3 11 589 (68.9 %; `MP3` 11 554 + `mp3` 35),
  AAC 2 178 (12.9 %), AAC+ 2 601 (15.5 %), OGG 189 (1.1 %), UNKNOWN 247 (1.5 %), прочее
  `AAC,H.264`/`FLV`/`MP4`/`FLAC` 21 (0.1 %). Итого MP3+AAC/AAC+ ≈ 97.3 %, MP3+AAC ≈ 81.8 %.
  URL-расширения: `m3u8` 773 (4.6 %), `mp3` 2733, `aac` 1031, `aacp` 97, `ogg` 65, `pls` 25,
  `m3u` 14; битрейты MP3: 128 kbps 5271, неизвестно 2355, 192 — 1710, 320 — 810, 96 — 419,
  256 — 353. Объявленный кодек может не совпадать с фактическим потоком — решает рантайм-сниффер.
  Решение владельца (2026-12-25): v1 = **MP3 + AAC-ADTS passthrough (`.mp3`/`.aac`)**, **OGG
  Vorbis/Opus через HA-транскод (O3 → `.mp3`)**, HLS/m3u8/unknown/битые пропускаются.

### OGG/Opus через HA-транскод: проверка

Фокусный спайк выполнен на `alex-center` 2026-12-25 на синтетике (`libvorbis` 64/128/192 kbps
44.1/48 кГц, `libopus` 32/64/128 kbps 48 кГц, mono/stereo, непрерывный тон 40–60 с), с
вставкой ICY-блоков каждые `icy-metaint=8192` байт и сменой `StreamTitle` в произвольных
местах (в т.ч. посреди Ogg-страницы и пакета). Реального аудио нет; в `/media` и внутри
контейнера HA файлы не писались (только stdin/stdout). В **живом** контейнере HA (`homeassistant`,
`ghcr.io/home-assistant/home-assistant:stable`) проверены: `/usr/bin/ffmpeg` 8.1.2 (root),
encoders `libmp3lame`, `libvorbis`, `libopus`, `aac`; успешный self-test ffmpeg через
stdin/stdout (1 с PCM-тишины → 25 077 Б MP3, первые байты `fffbb064`); кодирование O3-треков
Vorbis и Opus через `docker exec -i homeassistant /usr/bin/ffmpeg ... pipe:0/pipe:1`; замеры
CPU/RSS/латентности/flush/kill/ошибок — Python-процессом внутри живого контейнера через
stdin/stdout (`docker exec -i homeassistant python3 -c ...`), без записи файлов в контейнер.

#### Выбранная схема: O3 (packet-level Ogg на сервере + per-track ffmpeg в HA)

Сервер **не декодирует и не кодирует аудио**. Он:
1. Валидирует Ogg-страницы: `OggS`, version 0, `header_type` (BOS/EOS/continuation), serial,
   sequence, lacing-таблицу, `granulepos`, **CRC32 Ogg** (полином `0x04c11db7`, init 0,
   checksum-поле обнулено); пересобирает пакеты через lacing/continuation (пакет может
   пересекать страницы); битые/неизвестные страницы и чужой/смешанный serial → discard
   текущего трека (аудио слушателя не страдает).
2. Кэширует **заголовочные пакеты** логического потока с начала сессии (не только страницы):
   Vorbis — identification/comment/setup (3 пакета; из setup парсятся `blocksize_0/1`,
   `mode_count`, `mode_blockflag`; нужен разбор codebook/floor/residue/mapping/mode ради
   синхронизации битового потока), Opus — `OpusHead`/`OpusTags` (2 пакета; `pre_skip`,
   channels). Кэш ограничен (≤ ~64 КБ). Если запись включена посреди сессии и заголовки уже
   прошли — OGG-запись для этой сессии недоступна (MP3/AAC пишутся; для OGG нужен повторный
   заголовок/новый сеанс).
3. Режет по ICY-границе (позиция блока метаданных = смещение в очищенном потоке): пакет
   относится к старому треку, если его **начало** `< boundary`, и к новому, если начало
   `>= boundary` (пересекающий границу пакет завершается в старом треке; его хвост может
   прийти уже после события — новый трек начинается со следующего целого пакета). Точность
   границы — ≤ одного кодека-пакета: Opus ~20 мс (960 сэмплов 48 кГц), Vorbis — длительность
   пакета (в синтетике до 1024 сэмплов ≈23 мс; измерено). Для Vorbis первый пакет трека
   является priming (0 выходных сэмплов), далее каждый пакет даёт
   `(prev_blocksize + cur_blocksize) / 4` сэмплов; для Opus — сумма длительностей кадров из
   TOC-байта (в прототипе поддержаны code 0/1; code 2/3 — см. ограничения).
4. Для каждого трека формирует **валидный самостоятельный Ogg**: свежие header-страницы
   (page0 BOS seq0 granule0 с id/OpusHead; page1 seq1 granule0 с comment+setup/OpusTags),
   затем audio-страницы с последовательными `sequence` (2,3,…), пересчитанным CRC, флагами
   EOS на последней и `granulepos` = накопленные сэмплы трека (для Opus + `pre_skip` из
   `OpusHead`, сам `OpusHead` не переписывается; проверено — переписывание `pre_skip=0` дало
   те же длительность/кадры MP3). Страницы отдаются в бридж по мере накопления пакетов с
   интервалом flush **200–500 мс** (не ждать 1 с; см. латентность ниже), последняя — с EOS.
5. Передаёт в HA-бридж управляющие события и байты Ogg (см. «Протокол и capability»).

Почему не O1/O2:
- **O1 (page-level, кэш заголовков + исходные страницы)** реализуется проще (не нужен разбор
  Vorbis setup/Opus TOC), но граница квантуется по Ogg-странице. В синтетике страницы
  ~1 с (ffmpeg ogg muxer `page_duration=1000000`), ошибка длительности трека относительно
  истинной границы — до **±0.68 с** (таблица ниже). Вариант «как есть» (заголовки + исходные
  страницы с ненулевой sequence/абсолютным granule) `ffmpeg` 8.1.2 принимает и даёт ту же
  длительность, но это **невалидный Ogg** (sequence не непрерывна, EOS отсутствует, granule
  абсолютный); перенумерация sequence/CRC и вычитание базового granule делают Ogg валидным,
  но точность остаётся ~страница (~1 с) и появляется риск continuation-страницы на границе.
  В тестах `ffprobe` на mid-треке Opus показывал 35 с вместо ~17 с при абсолютном granule.
- **O2 (один непрерывный ffmpeg на сессию, HA режет выходной MP3)** отклонён:
  - у ffmpeg нет отображения «входной байт ICY-границы → выходной MP3-кадр»: декодер и
    LAME буферизуют, задержка плавает; разрезание по времени/байтам даёт сдвиг и требует
    доступа к прогрессу/таймстемпам, которых недостаточно для покадровой точности;
  - резка непрерывного MP3 по границе кадра ломает bit reservoir: проверено на MP3 192 kbps,
    полученном HA-ffmpeg из Ogg; разрез на кадре 500 (`main_data_begin=210`): кадр 0 —
    тишина (RMS 0 против 2825), кадр 1 искажён (RMS 2244 против 2837), кадр 2 совпадает;
    ~52 мс артефакта на старте каждого трека;
  - непрерывный процесс кодирует всё время сессии (даже до первого заголовка/без завершённых
    треков), сложнее backpressure/буферизация вывода, ошибка процесса роняет всю сессию, а не
    один трек; заголовки OGG всё равно надо кэшировать с начала сессии.
- Per-track ffmpeg в HA (O3) даёт свежий чистый MP3 на трек, изоляцию ошибок и точные
  границы по пакетам; O1 оставлен как fallback только если решено не разбирать Vorbis setup
  (цена — до ~1 с ошибки границ).

#### Точность границ и валидность (измерено)

Синтетический Ogg-поток с ICY (metaint 8192; смена `StreamTitle` на блоках после указанных
байтовых границ; `clean == audio`, `StreamTitle` в Ogg/MP3 отсутствует). «Истинная» длительность
интервала оценена линейной интерполяцией байт→время между granule-позициями входных страниц;
отклонение O3 включает priming/padding LAME (~26–35 мс) и квантование по пакету (≤23 мс).

| Поток | Трек [байты) | Истинно, с | O3 MP3, с (Δ) | O1 renum/naive MP3, с (Δ) | Сдвиг до 1-го пакета / страницы |
|---|---|---|---|---|---|
| Vorbis 128k 44.1, 60 с (61 стр., 2586 пакетов) | [8192, 40960) | 9.899 | 9.927 (+0.028) | 9.221 (−0.678) | 48 Б / 2993 Б |
| то же | [40960, 90112) | 14.817 | 14.838 (+0.021) | 15.334 (+0.517) | 58 Б / 652 Б |
| то же | [90112, 155648) | 19.742 | 19.749 (+0.007) | 19.435 (−0.307) | 72 Б / 2339 Б |
| Vorbis 64k 44.1, 40 с | [8192, 40960) | 12.086 | 12.095 (+0.009) | 12.278 (+0.192) | 50 Б / 1336 Б |
| Opus 64k 48, 60 с (63 стр., 3001 пакет) | [8192, 122880) | 10.150 | 10.188 (+0.038) | 10.031 (−0.119) | 93 Б / 2083 Б |
| то же | [122880, 303104) | 15.621 | 15.647 (+0.026) | 16.039 (+0.418) | 190 Б / 644 Б |
| то же | [303104, 507904) | 17.752 | 17.763 (+0.011) | 18.024 (+0.272) | 201 Б / 5012 Б |

- Все O3-треки (Vorbis и Opus) при кодировании в **живом HA-контейнере** (8.1.2) и на host
  дали `ffmpeg rc=0`, пустой stderr; `mp3check`: все кадры **192000 бит/с, 44.1 кГц, 2 канала,
  размеры {626, 627} Б, без ID3/Xing/Info**, валидный хвост; `StreamTitle` нет ни в Ogg, ни в
  MP3. Пример: Opus-трек `ffprobe` Ogg 15.6265 с → MP3 15.6473 с (разница ~LAME padding).
- Структура O3 Ogg: страницы проходят проверку CRC, `sequence` = 0..N подряд, первая BOS,
  последняя EOS, `granule` относительный; O1 naive — `sequence` не подряд и нет EOS
  (невалиден), O1 renum — валиден, но длительность с ошибкой до 0.68 с из-за страниц.
- O3 на полных потоках 60 с: Vorbis 128k → 2299 кадров MP3 / 60.056 с; Opus 64k → 2299
  кадров / 60.056 с; ошибок нет.
- Vorbis `setup`-парсер проверен на 5 синтетических Vorbis-потоках (44.1/48 кГц, 64/128/192k,
  mono/stereo): рассчитанные по пакетам сэмплы совпали с `granule` всех промежуточных страниц
  (расхождение только на последней странице исходника — концевое padding-усечение энкодера).
- Opus TOC: во всех сгенерированных потоках (в т.ч. `-vbr on`) пакеты имели code 0; прототип
  считает code 0/1. Для продакшена нужно поддержать code 2/3 (RFC 6716 §3.2) либо явно
  пропускать такие Opus-потоки (discard без влияния на слушателя).

#### Ресурсы, латентность, ошибки (HA-контейнер 8.1.2, живой `homeassistant`)

- CPU/RSS одного потока (60 с аудио, без `-re`, реальное время = CPU/длительность; замер
  внутри живого HA-контейнера): Vorbis 64k 44.1 — **2.19 % ядра / 40.6 МБ**; Vorbis 128k
  44.1 — **2.05 % / 40.6 МБ**; Vorbis 192k 44.1 — **2.50 % / 40.9 МБ**; Vorbis 128k 48 —
  **2.25 % / 40.5 МБ**; Opus 32k 48 — **2.42 % / 40.3 МБ**; Opus 64k 48 — **2.60 % / 40.7 МБ**;
  Opus 128k 48 — **3.05 % / 40.5 МБ**. Первый байт при быстрой подаче — 71–74 мс. Оценка
  10 одновременных OGG/Opus записей: ~0.21–0.31 ядра и ~405–410 МБ RSS в HA-контейнере (на
  16-vCPU хосте ~1.3–1.9 % CPU хоста); сервер при этом не тратит CPU на декод/энкод.
- Серверный Ogg-код: Python-прототип `scripts/ogg_repack.py` — 369 строк (парсер страниц/
  CRC/lacing/пакетов, разбор Vorbis identification+setup, OpusHead+TOC, сборка страниц), плюс
  64 строки тестового драйвера; новых зависимостей/крейтов не требуется (перенос на Rust
  ожидается ~350–500 строк безопасного кода, без кодека). Замер Python-прототипа: ~0.23 с CPU
  на один 60-секундный поток (**≈0.4 % одного ядра**, RSS 18.4 МБ) — верхняя оценка;
  Rust-порт не реализовывался (ожидается заметно меньше, как у D-парсера; не измерено).
- Латентность старта при потоковой подаче (заголовки отправляются сразу, далее страницы по
  мере flush; замер в живом HA-контейнере, paced-подача): интервал страниц **1000 мс** —
  первый байт MP3 через **1.022 с** (Vorbis 128k) / **0.898 с** (Opus 64k); **500 мс** —
  **0.478 / 0.445 с**; **200 мс** — **0.377 / 0.341 с**. Байтовый overhead маленьких страниц:
  Vorbis 128k 9.9 с трек 37 142 → 38 168 Б (+2.8 %), Opus 64k 10.2 с 114 956 → 116 036 Б
  (+0.94 %). Рекомендация: flush-интервал **200–500 мс** (например, 250–500 мс).
- Завершение/обрыв: закрытие stdin ffmpeg → exit **208–317 мс** на треках 10–15 с (таймаут
  finish в бридже должен быть ≥2–3 с); SIGKILL ffmpeg в живом контейнере — ожидание **7.2–
  7.4 мс**, затем удаление `.part`.
- Ошибки входа (живой HA): пустой ввод и мусор — `rc=183`, 0 Б выхода, ~0.07 с, `Invalid data
  found`; **обрезанный** Ogg (половина трека, без EOS) — `ffmpeg rc=0`, пустой stderr, частичный
  MP3 (147 957 Б) — **нельзя полагаться только на rc ffmpeg**; CRC-битая страница — `rc=0`,
  stderr `CRC mismatch!`, MP3 короче на страницу (331 650 против 356 101 Б). Поэтому сервер
  обязан сам проверять CRC/целостность и присылать finish только для полного проверенного
  трека; бридж при disconnect/discard/ошибке/таймауте убивает ffmpeg, удаляет `.part` и не
  коммитит; при ошибке `recording.error` сервер discard’ит трек.

#### Протокол, capability и поведение без ffmpeg

- Итоговые поля `recording.start`/`recording.finish`/`recording.ready` и capability
  (`passthrough`/`ogg_transcode`) зафиксированы в разделе «Контракты → Протокол HA bridge v2»:
  `storage_mode`: `"passthrough"` | `"ogg_transcode"`; `source_codec`: `"mp3"|"aac"|"vorbis"|"opus"`;
  `output_format`/`mime`/`relative_path` (`.mp3`/`.aac`), `bitrate_bps` (исходный для passthrough,
  192000 для ogg_transcode); binary-кадры для `ogg_transcode` — байты готового standalone Ogg
  (header-страницы, затем audio-страницы; бридж пишет их в stdin ffmpeg), для `passthrough` —
  исходные кадры MP3/AAC как в D.
- Бридж для `ogg_transcode`: запускает `ffmpeg` с фиксированными аргументами (без shell):
  `-hide_banner -loglevel error -nostdin -y -i pipe:0 -map_metadata -1 -vn -ac 2 -ar 44100
  -c:a libmp3lame -b:a 192k -write_xing 0 -id3v2_version 0 -write_id3v1 0 -f mp3 pipe:1`
  (в тестах работает и `-i pipe:0` auto-probe, и `-f ogg`); stdin — Ogg-байты, stdout — MP3
  в `.part` (через executor/поток, не в event loop HA); stderr — bounded/discard без логирования
  содержимого; на `finish` закрывает stdin, ждёт exit (таймаут), проверяет rc==0 и непустой
  вывод, считает sha256/byte_size (и при необходимости duration_ms по MP3-кадрам), отправляет
  `recording.ready`; на `commit` — атомарный rename `.part` → `.mp3`; на `discard`/обрыв/
  ошибке/таймауте — SIGKILL (≤~10 мс), удаление `.part`, `recording.error`/без коммита.
- Capability бриджа в hello/heartbeat: `recording` поддерживает `"passthrough"` всегда (запись
  файлов в media root) и `"ogg_transcode"` только если **проба ffmpeg** успешна: (1) исполняемый
  файл ffmpeg найден (конфигурируемый путь или PATH) и запускается с таймаутом; (2) в
  `-encoders` есть `libmp3lame` (декодеры vorbis/opus/ogg доступны в сборке; можно проверить
  `-decoders`); (3) **успешный self-test**: подать в stdin короткий PCM silence (например,
  0.1–1 с `s16le` 44.1 кГц stereo) с `-f s16le -ar 44100 -ac 2 -i pipe:0 -c:a libmp3lame
  -b:a 192k -write_xing 0 -id3v2_version 0 -write_id3v1 0 -f mp3 pipe:1`, проверить rc=0 и
  непустой вывод с MP3 frame sync. Результат (версия ffmpeg, bool) кэшируется и обновляется
  при старте/переподключении; ошибка/таймаут любого шага → `ogg_transcode` отсутствует.
  В живом HA-контейнере self-test прошёл (25 077 Б MP3, `fffbb064`).
- Если `ogg_transcode` недоступен, а поток OGG/Opus: сервер не стартует запись (или сразу
  `discard`, причина `transcoder_unavailable` в bounded-метрике/статусе), аудио слушателя и
  запись MP3/AAC не затрагиваются. Если ffmpeg упал/завис/отсутствует посреди трека — только
  discard текущего трека/удаление `.part`, relay продолжает работать.

#### Команды воспроизведения OGG/Opus-спайка на `alex-center`

```bash
ssh alex-center && cd /tmp/spike
# синтетика (примеры; все потоки уже в /tmp/spike/streams)
ffmpeg -hide_banner -loglevel error -y -f lavfi -i "sine=f=440:r=44100:d=60" -f lavfi -i "sine=f=660:r=44100:d=60" -filter_complex "[0:a][1:a]amerge=inputs=2" -c:a libvorbis -b:a 128k -ar 44100 -ac 2 -f ogg streams/ogg_128_44_stereo.ogg
ffmpeg -hide_banner -loglevel error -y -f lavfi -i "sine=f=440:r=48000:d=60" -f lavfi -i "sine=f=660:r=48000:d=60" -filter_complex "[0:a][1:a]amerge=inputs=2" -c:a libopus -b:a 64k -ar 48000 -ac 2 -f ogg streams/opus_64_48_stereo.ogg
# ICY-инъекция (metaint 8192, StreamTitle в произвольных местах) + O1/O3 + проверка ffmpeg host:
python3 scripts/ogg_icy_cut.py streams/ogg_128_44_stereo.ogg vorbis v128 35000 90000 150000 > out/ogg_icy_v128.json
python3 scripts/ogg_icy_cut.py streams/opus_64_48_stereo.ogg opus o64 120000 300000 500000 > out/ogg_icy_o64.json
# Ogg-страницы/заголовки:
python3 scripts/oggpages.py streams/ogg_128_44_stereo.ogg
# live HA: capability + self-test + кодирование O3-трека (только stdin/stdout, без записи в /media)
docker exec homeassistant sh -lc "command -v ffmpeg; /usr/bin/ffmpeg -hide_banner -version | head -1; /usr/bin/ffmpeg -hide_banner -encoders 2>/dev/null | grep -E \"libmp3lame|libvorbis|libopus|^ A.* aac\""
python3 - <<"PY" > out/probe_pcm.bin
import sys; sys.stdout.buffer.write(b"\0"*44100*2*2)
PY
docker exec -i homeassistant /usr/bin/ffmpeg -hide_banner -loglevel error -y -f s16le -ar 44100 -ac 2 -i pipe:0 -c:a libmp3lame -b:a 192k -write_xing 0 -id3v2_version 0 -write_id3v1 0 -f mp3 pipe:1 < out/probe_pcm.bin > out/probe_ha.mp3
docker exec -i homeassistant /usr/bin/ffmpeg -hide_banner -loglevel error -y -i pipe:0 -map_metadata -1 -vn -ac 2 -ar 44100 -c:a libmp3lame -b:a 192k -write_xing 0 -id3v2_version 0 -write_id3v1 0 -f mp3 pipe:1 < out/oggcut_v128_o3_1.ogg > out/ha_v128_o3_1.mp3
python3 scripts/mp3check.py out/ha_v128_o3_1.mp3
# CPU/RSS/latency/flush/kill/errors в живом HA (ha_measure.py: stdin=Ogg, stdout=MP3, stderr=JSON):
CODE=$(base64 -w0 scripts/ha_measure.py)
docker exec -i -e CODE="$CODE" -e PACED=0 -e DURATION=60 homeassistant python3 -c "import base64,os; exec(base64.b64decode(os.environ[\"CODE\"]))" measure < out/o3_full_v128.ogg > /dev/null 2> out/ha_measure_v128.json
cat out/ha_measure_v128.json
# paced streaming: заголовки сразу (HEADER_BYTES=4306/136), страницы 200/500/1000 мс (out/stream_v128_pd*.ogg / stream_o64_pd*.ogg), CHUNK=256
docker exec -i -e CODE="$CODE" -e PACED=9.9 -e DURATION=9.9 -e HEADER_BYTES=4306 -e CHUNK=256 homeassistant python3 -c "import base64,os; exec(base64.b64decode(os.environ[\"CODE\"]))" measure < out/stream_v128_pd200.ogg > /dev/null 2> out/lat_stream2_v128_pd200.json
# flush/kill/ошибки (err_trunc.ogg, err_crc.ogg, err_empty.ogg, err_garbage.ogg в /tmp/spike/out):
docker exec -i -e CODE="$CODE" homeassistant python3 -c "import base64,os; exec(base64.b64decode(os.environ[\"CODE\"]))" flush < out/oggcut_v128_o3_0.ogg 2> out/ha_flush.json
docker exec -i -e CODE="$CODE" homeassistant python3 -c "import base64,os; exec(base64.b64decode(os.environ[\"CODE\"]))" kill < out/o3_full_v128.ogg 2> out/ha_kill.json
# O1/O3 структура и границы: out/oggcut_*_o{1_naive,1_renum,3}_*.ogg, скрипты ogg_repack.py/ogg_icy_cut.py
```

### Команды воспроизведения проверки на `alex-center`

Все артефакты спайка — в `/tmp/spike` на `alex-center` (в репозиторий не добавлены):
`scripts/{mp3check,mp3frames,oggpages,ogg_repack,ogg_testlib,ogg_icy_cut,ha_measure,d_icy_cut,measure_ffmpeg,measure_latency,measure_cmd}.py`,
`rustproto/` (B), `rsdcut/` (D-парсер), `streams/`, `out/`, образы `spike-ffmpeg:bookworm`,
`spike-ffmpeg:bookworm-py`. Подробные команды OGG/Opus-спайка (ICY-инъекция, O1/O3,
live HA-контейнер, CPU/RSS/латентность/flush/kill/ошибки) — в подразделе «OGG/Opus через
HA-транскод: проверка» выше.

```bash
ssh alex-center
export PATH="$HOME/.cargo/bin:$HOME/.local/node/node-v26.15.1-linux-x64/bin:$HOME/.local/bin:$PATH"
mkdir -p /tmp/spike/{streams,out,scripts} && cd /tmp/spike

# Синтетика (60 с): MP3 128/320, AAC-ADTS 44.1/48, OGG Vorbis, Ogg Opus
ffmpeg -hide_banner -loglevel error -y -f lavfi -i "sine=f=440:r=44100:d=60" -f lavfi -i "sine=f=660:r=44100:d=60" -filter_complex "[0:a][1:a]amerge=inputs=2" -c:a libmp3lame -b:a 128k -ar 44100 -ac 2 -write_xing 0 -id3v2_version 0 -write_id3v1 0 streams/mp3_128_44_stereo.mp3
ffmpeg -hide_banner -loglevel error -y -f lavfi -i "sine=f=440:r=44100:d=60" -f lavfi -i "sine=f=660:r=44100:d=60" -filter_complex "[0:a][1:a]amerge=inputs=2" -c:a aac -b:a 128k -ar 44100 -ac 2 -f adts streams/aac_128_44_stereo.aac
ffmpeg -hide_banner -loglevel error -y -f lavfi -i "sine=f=440:r=44100:d=60" -f lavfi -i "sine=f=660:r=44100:d=60" -filter_complex "[0:a][1:a]amerge=inputs=2" -c:a libvorbis -b:a 128k -ar 44100 -ac 2 -f ogg streams/ogg_128_44_stereo.ogg
ffmpeg -hide_banner -loglevel error -y -f lavfi -i "sine=f=440:r=48000:d=60" -f lavfi -i "sine=f=660:r=48000:d=60" -filter_complex "[0:a][1:a]amerge=inputs=2" -c:a libopus -b:a 64k -ar 48000 -ac 2 -f ogg streams/opus_64_48_stereo.ogg
# MP3/AAC 48k, MP3 320/64-mono и «сложный» сигнал для bit reservoir — аналогично, см. /tmp/spike/streams

# A: эталонный энкод и проверка кадров
ffmpeg -nostdin -hide_banner -loglevel error -y -i streams/mp3_128_44_stereo.mp3 -map_metadata -1 -vn -ac 2 -ar 44100 -c:a libmp3lame -b:a 192k -write_xing 0 -id3v2_version 0 -write_id3v1 0 -f mp3 out/a.mp3
python3 scripts/mp3check.py out/a.mp3   # кадры 192000/44100/{626,627}, без ID3/Xing/Info
python3 scripts/measure_ffmpeg.py streams/mp3_128_44_stereo.mp3 out/a_meas.mp3
# тот же замер в Debian bookworm 5.1.9 и в образе HA 8.1.2
docker run --rm -v /tmp/spike:/work --entrypoint python3 spike-ffmpeg:bookworm-py /work/scripts/measure_ffmpeg.py /work/streams/mp3_128_44_stereo.mp3 /work/out/a_bw.mp3
docker run --rm -v /tmp/spike:/work --entrypoint python3 ghcr.io/home-assistant/home-assistant:stable /work/scripts/measure_ffmpeg.py /work/streams/mp3_128_44_stereo.mp3 /work/out/c_ha.mp3
# C: инспекция HA-контейнера (read-only)
docker exec homeassistant sh -lc "id; /usr/bin/ffmpeg -version | head -3; /usr/bin/ffmpeg -hide_banner -encoders 2>/dev/null | grep -E 'libmp3lame|aac|vorbis|opus'"

# B: прототип
cd /tmp/spike/rustproto && cargo build --release && cd /tmp/spike
/usr/bin/time -v /tmp/spike/rustproto/target/release/audiospike streams/mp3_128_44_stereo.mp3 out/b.mp3
python3 scripts/mp3check.py out/b.mp3
# проверка сборки в builder-образе (нужен gcc для LAME C через cc)
docker run --rm -v /tmp/spike/rustproto:/src -w /src rust:1.100.0-bookworm@sha256:ade39a710ef85f3506cffcfec3e8a24ba090badef1dff2fb798f71d878833fea sh -c "cargo build --release"

# D: ICY-нарезка и проверка резервуара/кодеков
python3 scripts/d_icy_cut.py mp3_128 streams/complex_128_44_stereo.mp3 mp3 150000 300000 > out/d_test_mp3_128.json
python3 scripts/d_icy_cut.py aac_128 streams/aac_128_44_stereo.aac aac 300000 600000 > out/d_test_aac.json
python3 scripts/mp3frames.py streams/complex_128_44_stereo.mp3 x   # main_data_begin, кадры
python3 scripts/measure_cmd.py /tmp/spike/rsdcut/target/release/rsdcut streams/complex_128_44_stereo.mp3 out/d_rs.mp3 --mp3
python3 scripts/measure_cmd.py /tmp/spike/rsdcut/target/release/rsdcut streams/aac_128_44_stereo.aac out/d_rs.aac --aac
# OGG-страницы и заголовки
python3 scripts/oggpages.py streams/ogg_128_44_stereo.ogg

# Размер образа A
docker image inspect debian:bookworm-slim@sha256:88200866dfff7ea7f5cbcb6ec7c8a701889efe6fe859fe64d6990e4b07ea4171 --format '{{.Size}}'
docker image inspect spike-ffmpeg:bookworm --format '{{.Size}}'
# Каталог (агрегаты)
python3 -c "import sqlite3,collections,os; p=os.path.expanduser('~/rockserver/release/mobile-catalog/rockmobile-extended-2026.08.2-mobile.1.sqlite'); c=sqlite3.connect('file:'+p+'?mode=ro',uri=True); print(collections.Counter(r[0] for r in c.execute('select codec from stations')))"
```

### Решения владельца и оставшиеся вопросы (ИТОГ Шага 1)

Принято владельцем 2026-12-25: D для MP3/AAC (`.mp3`/`.aac`), стартовые артефакты D приняты;
OGG/Opus через ffmpeg в HA (выбрана схема O3, packet-level перепаковка на сервере + per-track
ffmpeg в HA); HLS/m3u8/unknown/битые потоки пропускаются. Код/зависимости/шаги 2–9 не менялись.

Остаётся согласовать/учесть при переписывании шагов 2–9:
1. **Параметры O3:** интервал flush Ogg-страниц 200–500 мс (выбрать значение, например 250–300 мс;
   меньше — ниже латентность, но чуть больше байтовый overhead); поддержка Opus TOC code 2/3
   (реализовать по RFC 6716 или явно пропускать такие потоки); Vorbis setup-парсер на сервере
   нужен для packet-level гранулярности (O1 page-level проще, но ошибка границ до ~1 с);
   кэш заголовков Ogg — только с начала сессии (≤64 КБ), при включении записи или смене
   потока посреди сессии OGG пропускается до нового потока/заголовков.
2. **Контракты (шаги 2/4/5/6/7/9):** поля `recording.start` (`storage_mode: passthrough|
   ogg_transcode`, `source_codec`, `source_mime`, `target_mime`, `extension`, `duration_hint_ms`/
   `source_sample_rate`, фактический `bitrate` для passthrough и целевой 192000 для transcode);
   `recording.ready`/`commit`/`discard` для transcode (`.part`→`.mp3`, kill/cleanup); capability
   бриджа в hello/heartbeat (`ogg_transcode` после успешной пробы/self-test; версия ffmpeg —
   локально в бридже, не в протоколе; в компоненте добавлены опции `media_root` и `ffmpeg_path`);
   поведение при отсутствии capability (`transcoder_unavailable`, запись OGG пропускается,
   слушатель не страдает); `relative_path` с `.mp3`/`.aac`; `track_recordings.duration_ms`
   (длительность источника или фактического MP3 — решить при переписывании контракта).
3. **Непроверенное/риски:** воспроизведение сырого `.aac` в HA Media Browser/браузерах не
   проверено; AAC+ HE-AAC не проверен (нативный ffmpeg-энкодер не умеет `aac_he`); OGG/Opus
   проверены на синтетике libvorbis/libopus и официальном HA-контейнере на `alex-center`
   (ffmpeg 8.1.2, root, `/usr/bin/ffmpeg`); в других установках HA ffmpeg может отсутствовать/
   отличаться — тогда capability false и OGG/Opus не пишутся; нагрузка на HA ~2–3 % одного ядра
   и ~40 МБ RSS на поток OGG/Opus; парсинг Ogg на сервере — свой bounded-код без кодека, но
   требует аккуратной валидации CRC/длин (ffmpeg возвращает rc=0 даже на обрезанном/CRC-битом
   Ogg). Блокеров по среде/доступу нет.

## Среда проверок: всё на `alex-center`

- **Сборки, линтеры, тесты, эксперименты и замеры выполняются только на хосте `alex-center`**
  (SSH-доступ `ssh alex-center`, репозиторий `/home/alex/rockserver`). Локальная Windows-машина
  используется только для редактирования файлов и git-состояния; локально `cargo`, `pnpm`,
  `python`-тесты и Docker не запускаем.
- Рабочее дерево перед проверкой синхронизируется из локального репозитория на `alex-center`
  (tar/scp без `.git`, `target`, `web/node_modules`, `.pnpm-store`, `logs`), затем на удалённом
  хосте выставляется окружение:
  `export PATH="$HOME/.cargo/bin:$HOME/.local/node/node-v26.15.1-linux-x64/bin:$HOME/.local/bin:$PATH"`.
- Полный набор проверок шага: `cargo fmt --check`,
  `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test`; для web-шагов —
  `pnpm typecheck`, `pnpm test`, `pnpm build`; для HA-компонента —
  `python3 -m unittest discover -s home_assistant/tests -v`; gated PostgreSQL — через
  одноразовый `pgvector/pgvector:pg17` контейнер с `TEST_DATABASE_URL` и
  `ROCKSERVER_SEARCH_EVAL_DISPOSABLE=1` (без production БД и секретов). Всегда `git diff --check`.
- Результаты проверок фиксируются в `docs/status.md`/`docs/tasks.md` как фактически выполненные
  на `alex-center`; локальные результаты не считаются проверкой.

## Оркестрация сабагентами и остановки

- Работу веду через сабагентов по одному шагу плана: основной агент выдаёт промпт
  сабагенту-исполнителю, принимает результат, затем запускает отдельного
  **код-ревью агента** (`.opencode/agents/code-reviewer.md`) на diff шага и проверяет замечания.
- Код-ревью агент проверяет корректность, принципы SOLID, отсутствие больших файлов (цель < 400
  строк, предел ~500), производительность горячих путей, безопасность/приватность, тесты и
  соответствие `AGENTS.md`. Он read-only: не правит код, не коммитит и не деплоит.
- Правки по замечаниям ревью и повторная проверка выполняются до приёмки шага; только после
  приёмки (все проверки на `alex-center` зелёные) выдаётся промпт на следующий шаг.
- **Остановка и согласование с владельцем обязательны**, если: появился вопрос по требованиям
  или архитектуре; нужен выбор из вариантов; не хватает доступа/инструмента/тестовой БД;
  выявился конфликт с `AGENTS.md`, юридическими/приватностными ограничениями или контрактом;
  проверка падает по неясной причине; оценка производительности/размера образа выходит за
  ожидания; требуется секрет, production/HA-изменение, коммит, push или deploy. В этих случаях
  не принимать решение молча — остановиться и согласовать с владельцем.
- Коммиты, push, деплой и синхронизация HA-компонента на `alex-center` — только по отдельному
  решению владельца.

## Как проверяем каждый шаг

1. Я выдаю один промпт сабагенту-исполнителю с границами шага, файлами, критериями приёмки и
   командами проверок на `alex-center`.
2. Исполнитель синхронизирует рабочее дерево на `alex-center`, реализует шаг, добавляет/обновляет
   тесты и документацию, прогоняет проверки там же, сообщает изменённые файлы, результаты команд
   и известные ограничения.
3. Я проверяю diff на соответствие `AGENTS.md` (модульность, Rustdoc, границы файлов, отсутствие
   секретов и сырых заголовков в логах), смотрю тесты и результаты, запускаю код-ревью агента.
4. Замечания ревью устраняются и перепроверяются; спорные вопросы и проблемы останавливают
   работу и согласуются с владельцем.
5. Только после приёмки выдаю следующий промпт.
