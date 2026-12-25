import assert from "node:assert/strict";
import test from "node:test";
import { loadRecordingModules } from "./helpers.mjs";

const { apiModule, pagingModule, haModule } = await loadRecordingModules();
const {
  RECORDING_PAGE_SIZE,
  MAX_RECORDING_OFFSET,
  initialRecordingPagerState,
  recordingPagerReset,
  mergeRecordingPage,
  recordingPageLoaded,
  recordingPageFailed,
  recordingErrorMessage,
  formatRecordingDate,
  formatRecordingTitle,
  formatRecordingStation,
  formatRecordingDuration,
  formatRecordingSize,
  formatRecordingFormat,
} = pagingModule;
const {
  recordingReasonHint,
  recordingPassthroughHint,
  recordingOggTranscodeHint,
  recordingStatusWithEnabled,
  recordingToggleErrorMessage,
} = haModule;

test("recordings API builds encoded owner-scoped pages and keeps credentials first-party", async () => {
  const calls = [];
  const originalFetch = globalThis.fetch;
  globalThis.fetch = async (url, init = {}) => {
    calls.push({ url: String(url), init });
    return {
      status: 200,
      ok: true,
      json: async () => ({ recordings: [], limit: 20, offset: 0, has_more: false }),
    };
  };
  try {
    const page = await apiModule.api.listRecordings({ stationId: "station a/b&c", limit: 20, offset: 40 });
    await apiModule.api.listRecordings();
    await apiModule.api.listRecordings({ offset: 20 });
    assert.deepEqual(page, { recordings: [], limit: 20, offset: 0, has_more: false });
  } finally {
    globalThis.fetch = originalFetch;
  }

  assert.equal(calls.length, 3);
  assert.equal(RECORDING_PAGE_SIZE, 20);
  const filtered = new URL(calls[0].url, "https://rockplatform.win");
  assert.equal(filtered.pathname, "/api/v1/browser/recordings");
  assert.equal(filtered.searchParams.get("station_id"), "station a/b&c");
  assert.match(calls[0].url, /station_id=station\+a%2Fb%26c/);
  assert.equal(filtered.searchParams.get("limit"), "20");
  assert.equal(filtered.searchParams.get("offset"), "40");
  assert.equal(filtered.searchParams.has("token"), false);
  const all = new URL(calls[1].url, "https://rockplatform.win");
  assert.equal(all.searchParams.has("station_id"), false);
  assert.equal(all.searchParams.get("limit"), "20");
  assert.equal(all.searchParams.get("offset"), "0");
  const offsetOnly = new URL(calls[2].url, "https://rockplatform.win");
  assert.equal(offsetOnly.searchParams.get("offset"), "20");
  for (const call of calls) {
    assert.equal(call.init.method, undefined, "listing is a GET request");
    assert.equal(call.init.credentials, "same-origin");
    const headers = call.init.headers ?? {};
    assert.equal(Object.keys(headers).some((key) => key.toLowerCase() === "authorization"), false);
    assert.equal(call.url.includes("user_id"), false);
    assert.equal(call.url.includes("device_id"), false);
  }
});

