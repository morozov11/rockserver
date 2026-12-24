import { useEffect, useRef, useState } from "preact/hooks";
import {
  api,
  type ListeningPage,
  type ListeningSongItem,
  type ListeningStationItem,
} from "./api";
import {
  LISTENING_PAGE_SIZE,
  initialListeningPagerState,
  listeningErrorMessage,
  listeningPageFailed,
  listeningPageLoaded,
  listeningPagerReset,
  type ListeningPagerState,
} from "./listeningPaging";

type Loader<T> = (offset: number) => Promise<ListeningPage<T>>;

/**
 * Shared owner-scoped listening-history pager.
 *
 * Keeps one request in flight via a ref guard plus state guards, drops superseded
 * responses with a generation counter, accumulates pages with key deduplication,
 * keeps already loaded rows when a next-page request fails, and resets everything
 * synchronously (in the derived return state) when the reset key changes.
 */
function useListeningPager<T>(
  resetKey: string,
  load: Loader<T>,
  keyOf: (item: T) => string,
  subject: "песни" | "станции"
) {
  const [attempt, setAttempt] = useState(0);
  const [state, setState] = useState<ListeningPagerState<T>>(() =>
    initialListeningPagerState<T>(resetKey)
  );
  const generation = useRef(0);
  const busy = useRef(false);
  const stateRef = useRef(state);
  stateRef.current = state;
  const loadRef = useRef(load);
  loadRef.current = load;
  const keyOfRef = useRef(keyOf);
  keyOfRef.current = keyOf;
  const subjectRef = useRef(subject);
  subjectRef.current = subject;

  const requestPage = async (offset: number, base: T[], gen: number, initial: boolean) => {
    busy.current = true;
    try {
      const response = await loadRef.current(offset);
      if (gen !== generation.current) return;
      setState((previous) =>
        listeningPageLoaded(
          initial ? { ...previous, items: base } : previous,
          response,
          offset,
          keyOfRef.current
        )
      );
    } catch (error) {
      if (gen !== generation.current) return;
      const message = listeningErrorMessage(error, subjectRef.current);
      setState((previous) => listeningPageFailed(previous, offset, message));
    } finally {
      if (gen === generation.current) busy.current = false;
    }
  };

  useEffect(() => {
    generation.current += 1;
    const gen = generation.current;
    busy.current = true;
    setState(listeningPagerReset<T>(resetKey));
    void requestPage(0, [], gen, true);
    return () => {
      if (generation.current === gen) generation.current += 1;
      busy.current = false;
    };
    // `requestPage` reads the latest loader through refs; only these inputs restart paging.
  }, [resetKey, attempt]);

  /** Loads the next server page unless a request is already in flight or data ended. */
  const loadMore = () => {
    const current = stateRef.current;
    if (current.key !== resetKey) return;
    if (current.loading || current.loadingMore || !current.hasMore || busy.current) return;
    const offset = current.nextOffset;
    const gen = generation.current;
    busy.current = true;
    setState((previous) => ({ ...previous, loadingMore: true, moreError: "" }));
    void requestPage(offset, current.items, gen, false);
  };

  /** Restarts the current list from its first page, used for initial-page failures. */
  const retry = () => {
    if (busy.current) return;
    setAttempt((value) => value + 1);
  };

  // Never render rows belonging to a previous station while a reset is pending.
  const effective =
    state.key === resetKey ? state : listeningPagerReset<T>(resetKey);
  return { ...effective, loadMore, retry };
}

/** Owner-scoped paged song observations for all stations or one station. */
export function useListeningSongs(stationId?: string) {
  const filter = stationId && stationId.trim() ? stationId : undefined;
  const resetKey = filter === undefined ? "all" : `station:${filter}`;
  return useListeningPager<ListeningSongItem>(
    resetKey,
    (offset) =>
      api.listeningSongs({ stationId: filter, limit: LISTENING_PAGE_SIZE, offset }),
    (item) => item.id,
    "песни"
  );
}

/** Owner-scoped paged stations where the user has observed song titles. */
export function useListeningStations() {
  return useListeningPager<ListeningStationItem>(
    "stations",
    (offset) => api.listeningStations(LISTENING_PAGE_SIZE, offset),
    (item) => item.station_id,
    "станции"
  );
}
