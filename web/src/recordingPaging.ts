import type { RecordingsPage, RecordingItem } from "./api";

/** Page size requested from the owner-scoped recordings endpoint. */
export const RECORDING_PAGE_SIZE = 20;
/** Maximum offset accepted by the recordings endpoint. */
export const MAX_RECORDING_OFFSET = 10_000;

/** Accumulated state of one recordings page list. */
export interface RecordingPagerState<T> {
  /** Active reset key (for example the selected station identifier). */
  key: string;
  items: T[];
  loading: boolean;
  loadingMore: boolean;
  error: string;
  moreError: string;
  hasMore: boolean;
  /** Offset requested for the next page, counted in server page sizes. */
  nextOffset: number;
}

/** Builds an empty idle pager state. */
export function initialRecordingPagerState<T>(key = ""): RecordingPagerState<T> {
  return {
    key,
    items: [],
    loading: false,
    loadingMore: false,
    error: "",
    moreError: "",
    hasMore: false,
    nextOffset: 0,
  };
}

/** Builds a fresh loading state for a new query or station, dropping previous rows. */
export function recordingPagerReset<T>(key: string): RecordingPagerState<T> {
  return { ...initialRecordingPagerState<T>(key), loading: true };
}

/**
 * Merges one recordings page into the accumulated list and advances the next offset by
 * the server-reported page limit. Duplicate ids are ignored, and an empty page always
 * ends paging even when `has_more` claims otherwise.
 */
export function mergeRecordingPage<T>(
  current: T[],
  response: Pick<RecordingsPage, "limit" | "has_more"> & { recordings?: T[] },
  requestedOffset: number,
  keyOf: (item: T) => string
): { items: T[]; nextOffset: number; hasMore: boolean } {
  const page = Array.isArray(response.recordings) ? response.recordings : [];
  const seen = new Set(current.map((item) => keyOf(item)));
  const added = page.filter((item) => {
    const key = keyOf(item);
    if (seen.has(key)) return false;
    seen.add(key);
    return true;
  });
  const reportedLimit = Number(response.limit);
  const serverLimit =
    Number.isFinite(reportedLimit) && reportedLimit > 0
      ? Math.trunc(reportedLimit)
      : page.length || RECORDING_PAGE_SIZE;
  const nextOffset = requestedOffset + serverLimit;
  let hasMore = Boolean(response.has_more);
  if (page.length === 0) hasMore = false;
  if (nextOffset > MAX_RECORDING_OFFSET) hasMore = false;
  return { items: [...current, ...added], nextOffset, hasMore };
}

/** Applies a successful page response to the pager state. */
export function recordingPageLoaded<T>(
  state: RecordingPagerState<T>,
  response: Pick<RecordingsPage, "limit" | "has_more"> & { recordings?: T[] },
  requestedOffset: number,
  keyOf: (item: T) => string
): RecordingPagerState<T> {
  const merged = mergeRecordingPage(state.items, response, requestedOffset, keyOf);
  return {
    ...state,
    items: merged.items,
    loading: false,
    loadingMore: false,
    error: "",
    moreError: "",
    hasMore: merged.hasMore,
    nextOffset: merged.nextOffset,
  };
}

/**
 * Applies a failed page request. A failed first page reports the banner error;
 * a failed next page keeps every already shown row and exposes `moreError` for retry.
 */
export function recordingPageFailed<T>(
  state: RecordingPagerState<T>,
  offset: number,
  message: string
): RecordingPagerState<T> {
  if (offset === 0) {
    return { ...state, loading: false, error: message };
  }
  return { ...state, loadingMore: false, moreError: message };
}

/** Minimal page response shape accepted by the recordings pager controller. */
export type RecordingPageResponse<T> = {
  recordings?: T[];
  limit: number;
  offset?: number;
  has_more: boolean;
};

/** Injectable page loader used by the pure recordings pager controller. */
export type RecordingPageLoader<T> = (
  offset: number,
  key: string
) => Promise<RecordingPageResponse<T>>;

/** Pure async controller behind the recordings hook, testable without React. */
export interface RecordingPagerController<T> {
  getState: () => RecordingPagerState<T>;
  isBusy: () => boolean;
  reset: (key: string) => Promise<boolean>;
  cancel: () => void;
  loadMore: () => Promise<boolean> | null;
}

/**
 * Creates a recordings pager with one in-flight guard, generation-based stale
 * response dropping, server-sized offsets, id dedupe and reset-key isolation.
 */
export function createRecordingPagerController<T>({
  load,
  keyOf,
  onChange,
}: {
  load: RecordingPageLoader<T>;
  keyOf: (item: T) => string;
  onChange: (state: RecordingPagerState<T>) => void;
}): RecordingPagerController<T> {
  let state = initialRecordingPagerState<T>("");
  let key = "";
  let generation = 0;
  let busy = false;

  const emit = (next: RecordingPagerState<T>) => {
    if (next === state) return;
    state = next;
    onChange(state);
  };

  const requestPage = async (
    offset: number,
    base: T[],
    gen: number,
    initial: boolean,
    requestKey: string
  ): Promise<boolean> => {
    busy = true;
    try {
      const response = await load(offset, requestKey);
      if (gen !== generation) return false;
      const baseState = initial ? { ...state, items: base } : state;
      emit(recordingPageLoaded(baseState, response, offset, keyOf));
      return true;
    } catch (error) {
      if (gen !== generation) return false;
      emit(recordingPageFailed(state, offset, recordingErrorMessage(error)));
      return false;
    } finally {
      if (gen === generation) busy = false;
    }
  };

  const reset = (nextKey: string): Promise<boolean> => {
    key = nextKey;
    generation += 1;
    const gen = generation;
    busy = true;
    emit(recordingPagerReset<T>(nextKey));
    return requestPage(0, [], gen, true, nextKey);
  };

  const cancel = () => {
    generation += 1;
    busy = false;
  };

  const loadMore = (): Promise<boolean> | null => {
    if (state.key !== key) return null;
    if (state.loading || state.loadingMore || !state.hasMore || busy) return null;
    const offset = state.nextOffset;
    const gen = generation;
    busy = true;
    emit({ ...state, loadingMore: true, moreError: "" });
    return requestPage(offset, state.items, gen, false, key);
  };

  return { getState: () => state, isBusy: () => busy, reset, cancel, loadMore };
}

