import type { RecordingItem } from "../api";
import {
  formatRecordingDate,
  formatRecordingDuration,
  formatRecordingFormat,
  formatRecordingSize,
  formatRecordingStation,
  formatRecordingTitle,
} from "../recordingPaging";
import { useRecordingPages } from "../useRecordingPages";
import { ListFooter, type ListPaging } from "./ListFooter";

/** Renders one finalized recording with its honest metadata and output format. */
function RecordingRow({ recording }: { recording: RecordingItem }) {
  const title = formatRecordingTitle(recording);
  const station = formatRecordingStation(recording);
  const format = formatRecordingFormat(recording);
  const date = formatRecordingDate(recording.recorded_at);
  const duration = formatRecordingDuration(recording.duration_ms);
  const size = formatRecordingSize(recording.byte_size);
  return (
    <li class="deck-panel recording-row">
      <div class="recording-main">
        <p class="recording-title" title={title}>
          {title}
        </p>
        <p class="recording-station" title={station}>
          {station}
        </p>
      </div>
      <div class="recording-side">
        <span
          class={`recording-format-badge ${recording.storage_mode === "ogg_transcode" ? "transcoded" : ""}`}
          title={format}
        >
          {format}
        </span>
        <span class="recording-date">{date}</span>
        <span class="recording-facts">
          {duration} · {size}
        </span>
      </div>
    </li>
  );
}

/**
 * Cabinet «Записи» section: owner-scoped paged list of finalized recordings saved in
 * the owner's Home Assistant media library. Playback stays in HA Media Browser.
 */
export function RecordingsView({ stationId }: { stationId?: string } = {}) {
  const pager = useRecordingPages(stationId);
  const paging: ListPaging = {
    shownCount: pager.items.length,
    total: undefined,
    hasMore: pager.hasMore,
    loadingMore: pager.loadingMore,
    error: pager.moreError,
    boundary: false,
    itemLabel: "записи",
    onLoadMore: pager.loadMore,
  };
  const busy = pager.loading || pager.loadingMore;
  return (
    <section class="recordings-view" aria-label="Записи">
      <div class="deck-panel tuner-banner recordings-banner">
        <div class="tuner-banner-glow" aria-hidden="true" />
        <div class="tuner-banner-content">
          <div class="recordings-banner-copy">
            <p class="eyebrow">Сохранённые треки</p>
            <h1 class="tuner-title">Записи</h1>
            <p class="tuner-subtitle">
              Завершённые записи треков, которые вы слушали через RockServer с включённым
              «Сохранять треки». Файлы сохраняются в папку медиатеки Home Assistant
              (по умолчанию /media/rockserver); слушайте их в HA Media Browser.
            </p>
          </div>
          <button
            type="button"
            class="secondary recordings-refresh-btn"
            onClick={pager.retry}
            disabled={busy}
          >
            Обновить
          </button>
        </div>
      </div>

      <div class="recordings-results" aria-live="polite">
        {pager.loading && (
          <div class="deck-panel empty-deck" role="status">
            <p class="recordings-loading-line">
              <span class="list-spinner" aria-hidden="true" />
              Загружаем записи…
            </p>
          </div>
        )}
        {!pager.loading && pager.error && pager.items.length === 0 && (
          <div class="deck-panel recordings-error-panel" role="alert">
            <p class="recordings-error-text">{pager.error}</p>
            <button type="button" class="recordings-retry-btn" onClick={pager.retry}>
              Повторить
            </button>
          </div>
        )}
        {!pager.loading && !pager.error && pager.items.length === 0 && (
          <div class="deck-panel empty-deck" role="status">
            <p class="empty-title">Записей пока нет</p>
            <p class="empty-hint">
              Включите «Сохранять треки» в карточке Home Assistant на вкладке «Устройства» и слушайте
              станции через RockServer. Завершённые треки появятся здесь и в HA Media Browser.
            </p>
          </div>
        )}
        {pager.items.length > 0 && (
          <>
            <ul class="recording-list" aria-label="Записи треков">
              {pager.items.map((recording) => (
                <RecordingRow key={recording.id} recording={recording} />
              ))}
            </ul>
            <ListFooter paging={paging} loadingLabel="Загрузка записей…" />
          </>
        )}
      </div>
    </section>
  );
}
