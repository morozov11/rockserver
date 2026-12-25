import assert from "node:assert/strict";
import test from "node:test";
import { readFile } from "node:fs/promises";
import { createRecordingFixtures } from "../recordings-harness.mjs";

test("recordings UI wiring, navigation, accessibility, playback boundary, and adaptive styles", async () => {
  const api = await readFile(new URL("../../src/api.ts", import.meta.url), "utf8");
  const hook = await readFile(new URL("../../src/useRecordingPages.ts", import.meta.url), "utf8");
  const view = await readFile(new URL("../../src/components/RecordingsView.tsx", import.meta.url), "utf8");
  const ha = await readFile(new URL("../../src/components/HomeAssistantCard.tsx", import.meta.url), "utf8");
  const haHelpers = await readFile(new URL("../../src/homeAssistantRecording.ts", import.meta.url), "utf8");
  const sidebar = await readFile(new URL("../../src/components/SidebarNav.tsx", import.meta.url), "utf8");
  const centre = await readFile(new URL("../../src/components/AccountCentre.tsx", import.meta.url), "utf8");
  const devices = await readFile(new URL("../../src/components/DevicesView.tsx", import.meta.url), "utf8");
  const player = await readFile(new URL("../../src/components/PlayerDeck.tsx", import.meta.url), "utf8");
  const css = await readFile(new URL("../../src/style.css", import.meta.url), "utf8");
  const recordingsCss = await readFile(new URL("../../src/recordings.css", import.meta.url), "utf8");
  const paging = await readFile(new URL("../../src/recordingPaging.ts", import.meta.url), "utf8");

  assert.match(api, /export type RecordingItem = \{ id: string; station_id: string; station_name: string \| null; raw_title: string; artist: string \| null; title: string \| null; storage_mode: "passthrough" \| "ogg_transcode"; source_codec: "mp3" \| "aac" \| "vorbis" \| "opus"; format: "mp3" \| "aac"; mime: "audio\/mpeg" \| "audio\/aac"; bitrate_bps: number; recorded_at: string; duration_ms: number; byte_size: number; relative_path: string \}/);
  assert.match(api, /export type RecordingsPage = \{ recordings: RecordingItem\[\]; limit: number; offset: number; has_more: boolean \}/);
  assert.match(api, /export type RecordingStatus = \{ enabled: boolean; bridge_online: boolean; capabilities: RecordingCapability\[\]; ready: boolean; reason:/);
  assert.match(api, /recording: RecordingStatus/);
  assert.match(api, /listRecordings\(\{ stationId, limit = 20, offset = 0 \}/);
  assert.match(api, /\/api\/v1\/browser\/recordings\?\$\{params\}/);
  assert.match(api, /setHomeAssistantRecording\(enabled: boolean, csrfToken: string\)/);
  assert.match(api, /"\/api\/v1\/browser\/home-assistant\/recording", \{ method: "PUT", headers: \{ "X-CSRF-Token": csrfToken \}, body: JSON\.stringify\(\{ enabled \}\) \}/);
  assert.doesNotMatch(api, /sha256/);

  assert.match(paging, /export function createRecordingPagerController/);
  assert.match(paging, /const generation = 0|let generation = 0/);
  assert.match(paging, /if \(gen !== generation\) return false;/);
  assert.match(paging, /state\.loading \|\| state\.loadingMore \|\| !state\.hasMore \|\| busy/);
  assert.match(paging, /recordingPageFailed\(state, offset, recordingErrorMessage\(error\)\)/);
  assert.match(paging, /nextOffset = requestedOffset \+ serverLimit/);
  assert.match(hook, /createRecordingPagerController<RecordingItem>/);
  assert.match(hook, /api\.listRecordings\(\{/);
  assert.match(hook, /key === "all" \? undefined : key\.slice\("station:"\.length\)/);
  assert.match(hook, /\(item\) => item\.id/);
  assert.match(hook, /void controller\.reset\(resetKey\)/);
  assert.match(hook, /controller\.cancel\(\)/);
  assert.match(hook, /controllerRef\.current\?\.loadMore\(\)/);
  assert.match(hook, /controllerRef\.current\?\.isBusy\(\)/);
  assert.match(hook, /state\.key === resetKey \? state : recordingPagerReset<RecordingItem>\(resetKey\)/);

  assert.match(view, />Записи</);
  assert.match(view, /HA Media Browser/);
  assert.match(view, /\/media\/rockserver/);
  assert.match(view, /по умолчанию/);
  assert.match(view, /useRecordingPages/);
  assert.match(view, /Загружаем записи…/);
  assert.match(view, /role="status"/);
  assert.match(view, /role="alert"/);
  assert.match(view, /Записей пока нет/);
  assert.match(view, /Повторить/);
  assert.match(view, /Обновить/);
  assert.match(view, /ListFooter paging=\{paging\} loadingLabel="Загрузка записей…"/);
  assert.match(view, /key=\{recording\.id\}/);
  assert.match(view, /formatRecordingTitle\(recording\)/);
  assert.match(view, /formatRecordingStation\(recording\)/);
  assert.match(view, /formatRecordingDate\(recording\.recorded_at\)/);
  assert.match(view, /formatRecordingDuration\(recording\.duration_ms\)/);
  assert.match(view, /formatRecordingSize\(recording\.byte_size\)/);
  assert.match(view, /formatRecordingFormat\(recording\)/);
  assert.doesNotMatch(view, /<audio|new Audio|\.play\(\)|sha256|relative_path|user_id|device_id|session_id|showModal|<video|"passthrough"/);

  assert.match(ha, /role="switch"/);
  assert.match(ha, /aria-checked=\{data\.recording\.enabled\}/);
  assert.match(ha, /aria-label="Сохранять треки"/);
  assert.match(ha, /aria-disabled=\{toggleBlocked\}/);
  assert.match(ha, /aria-busy=\{state\.recordingBusy\}/);
  assert.match(ha, /role="group" aria-label="Сохранение треков"/);
  assert.match(ha, /Сохранять треки/);
  assert.match(ha, /HA Media Browser/);
  assert.match(ha, /по умолчанию/);
  assert.match(ha, /\/media\/rockserver/);
  assert.match(ha, /ffmpeg/);
  assert.match(ha, /поддерживает транскодер/);
  assert.match(ha, /api\.setHomeAssistantRecording\(next, csrf\)/);
  assert.match(ha, /canToggleRecording\(stateRef\.current\)/);
  assert.match(ha, /startHomeAssistantMutation\(stateRef\.current, kind\)/);
  assert.match(ha, /finishHomeAssistantMutation\(current, kind\)/);
  assert.match(ha, /beginOverviewLoad\(stateRef\.current, silent\)/);
  assert.match(ha, /finishOverviewLoad\(stateRef\.current, started\.seq/);
  assert.match(ha, /recordingPutSucceeded\(current, next, connected\)/);
  assert.match(ha, /recordingPutFailed\(current, caught\)/);
  assert.match(ha, /recordingRefreshFailed/);
  assert.match(ha, /isHomeAssistantMutationBusy\(current\)/);
  assert.match(ha, /unmountHomeAssistant\(stateRef\.current\)/);
  assert.match(ha, /const ifMounted = \(update: \(\) => void\) => \{/);
  assert.match(ha, /ifMounted\(\(\) => setCredential\(response\.credential\)\)/);
  assert.equal((ha.match(/ifMounted\(\(\) => setMessage/g) ?? []).length >= 3, true);
  assert.match(ha, /recordingPassthroughHint\(data\.recording\)/);
  assert.match(ha, /recordingOggTranscodeHint\(data\.recording\)/);
  assert.match(ha, /recordingReasonHint\(data\.recording\)/);
  assert.match(ha, /role=\{state\.recordingNotice\.tone\}/);
  assert.match(ha, /data\.recording\.bridge_online/);
  assert.match(ha, /data\.recording\.ready/);
  assert.match(haHelpers, /recordingReasonHint/);
  assert.match(haHelpers, /recordingStatusWithEnabled/);
  assert.match(haHelpers, /recordingToggleErrorMessage/);
  assert.match(haHelpers, /store_unavailable/);
  assert.match(haHelpers, /integration_not_connected/);
  assert.match(haHelpers, /bridge_offline/);
  assert.match(haHelpers, /capability_missing/);
  assert.match(haHelpers, /startHomeAssistantMutation/);
  assert.match(haHelpers, /finishOverviewLoad/);
  assert.match(haHelpers, /recordingPutSucceeded/);
  assert.match(haHelpers, /recordingPutFailed/);
  assert.match(haHelpers, /unmountHomeAssistant/);
  assert.doesNotMatch(haHelpers, /\.details|request_id|error\.message|caught\.message/);

  assert.match(sidebar, /export type NavTab = "stations" \| "favorites" \| "history" \| "songs" \| "recordings" \| "devices"/);
  assert.match(sidebar, /<span class="nav-icon" aria-hidden="true">⏺<\/span>\s*<span class="nav-label">Записи<\/span>/);
  assert.ok(sidebar.indexOf(">Песни<") < sidebar.indexOf(">Записи<"));
  assert.ok(sidebar.indexOf(">Записи<") < sidebar.indexOf(">Устройства<"));
  assert.match(centre, /activeTab === "songs" \?[\s\S]*?<ListeningSongsView \/>/);
  assert.match(centre, /activeTab === "recordings" \?[\s\S]*?<RecordingsView \/>/);
  assert.match(centre, /<DevicesView/);
  assert.match(centre, /<Header/);
  assert.match(centre, /<SidebarNav/);
  assert.match(centre, /<PlayerDeck/);
  assert.match(devices, /<HomeAssistantCard csrf=\{csrf\}\s*\/>/);
  assert.equal((player.match(/<audio\b/g) ?? []).length, 2, "only PlayerDeck owns the single audio node");

  assert.match(css, /@import "\.\/recordings\.css";/);
  assert.match(recordingsCss, /\.recordings-view/);
  assert.match(recordingsCss, /\.recording-row/);
  assert.match(recordingsCss, /\.recording-format-badge/);
  assert.match(recordingsCss, /\.deck-panel\.recordings-error-panel\s*\{[^}]*background:[^}]*border-color:/);
  assert.match(recordingsCss, /\.ha-recording-panel/);
  assert.match(recordingsCss, /\.ha-recording-switch/);
  assert.match(recordingsCss, /\.ha-recording-switch\.on/);
  assert.match(recordingsCss, /\.ha-recording-switch\[aria-disabled="true"\]/);
  assert.doesNotMatch(recordingsCss, /\.ha-recording-switch:focus-visible/);
  assert.doesNotMatch(recordingsCss, /\.recording-format-badge\.passthrough/);
  assert.match(css, /button:focus-visible/);
  assert.match(css, /@media \(max-width: 900px\)/);
  assert.match(recordingsCss, /@media \(max-width: 900px\)[\s\S]*\.recording-row/);
  assert.match(css, /@media \(max-width: 760px\)/);
  assert.match(recordingsCss, /@media \(max-width: 760px\)[\s\S]*\.recordings-banner/);
  assert.match(css, /@media \(max-width: 390px\)/);
  assert.match(recordingsCss, /@media \(max-width: 390px\)[\s\S]*\.recording-row/);
  assert.match(recordingsCss, /overflow-wrap: anywhere/);
  assert.match(recordingsCss, /min-width: 0/);
  assert.equal((css.match(/grid-template-columns: repeat\(6, minmax\(0, 1fr\)\)/g) ?? []).length >= 2, true);
});

test("stage 11 harness fixtures enforce CSRF/JSON/PUT shape and pagination states deterministically", async () => {
  const originalLog = console.log;
  const logs = [];
  console.log = (...args) => logs.push(args.join(" "));
  const run = async (fixtures, method, url, { body, headers = {} } = {}) => {
    let status = 0;
    let payload = "";
    const response = {
      writeHead(code) { status = code; },
      end(data = "") { payload = String(data); },
    };
    const request = {
      method,
      headers,
      async *[Symbol.asyncIterator]() {
        if (body !== undefined) yield Buffer.from(body);
      },
    };
    await fixtures.handle(request, response, url);
    return { status, payload: payload ? JSON.parse(payload) : null };
  };
  try {
    const fixtures = createRecordingFixtures();
    const overview = await run(fixtures, "GET", "/api/v1/browser/home-assistant");
    assert.equal(overview.status, 200);
    assert.equal(overview.payload.recording.enabled, false);
    assert.equal(overview.payload.recording.reason, "disabled");
    assert.deepEqual(overview.payload.recording.capabilities, ["passthrough", "ogg_transcode"]);

    const page = await run(fixtures, "GET", "/api/v1/browser/recordings?limit=20&offset=0");
    assert.equal(page.status, 200);
    assert.equal(page.payload.recordings.length, 20);
    assert.equal(page.payload.has_more, true);
    assert.equal(page.payload.recordings[0].storage_mode, "ogg_transcode");
    const unknown = await run(fixtures, "GET", "/api/v1/browser/recordings?limit=20&offset=0&extra=1");
    assert.equal(unknown.status, 400);

    const badCsrf = await run(fixtures, "PUT", "/api/v1/browser/home-assistant/recording", {
      body: '{"enabled":true}',
      headers: { "x-csrf-token": "wrong", "content-type": "application/json" },
    });
    assert.equal(badCsrf.status, 403);
    const badType = await run(fixtures, "PUT", "/api/v1/browser/home-assistant/recording", {
      body: '{"enabled":true}',
      headers: { "x-csrf-token": "test-csrf", "content-type": "text/plain" },
    });
    assert.equal(badType.status, 400);
    const badBody = await run(fixtures, "PUT", "/api/v1/browser/home-assistant/recording", {
      body: '{"enabled":true,"extra":1}',
      headers: { "x-csrf-token": "test-csrf", "content-type": "application/json; charset=utf-8" },
    });
    assert.equal(badBody.status, 400);
    const saved = await run(fixtures, "PUT", "/api/v1/browser/home-assistant/recording", {
      body: '{"enabled":true}',
      headers: { "x-csrf-token": "test-csrf", "content-type": "application/json; charset=utf-8" },
    });
    assert.equal(saved.status, 204);
    const after = await run(fixtures, "GET", "/api/v1/browser/home-assistant");
    assert.equal(after.payload.recording.enabled, true);
    assert.equal(after.payload.recording.ready, true);
    assert.equal(after.payload.recording.reason, null);
    assert.ok(logs.some((line) => line.includes("[stage11] recording setting")));
    assert.ok(logs.some((line) => line.includes("[stage11] recordings")));

    const failFixtures = createRecordingFixtures({ recordingFail: true, pageFail: true });
    const failedPut = await run(failFixtures, "PUT", "/api/v1/browser/home-assistant/recording", {
      body: '{"enabled":true}',
      headers: { "x-csrf-token": "test-csrf", "content-type": "application/json" },
    });
    assert.equal(failedPut.status, 503);
    const retriedPut = await run(failFixtures, "PUT", "/api/v1/browser/home-assistant/recording", {
      body: '{"enabled":true}',
      headers: { "x-csrf-token": "test-csrf", "content-type": "application/json" },
    });
    assert.equal(retriedPut.status, 204);
    const failedPage = await run(failFixtures, "GET", "/api/v1/browser/recordings?limit=20&offset=20");
    assert.equal(failedPage.status, 503);
    const retriedPage = await run(failFixtures, "GET", "/api/v1/browser/recordings?limit=20&offset=20");
    assert.equal(retriedPage.status, 200);
    assert.equal(retriedPage.payload.offset, 20);

    const offlineFixtures = createRecordingFixtures({ recordingOffline: true });
    const offline = await run(offlineFixtures, "GET", "/api/v1/browser/home-assistant");
    assert.equal(offline.payload.recording.bridge_online, false);
    assert.deepEqual(offline.payload.recording.capabilities, []);
    const offlinePut = await run(offlineFixtures, "PUT", "/api/v1/browser/home-assistant/recording", {
      body: '{"enabled":true}',
      headers: { "x-csrf-token": "test-csrf", "content-type": "application/json" },
    });
    assert.equal(offlinePut.status, 204);
    const offlineAfter = await run(offlineFixtures, "GET", "/api/v1/browser/home-assistant");
    assert.equal(offlineAfter.payload.recording.reason, "bridge_offline");

    const storeFixtures = createRecordingFixtures({ recordingStoreUnavailable: true });
    const storeOverview = await run(storeFixtures, "GET", "/api/v1/browser/home-assistant");
    assert.equal(storeOverview.payload.recording.reason, "store_unavailable");
    assert.equal(storeOverview.payload.recording.ready, false);
    const storePut = await run(storeFixtures, "PUT", "/api/v1/browser/home-assistant/recording", {
      body: '{"enabled":true}',
      headers: { "x-csrf-token": "test-csrf", "content-type": "application/json" },
    });
    assert.equal(storePut.status, 503);

    const emptyFixtures = createRecordingFixtures({ empty: true });
    const emptyPage = await run(emptyFixtures, "GET", "/api/v1/browser/recordings?limit=20&offset=0");
    assert.deepEqual(emptyPage.payload.recordings, []);
    assert.equal(emptyPage.payload.has_more, false);
  } finally {
    console.log = originalLog;
  }
});
