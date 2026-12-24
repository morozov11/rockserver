import { useState } from "preact/hooks";
import type { ListeningStationItem } from "../api";
import {
  formatListeningTime,
  formatSongTitle,
  formatStationName,
} from "../listeningPaging";
import { useListeningSongs, useListeningStations } from "../useListeningPages";
import { ListFooter, type ListPaging } from "./ListFooter";

type SongPager = ReturnType<typeof useListeningSongs>;
type StationPager = ReturnType<typeof useListeningStations>;
type SelectedStation = Pick<ListeningStationItem, "station_id" | "station_name">;

/** Renders one observed song interval with honest title and open-interval wording. */
function SongRow({ song }: { song: SongPager["items"][number] }) {
  const title = formatSongTitle(song);
  const station = formatStationName(song);
  return (
    <li class="deck-panel listening-song-row">
      <div class="listening-song-main">
        <p class="listening-song-title" title={title}>
          {title}
        </p>
        <p class="listening-song-station" title={station}>
          {station}
        </p>
      </div>
      <div class="listening-song-meta">
        <span class="listening-song-time">{formatListeningTime(song.observed_from)}</span>
        {song.observed_until === null && (
          <span class="listening-open-badge">интервал ещё открыт</span>
        )}
      </div>
    </li>
  );
}

/** Shared loading, error, empty, list, and footer presentation for song pages. */
function SongResults({
  pager,
  ariaLabel,
  emptyTitle,
  emptyHint,
}: {
  pager: SongPager;
  ariaLabel: string;
  emptyTitle: string;
  emptyHint: string;
}) {
  const paging: ListPaging = {
    shownCount: pager.items.length,
    total: undefined,
    hasMore: pager.hasMore,
    loadingMore: pager.loadingMore,
    error: pager.moreError,
    boundary: false,
    itemLabel: "песни",
    onLoadMore: pager.loadMore,
  };
  return (
    <div class="listening-results" aria-live="polite">
      {pager.loading && (
        <div class="deck-panel empty-deck" role="status">
          <p class="listening-loading-line">
            <span class="list-spinner" aria-hidden="true" />
            Загружаем песни…
          </p>
        </div>
      )}
      {!pager.loading && pager.error && pager.items.length === 0 && (
        <div class="deck-panel listening-error-panel" role="alert">
          <p class="listening-error-text">{pager.error}</p>
          <button type="button" class="listening-retry-btn" onClick={pager.retry}>
            Повторить
          </button>
        </div>
      )}
      {!pager.loading && !pager.error && pager.items.length === 0 && (
        <div class="deck-panel empty-deck" role="status">
          <p class="empty-title">{emptyTitle}</p>
          <p class="empty-hint">{emptyHint}</p>
        </div>
      )}
      {pager.items.length > 0 && (
        <>
          <ul class="listening-list listening-song-list" aria-label={ariaLabel}>
            {pager.items.map((song) => (
              <SongRow key={song.id} song={song} />
            ))}
          </ul>
          <ListFooter paging={paging} loadingLabel="Загрузка песен…" />
        </>
      )}
    </div>
  );
}

/** All owner-scoped observed songs across every station. */
function AllSongsList() {
  const pager = useListeningSongs();
  return (
    <SongResults
      pager={pager}
      ariaLabel="Все мои песни"
      emptyTitle="Наблюдений песен пока нет"
      emptyHint="Песни появляются здесь, когда станция передаёт ICY-метаданные с названием трека во время прослушивания через RockServer."
    />
  );
}

