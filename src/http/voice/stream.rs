//! Voice WebSocket session loop: admission, the STT proxy, and the final station search.

use axum::extract::ws::{Message, WebSocket};
use axum::response::Response;
use serde_json::json;

use crate::{
    device_control_auth::DeviceControlPrincipal,
    languages::resolve_communication_language,
    metrics::{RECOGNITION_SOURCES, Registry, VOICE_COMMIT_TO_RESULT},
    providers::stt::{FinishOutcome, ProxyEvent, RecognitionSource, SttVoiceSession},
};

use super::super::{state::AppState, transport::with_request_id};
use super::{
    VoiceSlot,
    device::{finish_device_voice, validate_device_voice_start},
    mapping::start_failure,
    protocol::{
        DEFAULT_STREAM_OPERATION_TIMEOUT, MAX_STREAM_AUDIO_BYTES, MAX_STREAM_AUDIO_CHUNK_BYTES,
        MAX_STREAM_AUDIO_SECONDS, STREAM_IDLE_TIMEOUT, STREAM_WALL_TIMEOUT, STT_RECOGNITION_BUDGET,
        StreamOperationError, VoiceStreamErrorCode, VoiceStreamServerEvent, is_cancel_event,
        is_commit_event, log_stt_error, newest_final_transcript, send_speech_failure,
        send_stream_error, send_stream_event, send_transcript_updates, speech_operation,
    },
    search::finish_stream_search,
};

/// Upgrades an admitted request and runs one voice session on the accepted socket.
pub(super) fn voice_stream_impl(
    state: AppState,
    upgrade: axum::extract::WebSocketUpgrade,
    request_id: String,
    slot: Option<VoiceSlot>,
    principal: Option<DeviceControlPrincipal>,
) -> Response {
    let socket_request_id = request_id.clone();
    let response = upgrade
        .max_message_size(MAX_STREAM_AUDIO_CHUNK_BYTES + 1024)
        .on_upgrade(move |socket| async move {
            let _slot = slot;
            run_voice_stream(socket, state, socket_request_id, principal).await
        });
    with_request_id(response, &request_id)
}

/// Resolves the STT session language through the E5 communication chain.
///
/// The authenticated account preference wins, then the start frame's locale as the
/// request locale, then `"en"` — restricted to the languages published by the
/// intersection of rockserver and the neural services. The locale keeps driving
/// station-search interpretation independently; this chain only selects the
/// recognition language announced to the STT service.
async fn resolve_session_language(
    state: &AppState,
    principal: Option<&DeviceControlPrincipal>,
    locale: &str,
) -> String {
    let published = state.language_intersection.published_language_codes().await;
    let account_language = match (principal, state.account_store.as_ref()) {
        (Some(principal), Some(store)) => {
            store.user_language(principal.user_id).await.ok().flatten()
        }
        _ => None,
    };
    resolve_communication_language(account_language.as_deref(), None, Some(locale), &published)
}