test("recording setting PUT uses strict JSON body and the existing HA CSRF boundary", async () => {
  const calls = [];
  const originalFetch = globalThis.fetch;
  globalThis.fetch = async (url, init = {}) => {
    calls.push({ url: String(url), init });
    return { status: 204, ok: true, json: async () => { throw new Error("204 has no JSON body"); } };
  };
  try {
    const on = await apiModule.api.setHomeAssistantRecording(true, "csrf-123");
    const off = await apiModule.api.setHomeAssistantRecording(false, "csrf-123");
    await apiModule.api.updateHomeAssistantSelection({ sensors: [], weather_entity: "" }, "csrf-123");
    assert.equal(on, undefined);
    assert.equal(off, undefined);
  } finally {
    globalThis.fetch = originalFetch;
  }

  assert.equal(calls.length, 3);
  const [first, second, reference] = calls;
  assert.equal(first.url, "/api/v1/browser/home-assistant/recording");
  assert.equal(first.init.method, "PUT");
  assert.equal(first.init.credentials, "same-origin");
  assert.equal(first.init.body, '{"enabled":true}');
  assert.equal(first.init.headers["X-CSRF-Token"], "csrf-123");
  assert.equal(first.init.headers["Content-Type"], "application/json");
  assert.equal(Object.keys(first.init.headers).some((key) => /authorization|cookie/i.test(key)), false);
  assert.equal(second.init.body, '{"enabled":false}');
  assert.equal(reference.init.method, "PUT");
  assert.equal(reference.init.headers["X-CSRF-Token"], "csrf-123");
  assert.equal(reference.init.headers["Content-Type"], "application/json");
  assert.equal(reference.init.credentials, first.init.credentials);

  globalThis.fetch = async () => ({
    status: 404,
    ok: false,
    json: async () => ({
      code: "integration_not_found",
      message: "server detail",
      request_id: "request-secret",
      details: { secret: "leak" },
    }),
  });
  try {
    await assert.rejects(
      () => apiModule.api.setHomeAssistantRecording(true, "csrf-123"),
      (error) => error.code === "integration_not_found"
    );
    await assert.rejects(
      () => apiModule.api.listRecordings(),
      (error) => error.code === "integration_not_found"
    );
  } finally {
    globalThis.fetch = originalFetch;
  }
});

test("recording paging accumulates by server limit, dedupes ids, and ends on empty pages", () => {
  const key = (item) => item.id;
  const first = mergeRecordingPage(
    [],
    { recordings: [{ id: "a" }, { id: "b" }], limit: 20, offset: 0, has_more: true },
    0,
    key
  );
  assert.deepEqual(first.items.map(key), ["a", "b"]);
  assert.equal(first.nextOffset, 20);
  assert.equal(first.hasMore, true);

  const second = mergeRecordingPage(
    first.items,
    { recordings: [{ id: "b" }, { id: "c" }], limit: 20, offset: 20, has_more: true },
    first.nextOffset,
    key
  );
  assert.deepEqual(second.items.map(key), ["a", "b", "c"]);
  assert.equal(second.nextOffset, 40);

  const serverSized = mergeRecordingPage(
    [{ id: "a" }],
    { recordings: [{ id: "b" }], limit: 10, offset: 10, has_more: true },
    10,
    key
  );
  assert.equal(serverSized.nextOffset, 20, "next offset advances by server limit, not page length");

  const empty = mergeRecordingPage(
    second.items,
    { recordings: [], limit: 20, offset: 40, has_more: true },
    40,
    key
  );
  assert.equal(empty.hasMore, false, "an empty page always ends paging even if has_more is true");
  assert.equal(empty.nextOffset, 60);

  const missing = mergeRecordingPage([], { limit: 20, has_more: true }, 0, key);
  assert.deepEqual(missing.items, []);
  assert.equal(missing.hasMore, false);

  const boundary = mergeRecordingPage(
    [],
    { recordings: [{ id: "last" }], limit: 20, offset: MAX_RECORDING_OFFSET, has_more: true },
    MAX_RECORDING_OFFSET,
    key
  );
  assert.equal(boundary.hasMore, false, "paging stops before exceeding the server offset limit");
});

