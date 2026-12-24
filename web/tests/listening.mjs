import assert from "node:assert/strict";
import test from "node:test";
import { readFile } from "node:fs/promises";
import ts from "typescript";

const transpile = async (relativePath) => {
  const source = await readFile(new URL(relativePath, import.meta.url), "utf8");
  const { outputText } = ts.transpileModule(source, {
    compilerOptions: { module: ts.ModuleKind.ESNext, target: ts.ScriptTarget.ES2022 },
  });
  return import(`data:text/javascript;base64,${Buffer.from(outputText).toString("base64")}`);
};

const apiModule = await transpile("../src/api.ts");
const pagingModule = await transpile("../src/listeningPaging.ts");
const {
  LISTENING_PAGE_SIZE,
  MAX_LISTENING_OFFSET,
  initialListeningPagerState,
  listeningPagerReset,
  mergeListeningPage,
  listeningPageLoaded,
  listeningPageFailed,
  listeningErrorMessage,
  formatListeningTime,
  formatSongTitle,
  formatStationName,
} = pagingModule;

test("listening api builds bounded pages and encodes station_id without credentials", async () => {
  const calls = [];
  const originalFetch = globalThis.fetch;
  globalThis.fetch = async (url, init = {}) => {
    calls.push({ url: String(url), init });
    return {
      status: 200,
      ok: true,
      json: async () => ({ items: [], limit: 20, offset: 0, has_more: false }),
    };
  };
  try {
    await apiModule.api.listeningStations(20, 40);
    await apiModule.api.listeningSongs({ stationId: "station a/b&c", limit: 20, offset: 20 });
    await apiModule.api.listeningSongs();
  } finally {
    globalThis.fetch = originalFetch;
  }

  assert.equal(calls.length, 3);
  assert.equal(LISTENING_PAGE_SIZE, 20);

  const stationsUrl = new URL(calls[0].url, "https://rockplatform.win");
  assert.equal(stationsUrl.pathname, "/api/v1/browser/listening/stations");
  assert.equal(stationsUrl.searchParams.get("limit"), "20");
  assert.equal(stationsUrl.searchParams.get("offset"), "40");
  assert.equal(stationsUrl.searchParams.has("station_id"), false);

  const stationSongsUrl = new URL(calls[1].url, "https://rockplatform.win");
  assert.equal(stationSongsUrl.pathname, "/api/v1/browser/listening/songs");
  assert.equal(stationSongsUrl.searchParams.get("station_id"), "station a/b&c");
  assert.match(calls[1].url, /station_id=station\+a%2Fb%26c/);
  assert.equal(stationSongsUrl.searchParams.get("limit"), "20");
  assert.equal(stationSongsUrl.searchParams.get("offset"), "20");

  const allSongsUrl = new URL(calls[2].url, "https://rockplatform.win");
  assert.equal(allSongsUrl.pathname, "/api/v1/browser/listening/songs");
  assert.equal(allSongsUrl.searchParams.has("station_id"), false);
  assert.equal(allSongsUrl.searchParams.get("limit"), "20");
  assert.equal(allSongsUrl.searchParams.get("offset"), "0");

  for (const call of calls) {
    assert.equal(call.init.credentials, "same-origin");
    const headers = call.init.headers ?? {};
    assert.equal(Object.keys(headers).some((key) => key.toLowerCase() === "authorization"), false);
    assert.equal(call.url.includes("token"), false);
    assert.equal(call.url.includes("user_id"), false);
    assert.equal(call.url.includes("device_id"), false);
  }
});

test("listening paging accumulates pages by server limit, dedupes, and ends on empty pages", () => {
  const key = (item) => item.id;
  const first = mergeListeningPage(
    [],
    { items: [{ id: "a" }, { id: "b" }], limit: 20, offset: 0, has_more: true },
    0,
    key
  );
  assert.deepEqual(first.items.map(key), ["a", "b"]);
  assert.equal(first.nextOffset, 20);
  assert.equal(first.hasMore, true);

  const second = mergeListeningPage(
    first.items,
    { items: [{ id: "b" }, { id: "c" }], limit: 20, offset: 20, has_more: true },
    first.nextOffset,
    key
  );
  assert.deepEqual(second.items.map(key), ["a", "b", "c"]);
  assert.equal(second.nextOffset, 40);

  const serverSized = mergeListeningPage(
    [{ id: "a" }],
    { items: [{ id: "b" }], limit: 10, offset: 10, has_more: true },
    10,
    key
  );
  assert.equal(serverSized.nextOffset, 20, "next offset uses server limit, not page length");

  const empty = mergeListeningPage(
    second.items,
    { items: [], limit: 20, offset: 40, has_more: true },
    40,
    key
  );
  assert.equal(empty.hasMore, false, "an empty page always ends paging");
  assert.equal(empty.nextOffset, 60);

  const stationsKey = (item) => item.station_id;
  const stations = mergeListeningPage(
    [{ station_id: "s1" }],
    {
      items: [{ station_id: "s1" }, { station_id: "s2" }],
      limit: 20,
      offset: 20,
      has_more: false,
    },
    20,
    stationsKey
  );
  assert.deepEqual(stations.items.map(stationsKey), ["s1", "s2"]);
  assert.equal(stations.hasMore, false);

  const boundary = mergeListeningPage(
    [],
    { items: [{ id: "last" }], limit: 20, offset: MAX_LISTENING_OFFSET, has_more: true },
    MAX_LISTENING_OFFSET,
    key
  );
  assert.equal(boundary.hasMore, false, "paging stops before exceeding the server offset limit");
});