/** Paged stations where the owner has observed at least one song title. */
function StationsBrowser({ onSelect }: { onSelect: (station: SelectedStation) => void }) {
  const pager: StationPager = useListeningStations();
  const paging: ListPaging = {
    shownCount: pager.items.length,
    total: undefined,
    hasMore: pager.hasMore,
    loadingMore: pager.loadingMore,
    error: pager.moreError,
    boundary: false,
    itemLabel: "станции",
    onLoadMore: pager.loadMore,
  };
  return (
    <div class="listening-results" aria-live="polite">
      {pager.loading && (
        <div class="deck-panel empty-deck" role="status">
          <p class="listening-loading-line">
            <span class="list-spinner" aria-hidden="true" />
            Загружаем станции…
          </p>
        </div>
      )}
      {!pager.loading && pager.error && pager.items.length === 0 && (
        <div class="deck-panel listening-error-panel" role="alert">
          <p class="listening-error-text">{pager.error}</p>
          <button type="button" class="listening-retry-btn" onClick={pager.retry}>
            Повторить
          </button>
        </div>
      )}
      {!pager.loading && !pager.error && pager.items.length === 0 && (
        <div class="deck-panel empty-deck" role="status">
          <p class="empty-title">Станций с наблюдениями песен пока нет</p>
          <p class="empty-hint">
            Включите станцию с ICY-метаданными — она появится здесь после первых названий песен.
          </p>
        </div>
      )}
      {pager.items.length > 0 && (
        <>
          <ul class="listening-list listening-station-list" aria-label="Станции с наблюдениями песен">
            {pager.items.map((station) => (
              <li key={station.station_id} class="listening-station-item">
                <button
                  type="button"
                  class="deck-panel listening-station-btn"
                  onClick={() => onSelect(station)}
                >
                  <span class="listening-station-name" title={formatStationName(station)}>
                    {formatStationName(station)}
                  </span>
                  <span class="listening-station-date">
                    Последнее наблюдение: {formatListeningTime(station.last_observed_at)}
                  </span>
                </button>
              </li>
            ))}
          </ul>
          <ListFooter paging={paging} loadingLabel="Загрузка станций…" />
        </>
      )}
    </div>
  );
}

/** Songs observed for one selected station with an explicit return action. */
function StationSongsList({
  station,
  onBack,
}: {
  station: SelectedStation;
  onBack: () => void;
}) {
  const pager = useListeningSongs(station.station_id);
  const stationName = formatStationName(station);
  return (
    <div class="listening-station-songs">
      <div class="deck-panel listening-station-header">
        <button type="button" class="listening-back-btn" onClick={onBack}>
          ← Назад к станциям
        </button>
        <div class="listening-station-heading">
          <p class="eyebrow">Песни станции</p>
          <h2 class="listening-station-title" title={stationName}>
            {stationName}
          </h2>
        </div>
      </div>
      <SongResults
        pager={pager}
        ariaLabel={`Песни станции ${stationName}`}
        emptyTitle="У этой станции пока нет наблюдений песен"
        emptyHint="Названия появятся, если станция передаёт ICY-метаданные с треком во время прослушивания."
      />
    </div>
  );
}

/** Cabinet «Песни» section: owner-scoped paged song history by all or by station. */
export function ListeningSongsView() {
  const [mode, setMode] = useState<"all" | "stations">("all");
  const [selectedStation, setSelectedStation] = useState<SelectedStation | null>(null);
  const selectMode = (next: "all" | "stations") => {
    if (next === mode) return;
    setMode(next);
    setSelectedStation(null);
  };
  return (
    <section class="listening-view" aria-label="Песни">
      <div class="deck-panel tuner-banner listening-banner">
        <div class="tuner-banner-glow" aria-hidden="true" />
        <div class="tuner-banner-content">
          <div class="listening-banner-copy">
            <p class="eyebrow">История прослушиваний</p>
            <h1 class="tuner-title">Песни</h1>
            <p class="tuner-subtitle">
              Песни из ваших прослушиваний через RockServer: названия берутся из ICY-метаданных
              станций, поэтому возможны неточности и повторы.
            </p>
          </div>
          <div
            class="view-mode-toggle listening-mode-toggle"
            role="group"
            aria-label="Режим списка песен"
          >
            <button
              type="button"
              class={`mode-toggle-btn ${mode === "all" ? "active" : ""}`}
              aria-pressed={mode === "all"}
              onClick={() => selectMode("all")}
            >
              Все мои
            </button>
            <button
              type="button"
              class={`mode-toggle-btn ${mode === "stations" ? "active" : ""}`}
              aria-pressed={mode === "stations"}
              onClick={() => selectMode("stations")}
            >
              По станциям
            </button>
          </div>
        </div>
      </div>

      {mode === "all" ? (
        <AllSongsList />
      ) : selectedStation ? (
        <StationSongsList
          key={selectedStation.station_id}
          station={selectedStation}
          onBack={() => setSelectedStation(null)}
        />
      ) : (
        <StationsBrowser onSelect={setSelectedStation} />
      )}
    </section>
  );
}