test("recording pager states keep rows on next-page failure and reset on station key change", () => {
  const key = (item) => item.id;
  const loading = recordingPagerReset("station:a");
  assert.equal(loading.key, "station:a");
  assert.equal(loading.loading, true);
  assert.deepEqual(loading.items, []);

  const loaded = recordingPageLoaded(
    loading,
    { recordings: [{ id: "a" }, { id: "b" }], limit: 20, offset: 0, has_more: true },
    0,
    key
  );
  assert.equal(loaded.loading, false);
  assert.equal(loaded.hasMore, true);
  assert.equal(loaded.nextOffset, 20);
  assert.deepEqual(loaded.items.map(key), ["a", "b"]);

  const failedMore = recordingPageFailed({ ...loaded, loadingMore: true }, 20, "Не удалось загрузить записи.");
  assert.deepEqual(failedMore.items.map(key), ["a", "b"], "next-page error keeps already shown rows");
  assert.equal(failedMore.loadingMore, false);
  assert.equal(failedMore.moreError, "Не удалось загрузить записи.");
  assert.equal(failedMore.error, "");
  assert.equal(failedMore.hasMore, true);

  const initialFailed = recordingPageFailed(recordingPagerReset("all"), 0, "Не удалось загрузить записи.");
  assert.equal(initialFailed.loading, false);
  assert.equal(initialFailed.error, "Не удалось загрузить записи.");
  assert.deepEqual(initialFailed.items, []);

  const resetForStation = recordingPagerReset("station:b");
  assert.equal(resetForStation.key, "station:b");
  assert.deepEqual(resetForStation.items, []);
  assert.equal(resetForStation.nextOffset, 0);
  assert.equal(initialRecordingPagerState("all").hasMore, false);

  assert.match(recordingErrorMessage({ code: "rate_limited" }), /Слишком частые запросы/);
  assert.match(recordingErrorMessage({ status: 429 }), /Слишком частые запросы/);
  assert.match(recordingErrorMessage({ code: "authentication_required" }), /Сессия кабинета устарела/);
  assert.match(recordingErrorMessage({ code: "csrf_failed" }), /Сессия кабинета устарела/);
  const generic = recordingErrorMessage({ code: "service_unavailable", message: "SQL secret", request_id: "req-secret" });
  assert.match(generic, /Не удалось загрузить записи/);
  assert.doesNotMatch(generic, /SQL secret|req-secret/);
});

test("recording formatters handle titles, stations, dates, durations, sizes, and transcode badges", () => {
  assert.equal(formatRecordingTitle({ artist: "Artist", title: "Title", raw_title: "Ignored - Raw" }), "Artist — Title");
  assert.equal(formatRecordingTitle({ artist: "  ", title: "Only title", raw_title: "Raw - Title" }), "Raw - Title");
  assert.equal(formatRecordingTitle({ artist: "Only artist", title: null, raw_title: "Raw title" }), "Raw title");
  assert.equal(formatRecordingTitle({ artist: null, title: null, raw_title: "  " }), "Название не указано");

  assert.equal(formatRecordingStation({ station_id: "catalog-id", station_name: "Radio Name" }), "Radio Name");
  assert.equal(formatRecordingStation({ station_id: "catalog-id", station_name: null }), "catalog-id");
  assert.equal(formatRecordingStation({ station_id: "  ", station_name: "" }), "Станция недоступна");

  assert.equal(formatRecordingDate("not-a-date"), "Дата неизвестна");
  assert.equal(formatRecordingDate(""), "Дата неизвестна");
  assert.match(formatRecordingDate("2026-10-05T12:30:00Z"), /2026/);

  assert.equal(formatRecordingDuration(65000), "1:05");
  assert.equal(formatRecordingDuration(3_661_000), "1:01:01");
  assert.equal(formatRecordingDuration(0), "Длительность неизвестна");
  assert.equal(formatRecordingDuration(Number.NaN), "Длительность неизвестна");

  assert.equal(formatRecordingSize(512), "512 Б");
  assert.equal(formatRecordingSize(1536), "1,5 КБ");
  assert.match(formatRecordingSize(1_440_705), /МБ$/);
  assert.equal(formatRecordingSize(0), "Размер неизвестен");
  assert.equal(formatRecordingSize(Number.NaN), "Размер неизвестен");

  assert.equal(
    formatRecordingFormat({ format: "mp3", storage_mode: "passthrough", source_codec: "mp3" }),
    "MP3"
  );
  assert.equal(
    formatRecordingFormat({ format: "aac", storage_mode: "passthrough", source_codec: "aac" }),
    "AAC"
  );
  assert.equal(
    formatRecordingFormat({ format: "mp3", storage_mode: "ogg_transcode", source_codec: "vorbis" }),
    "MP3 (из OGG)"
  );
  assert.equal(
    formatRecordingFormat({ format: "mp3", storage_mode: "ogg_transcode", source_codec: "opus" }),
    "MP3 (из Opus)"
  );
  assert.equal(
    formatRecordingFormat({ format: "mp3", storage_mode: "ogg_transcode", source_codec: "vorbis" }).includes("sha256"),
    false
  );
});

