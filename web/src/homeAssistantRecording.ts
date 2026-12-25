import type { HaOverview, RecordingStatus } from "./api";

/** Explains every server recording status reason in owner-facing Russian copy. */
export function recordingReasonHint(status: RecordingStatus): string {
  switch (status.reason) {
    case "store_unavailable":
      return "Хранилище записей недоступно. Настройка не прочитана; попробуйте обновить показания позже.";
    case "integration_not_connected":
      return "Home Assistant не подключён к аккаунту. Получите ключ и подключите RockServer Bridge в HA.";
    case "disabled":
      return "Запись выключена. Включите переключатель — треки будут сохраняться во время прослушивания через RockServer при подключённом HA.";
    case "bridge_offline":
      return "Нет связи с Home Assistant. Настройка сохранится, но запись пойдёт только после подключения бриджа HA.";
    case "capability_missing":
      return "Бридж Home Assistant не поддерживает запись файлов в медиатеку. Обновите компонент RockServer Bridge в HA.";
    case null:
      return status.ready
        ? "Запись готова: завершённые треки сохраняются в папку медиатеки Home Assistant (по умолчанию /media/rockserver)."
        : "Запись ещё не готова. Проверьте подключение Home Assistant.";
    default:
      return "Состояние записи неизвестно. Обновите показания.";
  }
}

/** Describes the MP3/AAC passthrough capability without implying it works offline. */
export function recordingPassthroughHint(status: RecordingStatus): string {
  if (!status.bridge_online) return "неизвестно (бридж не в сети)";
  return status.capabilities.includes("passthrough")
    ? "без перекодирования"
    : "недоступно (бридж не поддерживает запись)";
}

/** Describes the OGG/Opus HA-transcoder capability and its ffmpeg requirement. */
export function recordingOggTranscodeHint(status: RecordingStatus): string {
  if (!status.bridge_online) return "неизвестно (бридж не в сети)";
  return status.capabilities.includes("ogg_transcode")
    ? "MP3 192 kbps через ffmpeg в HA"
    : "недоступно (нужен рабочий ffmpeg и поддерживающий бридж HA)";
}

/**
 * Recomputes the derived readiness fields after a successful setting change so the UI
 * stays internally consistent even if the follow-up overview refresh fails.
 */
export function recordingStatusWithEnabled(
  status: RecordingStatus,
  enabled: boolean,
  connected: boolean
): RecordingStatus {
  if (status.reason === "store_unavailable") {
    return { ...status, enabled: false, ready: false };
  }
  const hasPassthrough = status.capabilities.includes("passthrough");
  const ready = connected && status.bridge_online && enabled && hasPassthrough;
  const reason: RecordingStatus["reason"] = !connected
    ? "integration_not_connected"
    : !enabled
      ? "disabled"
      : !status.bridge_online
        ? "bridge_offline"
        : !hasPassthrough
          ? "capability_missing"
          : null;
  return { ...status, enabled, ready, reason };
}

/** Maps HA recording-setting mutation failures to fixed safe copy without server details. */
export function recordingToggleErrorMessage(error: unknown): string {
  const code = (error as { code?: string } | null)?.code;
  if (code === "authentication_required" || code === "csrf_failed")
    return "Сессия кабинета устарела. Обновите страницу, войдите снова и повторите.";
  if (code === "untrusted_request")
    return "Запрос отклонён: откройте кабинет по доверенному HTTPS-адресу и повторите.";
  if (code === "integration_not_found")
    return "Home Assistant не подключён к аккаунту. Подключите его и повторите.";
  if (code === "integration_unavailable" || code === "auth_unavailable" || code === "server_unavailable")
    return "Сервис временно недоступен. Попробуйте ещё раз позже.";
  return "Не удалось сохранить настройку. Попробуйте ещё раз.";
}

/** Notice shown under the recording switch with semantic tone. */
export type RecordingNotice = { tone: "status" | "alert"; text: string };
/** Result of one overview load attempt relative to the latest request. */
export type OverviewLoadOutcome = "ok" | "failed" | "superseded";
/** Mutually exclusive mutation kinds on the Home Assistant card. */
export type HomeAssistantMutationKind = "general" | "recording";

/** Pure UI state of the Home Assistant card overview and mutations. */
export interface HomeAssistantState {
  mounted: boolean;
  loadSeq: number;
  loading: boolean;
  error: boolean;
  data: HaOverview | null;
  busy: boolean;
  recordingBusy: boolean;
  recordingNotice: RecordingNotice | null;
}