test("listening pager states keep rows on next-page failure and reset on station change", () => {
  const key = (item) => item.id;
  const loading = listeningPagerReset("station:a");
  assert.equal(loading.key, "station:a");
  assert.equal(loading.loading, true);
  assert.deepEqual(loading.items, []);

  const loaded = listeningPageLoaded(
    loading,
    { items: [{ id: "a" }, { id: "b" }], limit: 20, offset: 0, has_more: true },
    0,
    key
  );
  assert.equal(loaded.loading, false);
  assert.equal(loaded.hasMore, true);
  assert.equal(loaded.nextOffset, 20);
  assert.deepEqual(loaded.items.map(key), ["a", "b"]);

  const nextLoading = { ...loaded, loadingMore: true };
  const failedMore = listeningPageFailed(nextLoading, 20, "Не удалось загрузить песни.");
  assert.deepEqual(failedMore.items.map(key), ["a", "b"], "next-page error keeps shown rows");
  assert.equal(failedMore.loadingMore, false);
  assert.equal(failedMore.moreError, "Не удалось загрузить песни.");
  assert.equal(failedMore.error, "");
  assert.equal(failedMore.hasMore, true);

  const initialFailed = listeningPageFailed(
    listeningPagerReset("all"),
    0,
    "Не удалось загрузить песни."
  );
  assert.equal(initialFailed.loading, false);
  assert.equal(initialFailed.error, "Не удалось загрузить песни.");
  assert.deepEqual(initialFailed.items, []);

  // Switching stations uses a new reset key and drops every previous station row.
  const resetForStation = listeningPagerReset("station:b");
  assert.equal(resetForStation.key, "station:b");
  assert.deepEqual(resetForStation.items, []);
  assert.equal(resetForStation.nextOffset, 0);
  const emptyState = initialListeningPagerState("all");
  assert.equal(emptyState.hasMore, false);
});

test("listening formatters render parsed titles, raw fallbacks, station names, dates, and errors", () => {
  assert.equal(
    formatSongTitle({ artist: "Artist", title: "Title", raw_title: "Ignored - Raw" }),
    "Artist — Title"
  );
  assert.equal(
    formatSongTitle({ artist: "  ", title: "Only title", raw_title: "Raw - Title" }),
    "Raw - Title"
  );
  assert.equal(
    formatSongTitle({ artist: "Only artist", title: null, raw_title: "Raw title" }),
    "Raw title"
  );
  assert.equal(
    formatSongTitle({ artist: null, title: null, raw_title: "  " }),
    "Название не указано"
  );

  assert.equal(
    formatStationName({ station_id: "catalog-id", station_name: "Radio Name" }),
    "Radio Name"
  );
  assert.equal(
    formatStationName({ station_id: "catalog-id", station_name: null }),
    "catalog-id"
  );
  assert.equal(
    formatStationName({ station_id: "  ", station_name: "" }),
    "Станция недоступна"
  );

  assert.equal(formatListeningTime("not-a-date"), "Дата неизвестна");
  assert.equal(formatListeningTime(""), "Дата неизвестна");
  const formatted = formatListeningTime("2026-12-24T12:00:00Z");
  assert.notEqual(formatted, "Дата неизвестна");
  assert.match(formatted, /2026/);

  assert.match(
    listeningErrorMessage({ code: "rate_limited" }, "песни"),
    /Слишком частые запросы/
  );
  assert.match(
    listeningErrorMessage({ status: 429 }, "станции"),
    /Слишком частые запросы/
  );
  assert.match(
    listeningErrorMessage({ code: "service_unavailable" }, "песни"),
    /Не удалось загрузить песни/
  );
});

