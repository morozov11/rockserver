import assert from "node:assert/strict";
import test from "node:test";
import { loadRecordingModules } from "./helpers.mjs";

const { pagingModule, haModule } = await loadRecordingModules();
const { createRecordingPagerController } = pagingModule;
const {
  initialHomeAssistantState,
  unmountHomeAssistant,
  isHomeAssistantMutationBusy,
  canToggleRecording,
  beginOverviewLoad,
  finishOverviewLoad,
  startHomeAssistantMutation,
  finishHomeAssistantMutation,
  clearRecordingNotice,
  recordingPutSucceeded,
  recordingRefreshFailed,
  recordingPutFailed,
} = haModule;

const deferred = () => {
  let resolve;
  let reject;
  const promise = new Promise((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
};

test("recording pager controller enforces one in-flight request, server offsets, reset races, and error retention", async () => {
  const calls = [];
  const pending = [];
  const changes = [];
  const controller = createRecordingPagerController({
    load: (offset, key) => {
      calls.push({ offset, key });
      const request = deferred();
      pending.push(request);
      return request.promise;
    },
    keyOf: (item) => item.id,
    onChange: (state) => changes.push(state),
  });

  const first = controller.reset("all");
  assert.deepEqual(calls[0], { offset: 0, key: "all" });
  assert.equal(controller.isBusy(), true);
  assert.equal(controller.loadMore(), null, "loadMore is ignored while the first page is in flight");
  pending[0].resolve({ recordings: [{ id: "a" }, { id: "b" }], limit: 20, offset: 0, has_more: true });
  assert.equal(await first, true);
  assert.deepEqual(controller.getState().items.map((item) => item.id), ["a", "b"]);
  assert.equal(controller.getState().nextOffset, 20);
  assert.equal(controller.getState().hasMore, true);

  const second = controller.loadMore();
  assert.deepEqual(calls[1], { offset: 20, key: "all" });
  assert.equal(controller.loadMore(), null, "a second next-page click cannot start a parallel request");
  pending[1].resolve({
    recordings: [{ id: "b" }, { id: "c" }],
    limit: 20,
    offset: 20,
    has_more: true,
  });
  assert.equal(await second, true);
  assert.deepEqual(controller.getState().items.map((item) => item.id), ["a", "b", "c"]);
  assert.equal(controller.getState().nextOffset, 40);

  const failed = controller.loadMore();
  assert.deepEqual(calls[2], { offset: 40, key: "all" });
  pending[2].reject({ code: "service_unavailable", message: "secret detail" });
  assert.equal(await failed, false);
  assert.deepEqual(controller.getState().items.map((item) => item.id), ["a", "b", "c"]);
  assert.equal(controller.getState().loadingMore, false);
  assert.equal(controller.getState().hasMore, true);
  assert.match(controller.getState().moreError, /Не удалось загрузить записи/);
  assert.doesNotMatch(controller.getState().moreError, /secret detail/);

  const retried = controller.loadMore();
  assert.deepEqual(calls[3], { offset: 40, key: "all" }, "next-page retry reuses the failed offset");
  pending[3].resolve({ recordings: [{ id: "d" }], limit: 20, offset: 40, has_more: false });
  assert.equal(await retried, true);
  assert.equal(controller.getState().hasMore, false);
  assert.equal(controller.loadMore(), null, "no request is started after has_more becomes false");

  const stationA = controller.reset("station:a");
  assert.deepEqual(calls[4], { offset: 0, key: "station:a" });
  assert.equal(controller.getState().key, "station:a");
  assert.deepEqual(controller.getState().items, []);
  const stationB = controller.reset("station:b");
  assert.deepEqual(calls[5], { offset: 0, key: "station:b" });
  pending[5].resolve({ recordings: [{ id: "b1" }], limit: 20, offset: 0, has_more: false });
  assert.equal(await stationB, true);
  pending[4].resolve({ recordings: [{ id: "a1" }], limit: 20, offset: 0, has_more: false });
  assert.equal(await stationA, false, "stale station response is discarded");
  assert.equal(controller.getState().key, "station:b");
  assert.deepEqual(controller.getState().items.map((item) => item.id), ["b1"]);
  assert.equal(controller.getState().loading, false);
  assert.ok(changes.length >= 4);

  const cancelled = controller.reset("station:c");
  controller.cancel();
  assert.equal(controller.isBusy(), false);
  pending[6].resolve({ recordings: [{ id: "c1" }], limit: 20, offset: 0, has_more: false });
  assert.equal(await cancelled, false, "cancelled in-flight response is ignored");
  assert.deepEqual(controller.getState().items, []);
  assert.equal(controller.getState().loading, true);
});

const makeRecording = (overrides = {}) => ({
  enabled: false,
  bridge_online: true,
  capabilities: ["passthrough", "ogg_transcode"],
  ready: false,
  reason: "disabled",
  ...overrides,
});
const makeOverview = (recording = makeRecording()) => ({
  connected: true,
  online: true,
  allowed_sensors: [],
  weather_entity: null,
  sensors: [],
  weather: null,
  recording,
});

test("card state mutually excludes busy and recordingBusy and guards toggle/loading states", () => {
  let state = initialHomeAssistantState();
  assert.equal(state.mounted, true);
  assert.equal(state.loading, true, "the first render starts in loading state");
  assert.equal(state.data, null);
  assert.equal(canToggleRecording(state), false, "toggle waits for the overview");
  assert.equal(startHomeAssistantMutation(state, "general"), null, "initial loading blocks mutations");

  const firstLoad = beginOverviewLoad(state, false);
  state = firstLoad.state;
  assert.equal(firstLoad.seq, 1);
  assert.equal(state.loading, true);
  assert.equal(canToggleRecording(state), false);

  const loaded = finishOverviewLoad(state, firstLoad.seq, makeOverview(), false);
  state = loaded.state;
  assert.equal(loaded.outcome, "ok");
  assert.equal(state.loading, false);
  assert.equal(canToggleRecording(state), true);

  const general = startHomeAssistantMutation(state, "general");
  assert.notEqual(general, null);
  assert.equal(general.busy, true);
  assert.equal(isHomeAssistantMutationBusy(general), true);
  assert.equal(startHomeAssistantMutation(general, "recording"), null, "recording cannot start with busy");
  assert.equal(canToggleRecording(general), false);
  const afterGeneral = finishHomeAssistantMutation(general, "general");
  assert.equal(afterGeneral.busy, false);
  assert.equal(isHomeAssistantMutationBusy(afterGeneral), false);

  const recording = startHomeAssistantMutation(afterGeneral, "recording");
  assert.notEqual(recording, null);
  assert.equal(recording.recordingBusy, true);
  assert.equal(isHomeAssistantMutationBusy(recording), true);
  assert.equal(startHomeAssistantMutation(recording, "general"), null, "general mutation cannot start while recording saves");
  assert.equal(canToggleRecording(recording), false);
  const afterRecording = finishHomeAssistantMutation(recording, "recording");
  assert.equal(afterRecording.recordingBusy, false);
  assert.equal(canToggleRecording(afterRecording), true);

  const disconnected = { ...afterRecording, data: makeOverview(makeRecording({ enabled: false, reason: "integration_not_connected" })) };
  disconnected.data.connected = false;
  assert.equal(canToggleRecording(disconnected), false);
  const storeDown = { ...afterRecording, data: makeOverview(makeRecording({ reason: "store_unavailable" })) };
  assert.equal(canToggleRecording(storeDown), false);
  const errored = { ...afterRecording, error: true };
  assert.equal(canToggleRecording(errored), false);
  const loading = { ...afterRecording, loading: true };
  assert.equal(canToggleRecording(loading), false);
});

test("card state keeps loading/latest responses correct across silent and normal load overlap", () => {
  let state = initialHomeAssistantState();
  const a = beginOverviewLoad(state, false);
  state = a.state;
  assert.equal(state.loading, true);
  const b = beginOverviewLoad(state, true);
  state = b.state;
  assert.equal(state.loading, true, "silent load keeps an already shown loading state");
  const staleA = finishOverviewLoad(state, a.seq, makeOverview(makeRecording()), false);
  assert.equal(staleA.outcome, "superseded");
  assert.equal(staleA.state, state, "superseded response does not touch state");
  assert.equal(state.loading, true);
  const latestB = finishOverviewLoad(staleA.state, b.seq, makeOverview(), true);
  assert.equal(latestB.outcome, "ok");
  assert.equal(latestB.state.loading, false, "latest silent response clears loading");
  state = latestB.state;

  const silent = beginOverviewLoad(state, true);
  assert.equal(silent.state.loading, false);
  const normal = beginOverviewLoad(silent.state, false);
  assert.equal(normal.state.loading, true);
  const staleSilent = finishOverviewLoad(normal.state, silent.seq, makeOverview(), true);
  assert.equal(staleSilent.outcome, "superseded");
  assert.equal(staleSilent.state, normal.state);
  const latestNormal = finishOverviewLoad(staleSilent.state, normal.seq, makeOverview(), false);
  assert.equal(latestNormal.outcome, "ok");
  assert.equal(latestNormal.state.loading, false);

  const silentFail = beginOverviewLoad(latestNormal.state, true);
  const failedSilent = finishOverviewLoad(silentFail.state, silentFail.seq, null, true);
  assert.equal(failedSilent.outcome, "failed");
  assert.equal(failedSilent.state.loading, false);
  assert.equal(failedSilent.state.error, false, "silent failure keeps the previous card view");
  assert.notEqual(failedSilent.state.data, null);

  const normalFail = beginOverviewLoad(failedSilent.state, false);
  const failedNormal = finishOverviewLoad(normalFail.state, normalFail.seq, null, false);
  assert.equal(failedNormal.outcome, "failed");
  assert.equal(failedNormal.state.loading, false);
  assert.equal(failedNormal.state.error, true);
});

test("card recording PUT state keeps success confirmation across superseded refresh and reports refresh/PUT failures", () => {
  let state = finishOverviewLoad(
    beginOverviewLoad(initialHomeAssistantState(), false).state,
    1,
    makeOverview(),
    false
  ).state;
  state = finishHomeAssistantMutation(startHomeAssistantMutation(state, "recording"), "recording");

  let put = startHomeAssistantMutation(state, "recording");
  assert.equal(put.recordingNotice, null);
  put = recordingPutSucceeded(put, true, true);
  assert.equal(put.data.recording.enabled, true);
  assert.equal(put.data.recording.ready, true);
  assert.equal(put.data.recording.reason, null);
  assert.equal(put.recordingNotice.tone, "status");
  assert.match(put.recordingNotice.text, /Сохранение треков включено/);

  const silent = beginOverviewLoad(put, true);
  const normal = beginOverviewLoad(silent.state, false);
  const superseded = finishOverviewLoad(normal.state, silent.seq, makeOverview(), true);
  assert.equal(superseded.outcome, "superseded");
  assert.equal(superseded.state.recordingNotice.tone, "status", "superseded silent refresh keeps PUT success");
  assert.match(superseded.state.recordingNotice.text, /включено/);
  const normalDone = finishOverviewLoad(superseded.state, normal.seq, makeOverview(makeRecording({ enabled: true, ready: true, reason: null })), false);
  assert.equal(normalDone.outcome, "ok");
  assert.equal(normalDone.state.recordingNotice.tone, "status");

  let refreshFailure = startHomeAssistantMutation(state, "recording");
  refreshFailure = recordingPutSucceeded(refreshFailure, true, true);
  const silentFailStart = beginOverviewLoad(refreshFailure, true);
  const silentFailed = finishOverviewLoad(silentFailStart.state, silentFailStart.seq, null, true);
  assert.equal(silentFailed.outcome, "failed");
  refreshFailure = recordingRefreshFailed(silentFailed.state);
  assert.equal(refreshFailure.recordingNotice.tone, "alert");
  assert.match(refreshFailure.recordingNotice.text, /Настройка сохранена, но не удалось обновить статус/);

  let putFailure = startHomeAssistantMutation(state, "recording");
  putFailure = clearRecordingNotice(recordingPutSucceeded(putFailure, true, true));
  assert.equal(putFailure.recordingNotice, null);
  const failedPut = recordingPutFailed(putFailure, {
    code: "server_unavailable",
    message: "raw detail",
    request_id: "secret-request",
  });
  assert.equal(failedPut.data, putFailure.data, "failed PUT keeps the previous server data");
  assert.equal(failedPut.recordingNotice.tone, "alert");
  assert.match(failedPut.recordingNotice.text, /временно недоступен/);
  assert.doesNotMatch(failedPut.recordingNotice.text, /raw detail|secret-request/);
});

test("card state ignores late responses and mutations after unmount", () => {
  let state = initialHomeAssistantState();
  const started = beginOverviewLoad(state, false);
  state = started.state;
  assert.equal(state.loading, true);
  const unmounted = unmountHomeAssistant(state);
  assert.equal(unmounted.mounted, false);
  const late = finishOverviewLoad(unmounted, started.seq, makeOverview(), false);
  assert.equal(late.outcome, "superseded");
  assert.equal(late.state, unmounted);
  assert.equal(late.state.loading, true, "unmounted state is not mutated by late responses");
  assert.equal(beginOverviewLoad(unmounted, false).state, unmounted);
  assert.equal(beginOverviewLoad(unmounted, false).seq, -1);
  assert.equal(startHomeAssistantMutation(unmounted, "recording"), null);
  assert.equal(recordingPutSucceeded(unmounted, true, true), unmounted);
  assert.equal(recordingPutFailed(unmounted, { code: "server_unavailable" }), unmounted);
  assert.equal(recordingRefreshFailed(unmounted), unmounted);
  assert.equal(finishHomeAssistantMutation(unmounted, "recording"), unmounted);
  assert.equal(clearRecordingNotice(unmounted), unmounted);
});
