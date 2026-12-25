import { useEffect, useRef, useState } from "preact/hooks";
import { api, type RecordingItem } from "./api";
import {
  RECORDING_PAGE_SIZE,
  createRecordingPagerController,
  initialRecordingPagerState,
  recordingPagerReset,
  type RecordingPagerController,
  type RecordingPagerState,
} from "./recordingPaging";

/**
 * Owner-scoped recordings pager hook.
 *
 * All async paging rules (single in-flight request, generation cancellation,
 * server-sized offsets, reset isolation and error retention) live in the pure,
 * executable {@link createRecordingPagerController}; this hook only owns the
 * React state subscription, reset key lifecycle and unmount cancellation.
 */
export function useRecordingPages(stationId?: string) {
  const filter = stationId && stationId.trim() ? stationId : undefined;
  const resetKey = filter === undefined ? "all" : `station:${filter}`;
  const [attempt, setAttempt] = useState(0);
  const [state, setState] = useState<RecordingPagerState<RecordingItem>>(() =>
    initialRecordingPagerState<RecordingItem>(resetKey)
  );
  const mounted = useRef(true);
  const controllerRef = useRef<RecordingPagerController<RecordingItem> | null>(null);
  if (!controllerRef.current) {
    controllerRef.current = createRecordingPagerController<RecordingItem>({
      load: (offset, key) =>
        api.listRecordings({
          stationId: key === "all" ? undefined : key.slice("station:".length),
          limit: RECORDING_PAGE_SIZE,
          offset,
        }),
      keyOf: (item) => item.id,
      onChange: (next) => {
        if (mounted.current) setState(next);
      },
    });
  }

  useEffect(() => {
    mounted.current = true;
    const controller = controllerRef.current!;
    void controller.reset(resetKey);
    return () => {
      controller.cancel();
    };
  }, [resetKey, attempt]);

  useEffect(
    () => () => {
      mounted.current = false;
      controllerRef.current?.cancel();
    },
    []
  );

  /** Loads the next server page unless a request is already in flight or data ended. */
  const loadMore = () => {
    void controllerRef.current?.loadMore();
  };

  /** Restarts the current list from its first page, used for retry and explicit refresh. */
  const retry = () => {
    if (controllerRef.current?.isBusy()) return;
    setAttempt((value) => value + 1);
  };

  // Never render rows belonging to a previous station while a reset is pending.
  const effective =
    state.key === resetKey ? state : recordingPagerReset<RecordingItem>(resetKey);
  return { ...effective, loadMore, retry };
}