test("listening hook, component, cabinet navigation, and adaptive styles are wired as specified", async () => {
  const hook = await readFile(new URL("../src/useListeningPages.ts", import.meta.url), "utf8");
  const component = await readFile(
    new URL("../src/components/ListeningSongsView.tsx", import.meta.url),
    "utf8"
  );
  const centre = await readFile(
    new URL("../src/components/AccountCentre.tsx", import.meta.url),
    "utf8"
  );
  const player = await readFile(
    new URL("../src/components/PlayerDeck.tsx", import.meta.url),
    "utf8"
  );
  const sidebar = await readFile(
    new URL("../src/components/SidebarNav.tsx", import.meta.url),
    "utf8"
  );
  const footer = await readFile(
    new URL("../src/components/ListFooter.tsx", import.meta.url),
    "utf8"
  );
  const paging = await readFile(new URL("../src/listeningPaging.ts", import.meta.url), "utf8");
  const css = await readFile(new URL("../src/style.css", import.meta.url), "utf8");

  assert.match(hook, /const busy = useRef\(false\)/);
  assert.match(hook, /generation\.current \+= 1/);
  assert.match(hook, /if \(gen !== generation\.current\) return;/);
  assert.match(
    hook,
    /current\.loading \|\| current\.loadingMore \|\| !current\.hasMore \|\| busy\.current/
  );
  assert.match(hook, /listeningPageFailed\(previous, offset, message\)/);
  assert.match(hook, /state\.key === resetKey/);
  assert.match(hook, /api\.listeningSongs\(\{ stationId: filter, limit: LISTENING_PAGE_SIZE, offset \}\)/);
  assert.match(hook, /api\.listeningStations\(LISTENING_PAGE_SIZE, offset\)/);
  assert.match(hook, /\(item\) => item\.id/);
  assert.match(hook, /\(item\) => item\.station_id/);
  assert.match(paging, /export function listeningPageFailed/);
  assert.doesNotMatch(centre, /listeningSongs\(|listeningStations\(/);

  assert.match(component, />Песни</);
  assert.match(component, /ICY-метаданных/);
  assert.match(component, /Все мои/);
  assert.match(component, /По станциям/);
  assert.match(component, /Назад к станциям/);
  assert.match(component, /useListeningSongs/);
  assert.match(component, /useListeningStations/);
  assert.match(component, /role="status"/);
  assert.match(component, /role="alert"/);
  assert.match(component, /aria-live="polite"/);
  assert.match(component, /aria-pressed=/);
  assert.match(component, /observed_until === null/);
  assert.match(component, /интервал ещё открыт/);
  assert.match(component, /formatSongTitle\(song\)/);
  assert.match(component, /formatListeningTime\(song\.observed_from\)/);
  assert.match(component, /formatStationName\(station\)/);
  assert.match(component, /key=\{selectedStation\.station_id\}/);
  assert.match(component, /key=\{song\.id\}/);
  assert.match(component, /if \(next === mode\) return;/);
  assert.match(component, /Наблюдений песен пока нет/);
  assert.match(component, /Станций с наблюдениями песен пока нет/);
  assert.match(component, /У этой станции пока нет наблюдений песен/);
  assert.match(component, /ListFooter paging=\{paging\} loadingLabel="Загрузка песен…"/);
  assert.match(component, /ListFooter paging=\{paging\} loadingLabel="Загрузка станций…"/);
  assert.doesNotMatch(component, /user_id|device_id|session_id|stream_url/);

  assert.match(footer, /loadingLabel = "Загрузка станций…"/);
  assert.match(footer, /\{loadingLabel\}/);
  assert.match(footer, /Загрузка станций…/);

  assert.match(sidebar, /"songs"/);
  assert.match(sidebar, /aria-hidden="true">♪<\/span>\s*<span class="nav-label">Песни<\/span>/);
  assert.ok(sidebar.indexOf(">История<") < sidebar.indexOf(">Песни<"));
  assert.ok(sidebar.indexOf(">Песни<") < sidebar.indexOf(">Устройства<"));

  assert.match(centre, /activeTab === "songs" \?[\s\S]*?<ListeningSongsView \/>/);
  assert.match(centre, /<Header/);
  assert.match(centre, /<SidebarNav/);
  assert.match(centre, /<PlayerDeck/);
  assert.match(player, /<audio/);
  assert.match(centre, /<StationsView/);

  assert.match(css, /\.listening-view/);
  assert.match(css, /\.listening-song-row/);
  assert.match(css, /\.listening-song-title/);
  assert.match(css, /\.listening-station-btn/);
  assert.match(css, /overflow-wrap: anywhere/);
  assert.match(css, /min-width: 0/);
  assert.match(css, /grid-template-columns: repeat\(5, minmax\(0, 1fr\)\)/);
  assert.match(css, /@media \(max-width: 900px\)/);
  assert.match(css, /@media \(max-width: 760px\)/);
  assert.match(css, /@media \(max-width: 390px\)/);
  const harness = await readFile(new URL("./browser-harness.mjs", import.meta.url), "utf8");
  for (const flag of ["--stage10", "--stage10-empty", "--stage10-page-fail"]) {
    assert.match(harness, new RegExp(flag));
  }
  assert.match(harness, /\/api\/v1\/browser\/listening\//);
  assert.match(harness, /\[stage10\] listening/);
  assert.match(harness, /stage10Stations/);
  assert.match(harness, /stage10Songs/);
  assert.match(css, /:focus-visible/);
});