/// Processes audio, transcript updates, and the final station search.
///
/// The socket reader and the STT event queue are driven by one `select!` loop, so a
/// service failure or a final transcript is surfaced even while the client is still
/// recording. Public limits are checked before a chunk is queued to the service.
async fn run_voice_stream(
    mut socket: WebSocket,
    state: AppState,
    request_id: String,
    principal: Option<DeviceControlPrincipal>,
) {
    let Some(Ok(Message::Text(start_message))) =
        tokio::time::timeout(STREAM_IDLE_TIMEOUT, socket.recv())
            .await
            .ok()
            .flatten()
    else {
        let _ = send_stream_error(
            &mut socket,
            &request_id,
            VoiceStreamErrorCode::ProtocolError,
            "The first WebSocket message must be a JSON start event.",
            json!({}),
        )
        .await;
        return;
    };
    let start = match super::protocol::parse_stream_start(&start_message) {
        Ok(start) => start,
        Err(details) => {
            let _ = send_stream_error(
                &mut socket,
                &request_id,
                VoiceStreamErrorCode::ValidationFailed,
                "Streaming session validation failed.",
                details,
            )
            .await;
            return;
        }
    };
    // The frozen contract keeps legacy device clients (station-search voice,
    // for example the RockCast desktop app) on the established flow: only a
    // start frame that explicitly announces voice.main opts a device session
    // into the device intent flow.
    let principal = principal.filter(|_| start.surface_id.as_deref() == Some("voice.main"));
    if let Some(principal) = principal
        && let Err((code, message)) = validate_device_voice_start(&state, principal, &start)
    {
        let _ = send_stream_error(&mut socket, &request_id, code, message, json!({})).await;
        return;
    }

    // Voice requires a configured STT service; without one the public endpoints
    // answer with a clear error while the transcript endpoint and text search
    // keep working (single-STT-outage fallback from the specification).
    let Some(stt_service) = state.stt_service.clone() else {
        tracing::info!(%request_id, "voice stream rejected: STT service is not configured");
        let _ = send_stream_error(
            &mut socket,
            &request_id,
            VoiceStreamErrorCode::SpeechProviderUnavailable,
            "Streaming speech recognition is unavailable.",
            json!({}),
        )
        .await;
        return;
    };
    let session_language =
        resolve_session_language(&state, principal.as_ref(), &start.locale).await;
    let mut session = match tokio::time::timeout(
        DEFAULT_STREAM_OPERATION_TIMEOUT,
        SttVoiceSession::start(
            stt_service,
            session_language.clone(),
            start.sample_rate_hz,
            STT_RECOGNITION_BUDGET,
        ),
    )
    .await
    {
        Ok(Ok(session)) => session,
        Ok(Err(error)) => {
            log_stt_error(&request_id, &error);
            let (code, message) = start_failure(&error);
            let _ = send_stream_error(&mut socket, &request_id, code, message, json!({})).await;
            return;
        }
        Err(_) => {
            let _ = send_stream_error(
                &mut socket,
                &request_id,
                VoiceStreamErrorCode::SpeechTimeout,
                "Streaming speech provider timed out.",
                json!({"timeout_ms": DEFAULT_STREAM_OPERATION_TIMEOUT.as_millis()}),
            )
            .await;
            return;
        }
    };
    if send_stream_event(
        &mut socket,
        &VoiceStreamServerEvent::Ready {
            request_id: request_id.clone(),
            audio_format: "pcm_s16le".to_owned(),
            sample_rate_hz: start.sample_rate_hz,
            source_device_id: principal.map(|principal| principal.device_id),
            surface_id: principal.and_then(|_| start.surface_id.clone()),
        },
    )
    .await
    .is_err()
    {
        return;
    }

    let started_at = tokio::time::Instant::now();
    // The idle deadline only advances on client frames: service events must not
    // keep a session alive that the client stopped driving.
    let mut idle_deadline = started_at + STREAM_IDLE_TIMEOUT;
    let mut audio_bytes = 0usize;
    let mut last_final_transcript = None;
    let mut final_sent = false;
    let mut recognition_recorded = false;
    while started_at.elapsed() < STREAM_WALL_TIMEOUT {
        tokio::select! {
            message = tokio::time::timeout_at(idle_deadline, socket.recv()) => {
                let Some(message) = message.ok().flatten() else {
                    let _ = send_stream_error(
                        &mut socket,
                        &request_id,
                        VoiceStreamErrorCode::VoiceTimeout,
                        "Voice session timed out.",
                        json!({"timeout_ms": STREAM_IDLE_TIMEOUT.as_millis()}),
                    )
                    .await;
                    return;
                };
                idle_deadline = tokio::time::Instant::now() + STREAM_IDLE_TIMEOUT;
                match message {
                    Ok(Message::Binary(audio)) => {
                        // Public limits are enforced before anything is sent to the service.
                        if audio.is_empty()
                            || audio.len() > MAX_STREAM_AUDIO_CHUNK_BYTES
                            || audio.len() % 2 != 0
                        {
                            let _ = send_stream_error(
                                &mut socket,
                                &request_id,
                                VoiceStreamErrorCode::AudioChunkInvalid,
                                "Audio frames must be bounded PCM16 data.",
                                json!({"max_chunk_bytes": MAX_STREAM_AUDIO_CHUNK_BYTES}),
                            )
                            .await;
                            return;
                        }
                        audio_bytes = audio_bytes.saturating_add(audio.len());
                        if audio_bytes > MAX_STREAM_AUDIO_BYTES
                            || audio_bytes / 2 / 16_000 > MAX_STREAM_AUDIO_SECONDS
                        {
                            let _ = send_stream_error(
                                &mut socket,
                                &request_id,
                                VoiceStreamErrorCode::AudioTooLarge,
                                "Streaming session audio limit was exceeded.",
                                json!({"max_bytes": MAX_STREAM_AUDIO_BYTES}),
                            )
                            .await;
                            return;
                        }
                        // A full proxy queue holds the reader here (backpressure);
                        // a stalled service turns into the operation timeout.
                        if let Err(error) = speech_operation(session.push_audio(&audio)).await {
                            send_speech_failure(&mut socket, &request_id, error).await;
                            return;
                        }
                    }
                    Ok(Message::Text(text)) if is_cancel_event(&text) => {
                        // The client is answered first; teardown then releases the
                        // gRPC stream without a final, bounded by the proxy itself.
                        let _ = send_stream_error(
                            &mut socket,
                            &request_id,
                            VoiceStreamErrorCode::Cancelled,
                            "Voice session was cancelled.",
                            json!({}),
                        )
                        .await;
                        session.cancel();
                        return;
                    }
                    Ok(Message::Text(text)) if is_commit_event(&text) => {
                        let commit_started_at = tokio::time::Instant::now();
                        let updates = match tokio::time::timeout(
                            DEFAULT_STREAM_OPERATION_TIMEOUT,
                            session.finish(),
                        )
                        .await
                        {
                            Ok(FinishOutcome::Completed(updates)) => updates,
                            Ok(FinishOutcome::Failed(error)) => {
                                send_speech_failure(
                                    &mut socket,
                                    &request_id,
                                    StreamOperationError::Provider(error),
                                )
                                .await;
                                return;
                            }
                            Err(_) => {
                                send_speech_failure(
                                    &mut socket,
                                    &request_id,
                                    StreamOperationError::Timeout,
                                )
                                .await;
                                return;
                            }
                        };
                        if let Some(transcript) = newest_final_transcript(&updates) {
                            last_final_transcript = Some(transcript);
                        }
                        // A streaming provider's final already reached the client as
                        // it arrived; committing must not repeat that frame.
                        if !final_sent
                            && send_transcript_updates(&mut socket, &request_id, updates)
                                .await
                                .is_err()
                        {
                            return;
                        }
                        let Some(transcript) = last_final_transcript else {
                            let _ = send_stream_error(
                                &mut socket,
                                &request_id,
                                VoiceStreamErrorCode::SpeechNotRecognized,
                                "No final speech transcript was recognized.",
                                json!({}),
                            )
                            .await;
                            return;
                        };
                        if !recognition_recorded {
                            record_recognition_source(session.last_final_source());
                        }
                        let result_sent = if let Some(principal) = principal {
                            finish_device_voice(
                                &mut socket,
                                &state,
                                &request_id,
                                &start,
                                principal,
                                transcript,
                            )
                            .await
                        } else {
                            finish_stream_search(
                                &mut socket, &state, &request_id, &start, transcript,
                            )
                            .await
                        };
                        if result_sent {
                            Registry::global().observe_milliseconds(
                                &VOICE_COMMIT_TO_RESULT,
                                &[("language", session_language.as_str())],
                                commit_started_at.elapsed().as_secs_f64() * 1000.0,
                            );
                        }
                        return;
                    }
                    Ok(Message::Close(_)) | Err(_) => return,
                    Ok(Message::Ping(payload)) => {
                        if socket.send(Message::Pong(payload)).await.is_err() {
                            return;
                        }
                    }
                    Ok(Message::Pong(_)) => {}
                    _ => {
                        let _ = send_stream_error(
                            &mut socket,
                            &request_id,
                            VoiceStreamErrorCode::ProtocolError,
                            "Expected a binary audio chunk or JSON commit event.",
                            json!({}),
                        )
                        .await;
                        return;
                    }
                }
            }
            event = session.next_event() => match event {
                Some(ProxyEvent::Transcript { text, is_final, source }) => {
                    if is_final {
                        final_sent = true;
                        if !recognition_recorded {
                            // An early streaming final is counted once here; the
                            // commit branch skips the duplicate record below.
                            record_recognition_source(source);
                            recognition_recorded = true;
                        }
                        if !text.trim().is_empty() {
                            last_final_transcript = Some(text.trim().to_owned());
                        }
                    }
                    let update = crate::voice::TranscriptUpdate { transcript: text, is_final };
                    if send_transcript_updates(&mut socket, &request_id, vec![update])
                        .await
                        .is_err()
                    {
                        return;
                    }
                }
                Some(ProxyEvent::Failed(error)) => {
                    send_speech_failure(
                        &mut socket,
                        &request_id,
                        StreamOperationError::Provider(error),
                    )
                    .await;
                    return;
                }
                // `Ready` was consumed by `start`; the service closed the stream
                // without a final when the queue ends.
                Some(ProxyEvent::Ready) => {}
                None => {
                    let _ = send_stream_error(
                        &mut socket,
                        &request_id,
                        VoiceStreamErrorCode::SpeechProviderError,
                        "Streaming speech recognition failed.",
                        json!({}),
                    )
                    .await;
                    return;
                }
            },
        }
    }
    let _ = send_stream_error(
        &mut socket,
        &request_id,
        VoiceStreamErrorCode::VoiceTimeout,
        "Voice session timed out.",
        json!({"timeout_ms": STREAM_WALL_TIMEOUT.as_millis()}),
    )
    .await;
}

/// Records the recognition-source metric of one final transcript.
///
/// The origin is always the STT service for WebSocket sessions; a missing
/// service label stays visible as `unreported` instead of vanishing silently.
fn record_recognition_source(source: Option<RecognitionSource>) {
    let (provider, model, fallback_used) = match source {
        Some(source) => (source.provider, source.model, source.fallback_used),
        None => ("unreported".to_owned(), "unreported".to_owned(), false),
    };
    Registry::global().record_counter(
        &RECOGNITION_SOURCES,
        &[
            ("origin", "stt_service"),
            ("provider", provider.as_str()),
            ("model", model.as_str()),
            ("fallback", if fallback_used { "true" } else { "false" }),
        ],
        1,
    );
}