test("Home Assistant recording helpers explain all statuses and keep mutation errors safe", () => {
  const base = {
    enabled: false,
    bridge_online: true,
    capabilities: ["passthrough", "ogg_transcode"],
    ready: false,
    reason: "disabled",
  };
  assert.match(recordingReasonHint({ ...base, reason: "store_unavailable" }), /Хранилище записей недоступно/);
  assert.match(recordingReasonHint({ ...base, reason: "integration_not_connected" }), /не подключён/);
  assert.match(recordingReasonHint({ ...base, reason: "disabled" }), /Запись выключена/);
  assert.match(recordingReasonHint({ ...base, reason: "bridge_offline" }), /Нет связи с Home Assistant/);
  assert.match(recordingReasonHint({ ...base, reason: "capability_missing" }), /не поддерживает запись/);
  assert.match(recordingReasonHint({ ...base, reason: null, ready: true }), /Запись готова/);
  assert.match(recordingReasonHint({ ...base, reason: null, ready: false }), /ещё не готова/);
  assert.match(recordingReasonHint({ ...base, reason: "unknown" }), /Состояние записи неизвестно/);

  assert.match(recordingPassthroughHint(base), /без перекодирования/);
  assert.match(recordingPassthroughHint({ ...base, bridge_online: false, capabilities: [] }), /неизвестно/);
  assert.match(recordingPassthroughHint({ ...base, capabilities: [] }), /недоступно/);
  assert.match(recordingOggTranscodeHint(base), /ffmpeg/);
  assert.match(recordingOggTranscodeHint({ ...base, bridge_online: false, capabilities: [] }), /неизвестно/);
  assert.match(recordingOggTranscodeHint({ ...base, capabilities: ["passthrough"] }), /ffmpeg/);
  assert.match(recordingOggTranscodeHint({ ...base, capabilities: ["passthrough"] }), /поддерживающий бридж/);
  assert.match(recordingReasonHint({ ...base, reason: null, ready: true }), /по умолчанию \/media\/rockserver/);

  const enabled = recordingStatusWithEnabled(base, true, true);
  assert.equal(enabled.enabled, true);
  assert.equal(enabled.ready, true);
  assert.equal(enabled.reason, null);
  const disconnected = recordingStatusWithEnabled(base, true, false);
  assert.equal(disconnected.ready, false);
  assert.equal(disconnected.reason, "integration_not_connected");
  const offline = recordingStatusWithEnabled({ ...base, bridge_online: false, capabilities: [] }, true, true);
  assert.equal(offline.ready, false);
  assert.equal(offline.reason, "bridge_offline");
  const missingCapability = recordingStatusWithEnabled({ ...base, capabilities: [] }, true, true);
  assert.equal(missingCapability.ready, false);
  assert.equal(missingCapability.reason, "capability_missing");
  const disabled = recordingStatusWithEnabled(enabled, false, true);
  assert.equal(disabled.enabled, false);
  assert.equal(disabled.reason, "disabled");
  const storeDown = recordingStatusWithEnabled({ ...base, reason: "store_unavailable" }, true, true);
  assert.equal(storeDown.enabled, false);
  assert.equal(storeDown.reason, "store_unavailable");

  for (const code of ["authentication_required", "csrf_failed"]) {
    assert.match(recordingToggleErrorMessage({ code, message: "secret detail" }), /Сессия кабинета устарела/);
  }
  assert.match(recordingToggleErrorMessage({ code: "untrusted_request" }), /Запрос отклонён/);
  assert.match(recordingToggleErrorMessage({ code: "integration_not_found" }), /не подключён/);
  for (const code of ["integration_unavailable", "auth_unavailable", "server_unavailable"]) {
    assert.match(recordingToggleErrorMessage({ code }), /Сервис временно недоступен/);
  }
  const fallback = recordingToggleErrorMessage({
    code: "malformed_request",
    message: "raw server detail",
    request_id: "req-secret",
    details: { secret: "leak" },
  });
  assert.match(fallback, /Не удалось сохранить настройку/);
  assert.doesNotMatch(fallback, /raw server detail|req-secret|leak/);
});
