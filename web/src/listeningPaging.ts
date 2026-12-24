import type { ListeningPage, ListeningSongItem } from "./api";

/** Page size requested from owner-scoped listening-history endpoints. */
export const LISTENING_PAGE_SIZE = 20;
/** Maximum offset accepted by the listening-history endpoints. */
export const MAX_LISTENING_OFFSET = 10_000;

/** Accumulated state of one listening-history page list. */
export interface ListeningPagerState<T> {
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
export function initialListeningPagerState<T>(key = ""): ListeningPagerState<T> {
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
export function listeningPagerReset<T>(key: string): ListeningPagerState<T> {
  return { ...initialListeningPagerState<T>(key), loading: true };
}

/**
 * Merges one server page into the accumulated list and advances the next offset by
 * the server-reported page limit. Duplicate keys are ignored, and an empty page
 * always ends paging even when `has_more` claims otherwise.
 */
export function mergeListeningPage<T>(
  current: T[],
  response: ListeningPage<T>,
  requestedOffset: number,
  keyOf: (item: T) => string
): { items: T[]; nextOffset: number; hasMore: boolean } {
  const page = Array.isArray(response.items) ? response.items : [];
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
      : page.length || LISTENING_PAGE_SIZE;
  const nextOffset = requestedOffset + serverLimit;
  let hasMore = Boolean(response.has_more);
  if (page.length === 0) hasMore = false;
  if (nextOffset > MAX_LISTENING_OFFSET) hasMore = false;
  return { items: [...current, ...added], nextOffset, hasMore };
}

/** Applies a successful page response to the pager state. */
export function listeningPageLoaded<T>(
  state: ListeningPagerState<T>,
  response: ListeningPage<T>,
  requestedOffset: number,
  keyOf: (item: T) => string
): ListeningPagerState<T> {
  const merged = mergeListeningPage(state.items, response, requestedOffset, keyOf);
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
export function listeningPageFailed<T>(
  state: ListeningPagerState<T>,
  offset: number,
  message: string
): ListeningPagerState<T> {
  if (offset === 0) {
    return { ...state, loading: false, error: message };
  }
  return { ...state, loadingMore: false, moreError: message };
}

/** Maps an API failure to a short Russian message for the listening list. */
export function listeningErrorMessage(error: unknown, subject: "песни" | "станции"): string {
  const apiError = error as { code?: string; status?: number; message?: string };
  const rateLimited =
    apiError?.code === "rate_limited" ||
    apiError?.status === 429 ||
    (typeof apiError?.message === "string" && apiError.message.includes("rate limit"));
  return rateLimited
    ? "Слишком частые запросы. Подождите несколько секунд и повторите."
    : `Не удалось загрузить ${subject}. Попробуйте повторить запрос.`;
}

const LISTENING_TIME_FORMATTER = new Intl.DateTimeFormat("ru-RU", {
  day: "2-digit",
  month: "2-digit",
  year: "numeric",
  hour: "2-digit",
  minute: "2-digit",
});

/** Formats an observation timestamp in Russian locale, tolerating invalid input. */
export function formatListeningTime(value: string): string {
  if (!value) return "Дата неизвестна";
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return "Дата неизвестна";
  try {
    return LISTENING_TIME_FORMATTER.format(date);
  } catch {
    return "Дата неизвестна";
  }
}

/** Shows `Artist — Title` only when both parsed halves are non-empty; otherwise raw ICY. */
export function formatSongTitle(
  song: Pick<ListeningSongItem, "artist" | "title" | "raw_title">
): string {
  const artist = song.artist?.trim() ?? "";
  const title = song.title?.trim() ?? "";
  if (artist && title) return `${artist} — ${title}`;
  const raw = song.raw_title?.trim() ?? "";
  return raw || "Название не указано";
}

/** Uses the catalog station name when known, then the opaque id, then a neutral fallback. */
export function formatStationName(station: {
  station_id: string;
  station_name?: string | null;
}): string {
  const name = station.station_name?.trim() ?? "";
  if (name) return name;
  const id = station.station_id?.trim() ?? "";
  return id || "Станция недоступна";
}