/** Builds the initial mounted card state before the first overview request. */
export function initialHomeAssistantState(): HomeAssistantState {
  return {
    mounted: true,
    loadSeq: 0,
    loading: true,
    error: false,
    data: null,
    busy: false,
    recordingBusy: false,
    recordingNotice: null,
  };
}

/** Marks the card unmounted so late responses and transitions become no-ops. */
export function unmountHomeAssistant(state: HomeAssistantState): HomeAssistantState {
  return state.mounted ? { ...state, mounted: false } : state;
}

/** True while any HA mutation (settings, credential, revoke or recording) is in flight. */
export function isHomeAssistantMutationBusy(state: HomeAssistantState): boolean {
  return state.busy || state.recordingBusy;
}

/** Whether the recording switch may start a new PUT in the current state. */
export function canToggleRecording(state: HomeAssistantState): boolean {
  return (
    state.mounted &&
    !state.loading &&
    !state.error &&
    !state.busy &&
    !state.recordingBusy &&
    Boolean(state.data?.connected) &&
    state.data?.recording?.reason !== "store_unavailable"
  );
}

/**
 * Starts an overview request. Normal loads show the loading indicator immediately;
 * silent refreshes keep the current view but become the latest sequence owner so
 * their completion always releases any pending loading indicator.
 */
export function beginOverviewLoad(
  state: HomeAssistantState,
  silent: boolean
): { state: HomeAssistantState; seq: number } {
  if (!state.mounted) return { state, seq: -1 };
  const seq = state.loadSeq + 1;
  return {
    state: {
      ...state,
      loadSeq: seq,
      loading: silent ? state.loading : true,
      error: silent ? state.error : false,
    },
    seq,
  };
}

/**
 * Applies the response of the latest overview request. Superseded or unmounted
 * requests leave state untouched; the latest request always clears `loading`.
 */
export function finishOverviewLoad(
  state: HomeAssistantState,
  seq: number,
  overview: HaOverview | null,
  silent: boolean
): { state: HomeAssistantState; outcome: OverviewLoadOutcome } {
  if (!state.mounted || seq !== state.loadSeq) return { state, outcome: "superseded" };
  if (overview) {
    return {
      state: { ...state, data: overview, loading: false, error: false },
      outcome: "ok",
    };
  }
  return {
    state: { ...state, loading: false, error: silent ? state.error : true },
    outcome: "failed",
  };
}

/** Starts a mutation only when no other HA mutation is in flight. */
export function startHomeAssistantMutation(
  state: HomeAssistantState,
  kind: HomeAssistantMutationKind
): HomeAssistantState | null {
  if (!state.mounted || state.loading || state.busy || state.recordingBusy) return null;
  if (kind === "recording") {
    return { ...state, recordingBusy: true, recordingNotice: null };
  }
  return { ...state, busy: true };
}

/** Releases the mutation lock for the given kind. */
export function finishHomeAssistantMutation(
  state: HomeAssistantState,
  kind: HomeAssistantMutationKind
): HomeAssistantState {
  if (!state.mounted) return state;
  if (kind === "recording") return { ...state, recordingBusy: false };
  return { ...state, busy: false };
}

/** Clears the recording notice without touching other card state. */
export function clearRecordingNotice(state: HomeAssistantState): HomeAssistantState {
  if (!state.mounted || state.recordingNotice === null) return state;
  return { ...state, recordingNotice: null };
}

/** Applies a successful PUT locally and immediately confirms success to the owner. */
export function recordingPutSucceeded(
  state: HomeAssistantState,
  enabled: boolean,
  connected: boolean
): HomeAssistantState {
  if (!state.mounted || !state.data) return state;
  return {
    ...state,
    data: {
      ...state.data,
      recording: recordingStatusWithEnabled(state.data.recording, enabled, connected),
    },
    recordingNotice: {
      tone: "status",
      text: enabled ? "Сохранение треков включено." : "Сохранение треков выключено.",
    },
  };
}

/** Replaces the confirmation when the post-PUT silent refresh fails. */
export function recordingRefreshFailed(state: HomeAssistantState): HomeAssistantState {
  if (!state.mounted) return state;
  return {
    ...state,
    recordingNotice: {
      tone: "alert",
      text: "Настройка сохранена, но не удалось обновить статус. Нажмите «Обновить показания».",
    },
  };
}

/** Shows a fixed safe message for a failed recording PUT without server details. */
export function recordingPutFailed(state: HomeAssistantState, error: unknown): HomeAssistantState {
  if (!state.mounted) return state;
  return {
    ...state,
    recordingNotice: { tone: "alert", text: recordingToggleErrorMessage(error) },
  };
}
