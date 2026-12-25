import { useEffect, useRef, useState } from "preact/hooks";
import { api, type HaOverview, type HaWeather } from "../api";
import {
  beginOverviewLoad,
  canToggleRecording,
  clearRecordingNotice,
  finishHomeAssistantMutation,
  finishOverviewLoad,
  initialHomeAssistantState,
  isHomeAssistantMutationBusy,
  recordingOggTranscodeHint,
  recordingPassthroughHint,
  recordingPutFailed,
  recordingPutSucceeded,
  recordingReasonHint,
  recordingRefreshFailed,
  startHomeAssistantMutation,
  unmountHomeAssistant,
  type HomeAssistantMutationKind,
  type HomeAssistantState,
  type OverviewLoadOutcome,
} from "../homeAssistantRecording";
import { formatDate } from "./HardwareHud";

const WEATHER: Record<string, string> = {
  "clear-night": "Ясная ночь", cloudy: "Облачно", fog: "Туман", hail: "Град",
  lightning: "Гроза", "lightning-rainy": "Гроза с дождём", partlycloudy: "Переменная облачность",
  pouring: "Ливень", rainy: "Дождь", snowy: "Снег", "snowy-rainy": "Мокрый снег",
  sunny: "Солнечно", windy: "Ветрено", "windy-variant": "Ветрено",
};

const condition = (value: string | null) => value ? WEATHER[value] ?? value : "Нет данных";
const measure = (value: number | null, unit: string | null) => value === null ? "Нет данных" : `${Number(value.toFixed(1))}${unit ? ` ${unit}` : ""}`;
const freshness = (status: "fresh" | "stale" | "unavailable") => status === "fresh" ? "Актуально" : status === "stale" ? "Устарело" : "Недоступно";

function WeatherDetails({ weather }: { weather: HaWeather }) {
  return (
    <div class="ha-weather">
      <h3>Погода сейчас <small>{freshness(weather.status)}</small></h3>
      {weather.status === "unavailable" ? <p class="yh-hint">Текущая погода недоступна.</p> : (
        <div class="sensor-properties">
          <div class="sensor-property-row"><span>Условия</span><strong>{condition(weather.condition)}</strong></div>
          <div class="sensor-property-row"><span>Температура</span><strong>{measure(weather.temperature, weather.temperature_unit)}</strong></div>
          {weather.humidity !== null && <div class="sensor-property-row"><span>Влажность</span><strong>{measure(weather.humidity, "%")}</strong></div>}
          {weather.wind_speed !== null && <div class="sensor-property-row"><span>Ветер</span><strong>{measure(weather.wind_speed, weather.wind_speed_unit)}</strong></div>}
          <small>Обновлено {formatDate(weather.observed_at)}{weather.status === "stale" ? " · последние известные данные" : ""}</small>
        </div>
      )}
      <h3>Краткий прогноз <small>{freshness(weather.forecast_status)}</small></h3>
      {weather.forecast_status === "unavailable" ? <p class="yh-hint">Прогноз недоступен.</p> : (
        <>
          {weather.forecast_status === "stale" && <p class="yh-hint">Последний прогноз устарел.</p>}
          <ul class="ha-forecast">
            {weather.forecast.slice(0, 3).map((day) => (
              <li key={day.datetime}>
                <span>{new Intl.DateTimeFormat("ru-RU", { day: "numeric", month: "short" }).format(new Date(day.datetime))}</span>
                <span>{condition(day.condition)}</span>
                <strong>{measure(day.temperature, weather.temperature_unit)}{day.templow !== null ? ` / ${measure(day.templow, weather.temperature_unit)}` : ""}</strong>
              </li>
            ))}
          </ul>
        </>
      )}
    </div>
  );
}