/** Maps an API failure to a short Russian message for the recordings list. */
export function recordingErrorMessage(error: unknown): string {
  const apiError = error as { code?: string; status?: number; message?: string };
  const rateLimited =
    apiError?.code === "rate_limited" ||
    apiError?.status === 429 ||
    (typeof apiError?.message === "string" && apiError.message.includes("rate limit"));
  if (rateLimited) return "Слишком частые запросы. Подождите несколько секунд и повторите.";
  if (apiError?.code === "authentication_required" || apiError?.code === "csrf_failed")
    return "Сессия кабинета устарела. Обновите страницу и войдите снова.";
  return "Не удалось загрузить записи. Попробуйте повторить запрос.";
}

const RECORDING_DATE_FORMATTER = new Intl.DateTimeFormat("ru-RU", {
  day: "2-digit",
  month: "2-digit",
  year: "numeric",
  hour: "2-digit",
  minute: "2-digit",
});
const RECORDING_SIZE_FORMATTER = new Intl.NumberFormat("ru-RU", { maximumFractionDigits: 1 });

/** Formats a recording timestamp in Russian locale, tolerating invalid input. */
export function formatRecordingDate(value: string): string {
  if (!value) return "Дата неизвестна";
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return "Дата неизвестна";
  try {
    return RECORDING_DATE_FORMATTER.format(date);
  } catch {
    return "Дата неизвестна";
  }
}

/** Shows `Artist — Title` only when both parsed halves are non-empty; otherwise raw ICY. */
export function formatRecordingTitle(
  recording: Pick<RecordingItem, "artist" | "title" | "raw_title">
): string {
  const artist = recording.artist?.trim() ?? "";
  const title = recording.title?.trim() ?? "";
  if (artist && title) return `${artist} — ${title}`;
  const raw = recording.raw_title?.trim() ?? "";
  return raw || "Название не указано";
}

/** Uses the catalog station name when known, then the opaque id, then a neutral fallback. */
export function formatRecordingStation(
  recording: Pick<RecordingItem, "station_id" | "station_name">
): string {
  const name = recording.station_name?.trim() ?? "";
  if (name) return name;
  const id = recording.station_id?.trim() ?? "";
  return id || "Станция недоступна";
}

/** Formats a positive millisecond duration as mm:ss or h:mm:ss; invalid values stay explicit. */
export function formatRecordingDuration(durationMs: number): string {
  if (!Number.isFinite(durationMs) || durationMs <= 0) return "Длительность неизвестна";
  const totalSeconds = Math.max(1, Math.round(durationMs / 1000));
  const hours = Math.floor(totalSeconds / 3600);
  const minutes = Math.floor((totalSeconds % 3600) / 60);
  const seconds = totalSeconds % 60;
  const paddedSeconds = String(seconds).padStart(2, "0");
  if (hours > 0) return `${hours}:${String(minutes).padStart(2, "0")}:${paddedSeconds}`;
  return `${minutes}:${paddedSeconds}`;
}

/** Formats a positive byte size in Russian units; invalid values stay explicit. */
export function formatRecordingSize(byteSize: number): string {
  if (!Number.isFinite(byteSize) || byteSize <= 0) return "Размер неизвестен";
  if (byteSize < 1024) return `${Math.round(byteSize)} Б`;
  if (byteSize < 1024 ** 2) return `${RECORDING_SIZE_FORMATTER.format(byteSize / 1024)} КБ`;
  if (byteSize < 1024 ** 3) return `${RECORDING_SIZE_FORMATTER.format(byteSize / 1024 ** 2)} МБ`;
  return `${RECORDING_SIZE_FORMATTER.format(byteSize / 1024 ** 3)} ГБ`;
}

/** Describes the saved file format and, for HA-transcoded OGG/Opus, its source codec. */
export function formatRecordingFormat(
  recording: Pick<RecordingItem, "format" | "storage_mode" | "source_codec">
): string {
  const rawFormat = recording.format?.toLowerCase();
  const format = rawFormat === "mp3" ? "MP3" : rawFormat === "aac" ? "AAC" : "";
  if (recording.storage_mode === "ogg_transcode") {
    const sourceCodec = recording.source_codec?.toLowerCase();
    const sourceLabel = sourceCodec === "vorbis" ? "OGG" : sourceCodec === "opus" ? "Opus" : "";
    if (format) return sourceLabel ? `${format} (из ${sourceLabel})` : `${format} (транскод)`;
    return "Формат неизвестен";
  }
  return format || "Формат неизвестен";
}
