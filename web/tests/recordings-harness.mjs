/**
 * Stage 11 browser fixtures for the recordings tab and the Home Assistant
 * recording switch. All payloads are synthetic, deterministic, credential-free
 * and mutate only in-memory process state.
 */
export const createRecordingFixtures = ({
  empty = false,
  pageFail = false,
  recordingFail = false,
  recordingOffline = false,
  recordingStoreUnavailable = false,
} = {}) => {
  const recordings = empty
    ? []
    : Array.from({ length: 45 }, (_, index) => {
        const number = index + 1;
        const transcoded = index % 4 === 0;
        const format = !transcoded && index % 3 === 0 ? "aac" : "mp3";
        const sourceCodec = transcoded ? (index % 8 === 0 ? "vorbis" : "opus") : format;
        const hasSplit = index % 5 !== 0;
        return {
          id: `00000000-0000-4000-8000-${String(number).padStart(12, "0")}`,
          station_id: `rec-st-${(index % 6) + 1}`,
          station_name: index === 4 ? null : `Записная волна ${(index % 6) + 1}`,
          raw_title: hasSplit ? `Исполнитель ${number} - Трек ${number}` : `Сырой заголовок ${number}`,
          artist: hasSplit ? `Исполнитель ${number}` : null,
          title: hasSplit ? `Трек ${number}` : null,
          storage_mode: transcoded ? "ogg_transcode" : "passthrough",
          source_codec: sourceCodec,
          format,
          mime: format === "aac" ? "audio/aac" : "audio/mpeg",
          bitrate_bps: transcoded ? 192000 : 128000,
          recorded_at: `2026-10-${String((index % 28) + 1).padStart(2, "0")}T${String(10 + (index % 10)).padStart(2, "0")}:${String(index % 60).padStart(2, "0")}:00Z`,
          duration_ms: 60000 + index * 1500,
          byte_size: 960000 + index * 23456,
          relative_path: `2026/10/recording-${number}.${format}`,
        };
      });
  let enabled = false;
  let recordingSettingsCalls = 0;
  let recordingsCalls = 0;
  let pageFailures = 0;

  const errorBody = (code) =>
    JSON.stringify({ code, message: "fixture", request_id: "fixture", details: {} });

  const overview = () => {
    const ready =
      !recordingStoreUnavailable && enabled && !recordingOffline;
    const reason = recordingStoreUnavailable
      ? "store_unavailable"
      : enabled
        ? recordingOffline
          ? "bridge_offline"
          : null
        : "disabled";
    return {
      connected: true,
      online: true,
      allowed_sensors: [],
      weather_entity: null,
      sensors: [],
      weather: null,
      recording: {
        enabled: recordingStoreUnavailable ? false : enabled,
        bridge_online: !recordingOffline,
        capabilities: recordingOffline ? [] : ["passthrough", "ogg_transcode"],
        ready,
        reason,
      },
    };
  };

  const handle = async (request, response, rawUrl) => {
    const url = new URL(rawUrl, "http://127.0.0.1");
    const sendJson = (status, payload) => {
      response.writeHead(status, {
        "content-type": "application/json",
        "cache-control": "no-store",
      });
      response.end(JSON.stringify(payload));
    };

    if (url.pathname === "/api/v1/browser/home-assistant" && request.method === "GET") {
      return sendJson(200, overview()), true;
    }

    if (url.pathname === "/api/v1/browser/home-assistant/recording") {
      if (request.method !== "PUT") return false;
      const chunks = [];
      for await (const chunk of request) chunks.push(chunk);
      const rawBody = Buffer.concat(chunks).toString("utf8");
      const csrf = request.headers["x-csrf-token"] ?? "";
      const contentType = String(request.headers["content-type"] ?? "");
      recordingSettingsCalls += 1;
      let parsed = null;
      try { parsed = JSON.parse(rawBody); } catch { parsed = null; }
      const strictBody =
        parsed !== null &&
        typeof parsed === "object" &&
        !Array.isArray(parsed) &&
        Object.keys(parsed).length === 1 &&
        typeof parsed.enabled === "boolean";
      console.log(
        `[stage11] recording setting #${recordingSettingsCalls} enabled=${strictBody ? parsed.enabled : "invalid"} csrf=${csrf === "test-csrf" ? "ok" : "bad"} content-type=${contentType.split(";")[0].trim()}`
      );
      if (csrf !== "test-csrf") {
        response.writeHead(403, { "content-type": "application/json" });
        response.end(errorBody("csrf_failed"));
        return true;
      }
      if (contentType.split(";")[0].trim().toLowerCase() !== "application/json" || !strictBody) {
        response.writeHead(400, { "content-type": "application/json" });
        response.end(errorBody("malformed_request"));
        return true;
      }
      if (recordingStoreUnavailable) {
        response.writeHead(503, { "content-type": "application/json" });
        response.end(errorBody("integration_unavailable"));
        return true;
      }
      if (recordingFail && recordingSettingsCalls === 1) {
        response.writeHead(503, { "content-type": "application/json" });
        response.end(errorBody("integration_unavailable"));
        return true;
      }
      enabled = parsed.enabled;
      response.writeHead(204, { "cache-control": "no-store" });
      response.end();
      return true;
    }

    if (url.pathname === "/api/v1/browser/recordings") {
      if (request.method !== "GET") return false;
      const allowed = new Set(["limit", "offset", "station_id"]);
      for (const key of url.searchParams.keys()) {
        if (!allowed.has(key) || url.searchParams.getAll(key).length !== 1) {
          response.writeHead(400, { "content-type": "application/json" });
          response.end(errorBody("malformed_request"));
          return true;
        }
      }
      const rawLimit = url.searchParams.get("limit");
      const rawOffset = url.searchParams.get("offset");
      const limit = rawLimit === null ? 20 : Number(rawLimit);
      const offset = rawOffset === null ? 0 : Number(rawOffset);
      if (!Number.isInteger(limit) || limit < 1 || limit > 50 || !Number.isInteger(offset) || offset < 0 || offset > 10000) {
        response.writeHead(400, { "content-type": "application/json" });
        response.end(errorBody("malformed_request"));
        return true;
      }
      const stationId = url.searchParams.get("station_id");
      recordingsCalls += 1;
      console.log(`[stage11] recordings #${recordingsCalls} offset=${offset} limit=${limit} station=${stationId ?? "-"}`);
      if (pageFail && offset > 0 && pageFailures++ === 0) {
        response.writeHead(503, { "content-type": "application/json" });
        response.end(errorBody("service_unavailable"));
        return true;
      }
      const pool = stationId
        ? recordings.filter((recording) => recording.station_id === stationId)
        : recordings;
      const page = pool.slice(offset, offset + limit);
      sendJson(200, {
        recordings: page,
        limit,
        offset,
        has_more: offset + page.length < pool.length,
      });
      return true;
    }

    return false;
  };

  return { handle };
};