/** Shows the owner's HA readings and browser-managed connection settings. */
export function HomeAssistantCard({ csrf }: { csrf: string }) {
  const [state, setState] = useState<HomeAssistantState>(() => initialHomeAssistantState());
  const stateRef = useRef(state);
  const [message, setMessage] = useState("");
  const [credential, setCredential] = useState<string | null>(null);
  const [sensorIds, setSensorIds] = useState("");
  const [weatherId, setWeatherId] = useState("");
  const { data, loading, error } = state;
  const mutationBusy = isHomeAssistantMutationBusy(state);

  // Applies pure card transitions against the synchronous ref so rapid clicks and
  // late async responses can never overwrite newer state or leave loading stuck.
  const apply = (update: (current: HomeAssistantState) => HomeAssistantState): HomeAssistantState => {
    const current = stateRef.current;
    const next = update(current);
    stateRef.current = next;
    if (next !== current) setState(next);
    return next;
  };

  // Sequence-guarded overview loader: silent refreshes after a toggle never clobber
  // newer overviews or unsaved sensor/weather edits in the form.
  const load = async (
    { silent = false, preserveSelection = false }: { silent?: boolean; preserveSelection?: boolean } = {}
  ): Promise<OverviewLoadOutcome> => {
    const started = beginOverviewLoad(stateRef.current, silent);
    if (started.seq < 0) return "superseded";
    apply(() => started.state);
    try {
      const overview = await api.homeAssistant();
      const finished = finishOverviewLoad(stateRef.current, started.seq, overview, silent);
      apply(() => finished.state);
      if (finished.outcome === "ok" && !preserveSelection) {
        setSensorIds(overview.allowed_sensors.join("\n"));
        setWeatherId(overview.weather_entity ?? "");
      }
      return finished.outcome;
    } catch {
      const finished = finishOverviewLoad(stateRef.current, started.seq, null, silent);
      apply(() => finished.state);
      return finished.outcome;
    }
  };
  useEffect(() => {
    void load();
    return () => {
      stateRef.current = unmountHomeAssistant(stateRef.current);
    };
  }, []);

  const beginMutation = (kind: HomeAssistantMutationKind): boolean => {
    const started = startHomeAssistantMutation(stateRef.current, kind);
    if (!started) return false;
    apply(() => started);
    return true;
  };
  const endMutation = (kind: HomeAssistantMutationKind) => {
    apply((current) => finishHomeAssistantMutation(current, kind));
  };
  const ifMounted = (update: () => void) => {
    if (stateRef.current.mounted) update();
  };

  const issue = async () => {
    if (loading || mutationBusy) return;
    if (data?.connected && !window.confirm("Заменить ключ Home Assistant? Старый ключ сразу перестанет работать.")) return;
    if (!beginMutation("general")) return;
    setMessage("");
    setCredential(null);
    try {
      const sensors = sensorIds.split(/[,\n]/).map((id) => id.trim()).filter(Boolean);
      const response = await api.issueHomeAssistantCredential({ sensors, weather_entity: weatherId.trim() }, csrf);
      ifMounted(() => setCredential(response.credential));
      await load();
    } catch { ifMounted(() => setMessage("Не удалось выдать ключ. Проверьте ID датчиков и погоды.")); }
    finally { endMutation("general"); }
  };

  const saveSelection = async () => {
    if (loading || mutationBusy) return;
    if (!beginMutation("general")) return;
    setMessage("");
    try {
      const sensors = sensorIds.split(/[,\n]/).map((id) => id.trim()).filter(Boolean);
      await api.updateHomeAssistantSelection({ sensors, weather_entity: weatherId.trim() }, csrf);
      await load();
      ifMounted(() => setMessage("Список сохранён. Home Assistant переподключится с тем же ключом; прежние показания очищены."));
    } catch (error) {
      const code = (error as { code?: string } | null)?.code;
      ifMounted(() => setMessage(code === "authentication_required" || code === "csrf_failed"
        ? "Сессия кабинета устарела. Обновите страницу или войдите снова и повторите сохранение. Ключ HA менять не нужно."
        : code === "invalid_selection" || code === "invalid_request"
          ? "Не удалось сохранить список. Проверьте ID датчиков и погоды."
          : "Не удалось сохранить список. Попробуйте ещё раз."));
    }
    finally { endMutation("general"); }
  };

  const toggleRecording = async () => {
    if (!canToggleRecording(stateRef.current)) return;
    const recording = stateRef.current.data!.recording;
    const next = !recording.enabled;
    if (!beginMutation("recording")) return;
    try {
      await api.setHomeAssistantRecording(next, csrf);
      const connected = stateRef.current.data?.connected ?? false;
      apply((current) => recordingPutSucceeded(current, next, connected));
      const outcome = await load({ silent: true, preserveSelection: true });
      if (outcome === "failed") apply(recordingRefreshFailed);
      // "ok" and "superseded" keep the immediate PUT success confirmation.
    } catch (caught) {
      apply((current) => recordingPutFailed(current, caught));
    } finally {
      endMutation("recording");
    }
  };

  const revoke = async () => {
    if (loading || mutationBusy) return;
    if (!window.confirm("Отключить Home Assistant? Ключ будет отозван, показания исчезнут из кабинета.")) return;
    if (!beginMutation("general")) return;
    setMessage("");
    setCredential(null);
    try { await api.revokeHomeAssistant(csrf); await load(); }
    catch { ifMounted(() => setMessage("Не удалось отключить Home Assistant.")); }
    finally { endMutation("general"); }
  };

  const refreshOverview = () => {
    const current = stateRef.current;
    if (current.loading || isHomeAssistantMutationBusy(current)) return;
    apply(clearRecordingNotice);
    void load();
  };

  const toggleBlocked = !canToggleRecording(state);
  const label = loading ? "Загрузка" : error ? "Ошибка" : !data?.connected ? "Не подключён" : data.online ? "На связи" : "Нет связи";
  const serverUrl = `wss://${location.host}/api/v1/integrations/home-assistant/connect`;
  return (
    <section class="deck-panel yandex-home-deck" aria-label="Home Assistant">
      <div class="panel-header-row">
        <div class="yh-heading"><p class="eyebrow">Локальный дом</p><h2>Home Assistant</h2></div>
        <span class={`yh-state-badge ${!data?.online ? "yh-state-disconnected" : ""}`}>{label}</span>
      </div>
      <div class="yh-body" aria-live="polite">
        {loading ? <p class="yh-hint" role="status">Обновляем данные…</p>
          : error ? <p class="yh-hint" role="alert">Не удалось получить данные Home Assistant.</p>
          : !data?.connected ? <p class="yh-hint">Установите компонент RockServer Bridge в HA один раз. Здесь выберите сущности и получите ключ, затем вставьте его в настройках интеграции HA.</p>
          : <>
              {!data.online && <p class="yh-hint">Нет связи с Home Assistant. Последние показания помечены как устаревшие.</p>}
              <h3>Датчики</h3>
              {data.sensors.length ? <ul class="sensors" aria-label="Датчики Home Assistant">
                {data.sensors.map((sensor) => <li key={sensor.entity_id} class="sensor-card">
                  <div class="sensor-property-row"><strong>{sensor.display_name}</strong><span>{freshness(sensor.status)}</span></div>
                  <div class="sensor-property-row"><span>{sensor.status === "unavailable" ? "Нет показаний" : measure(sensor.value, sensor.unit)}</span>
                    <small>{sensor.status === "stale" ? "Последнее: " : "Обновлено: "}{formatDate(sensor.observed_at)}</small></div>
                </li>)}
              </ul> : <p class="yh-hint">Разрешённые датчики ещё не прислали показания.</p>}
              {data.weather ? <WeatherDetails weather={data.weather} /> : <p class="yh-hint">Погодные данные ещё не получены.</p>}
            </>}
        {!loading && !error && data?.recording && (
          <div class="ha-recording-panel" role="group" aria-label="Сохранение треков">
            <div class="ha-recording-header">
              <div class="ha-recording-copy">
                <h3>Сохранять треки</h3>
                <p class="yh-hint">
                  Запись идёт только при подключённом Home Assistant и во время прослушивания станций
                  через RockServer. Файлы сохраняются в папку медиатеки Home Assistant
                  (по умолчанию /media/rockserver); слушайте их в HA Media Browser. MP3/AAC пишутся без
                  перекодирования, OGG/Opus перекодируются в MP3 на стороне HA, если бридж
                  поддерживает транскодер и в HA доступен рабочий ffmpeg.
                </p>
              </div>
              <button
                type="button"
                role="switch"
                class={`ha-recording-switch ${data.recording.enabled ? "on" : ""}`}
                aria-checked={data.recording.enabled}
                aria-label="Сохранять треки"
                aria-disabled={toggleBlocked}
                aria-busy={state.recordingBusy}
                onClick={() => void toggleRecording()}
              >
                <span class="ha-recording-switch-track" aria-hidden="true">
                  <span class="ha-recording-switch-thumb" />
                </span>
                <span class="ha-recording-switch-text" aria-hidden="true">
                  {state.recordingBusy ? "Сохранение…" : data.recording.enabled ? "Включено" : "Выключено"}
                </span>
              </button>
            </div>
            <ul class="ha-recording-status">
              <li><span>Запись</span><strong>{data.recording.enabled ? "включена" : "выключена"}</strong></li>
              <li><span>Бридж HA</span><strong>{data.recording.bridge_online ? "на связи" : "не в сети"}</strong></li>
              <li><span>MP3/AAC</span><strong>{recordingPassthroughHint(data.recording)}</strong></li>
              <li><span>OGG/Opus</span><strong>{recordingOggTranscodeHint(data.recording)}</strong></li>
              <li><span>Готовность</span><strong>{data.recording.ready ? "готова к записи" : "не готова"}</strong></li>
            </ul>
            <p class="yh-hint">{recordingReasonHint(data.recording)}</p>
            {state.recordingNotice && (
              <p
                class={`ha-recording-notice ${state.recordingNotice.tone === "alert" ? "error" : ""}`}
                role={state.recordingNotice.tone}
              >
                {state.recordingNotice.text}
              </p>
            )}
          </div>
        )}
        <div class="ha-settings">
          <h3>Подключение и доступ</h3>
          <label>Датчики HA, по одному ID в строке
            <textarea value={sensorIds} onInput={(event) => setSensorIds(event.currentTarget.value)} rows={3} placeholder="sensor.room_temperature" disabled={mutationBusy} />
          </label>
          <label>Погода HA
            <input value={weatherId} onInput={(event) => setWeatherId(event.currentTarget.value)} placeholder="weather.home" disabled={mutationBusy} />
          </label>
          <p class="yh-hint">ID сущностей можно скопировать в HA: Инструменты разработчика → Состояния. В HA укажите адрес <code>{serverUrl}</code>.</p>
          {credential && <div class="ha-credential" role="status"><p>Новый ключ доступа. Скопируйте его сейчас: после закрытия страницы он больше не показывается.</p><input readOnly value={credential} aria-label="Ключ доступа RockServer для HA" /><button type="button" class="secondary" onClick={() => void navigator.clipboard.writeText(credential)}>Скопировать ключ</button><button type="button" class="secondary" onClick={() => setCredential(null)}>Скрыть ключ</button></div>}
          {message && <p class="yh-hint" role="alert">{message}</p>}
          <div class="yandex-actions-row">{data?.connected && <button type="button" onClick={() => void saveSelection()} disabled={mutationBusy || loading}>Сохранить список</button>}<button type="button" class={data?.connected ? "secondary" : undefined} onClick={() => void issue()} disabled={mutationBusy || loading}>{data?.connected ? "Заменить ключ" : "Получить ключ"}</button>{data?.connected && <button type="button" class="secondary" onClick={() => void revoke()} disabled={mutationBusy}>Отключить</button>}</div>
        </div>
      </div>
      <div class="yandex-actions-row"><button type="button" class="secondary" onClick={refreshOverview} disabled={loading || mutationBusy}>Обновить показания</button></div>
    </section>
  );
}
