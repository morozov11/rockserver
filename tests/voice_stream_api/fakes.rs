//! Deterministic provider, interpreter, resolver, and repository fakes.

use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use async_trait::async_trait;
use rockserver::{
    auth::{ActiveSession, NativeSessionLookupError, NativeSessionResolver, SecretHash},
    grpc::stt::v1::{
        Error as ErrorEvent, ErrorCode, Ready, ServerEvent, Transcript, client_event, server_event,
    },
    providers::stt::{ClientStream, ServerStream, SttClientError, SttService},
    search::{
        RankedStation, RepositoryError, SearchConstraints, SearchQuery, Station, StationRepository,
    },
    voice::{CommandInterpretationError, CommandInterpreter, Intent, RadioQuery, VoiceCommand},
};
use sha2::{Digest, Sha256};
use tokio::sync::mpsc;
use tokio_stream::{StreamExt, wrappers::ReceiverStream};
use uuid::Uuid;

/// Deterministic `stt.v1` fake used by the voice WebSocket tests.
///
/// Mirrors the buffered service behaviour: `Ready` after `Start`, the single
/// final transcript (possibly empty, for silence) after `Commit`, a typed
/// `Error(INVALID_INPUT)` event for the failing variant, and no final after
/// `Cancel`. `drops` counts released recognition streams.
#[derive(Clone)]
pub struct FakeStt {
    transcript: Option<String>,
    fail: bool,
    /// Number of recognition request streams released so far.
    pub drops: Arc<AtomicUsize>,
}

impl FakeStt {
    /// Builds a fake recognizer that emits the given final transcript.
    pub fn new(transcript: Option<&str>) -> Self {
        Self {
            transcript: transcript.map(str::to_owned),
            fail: false,
            drops: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// Builds a fake recognizer that fails with a typed `INVALID_INPUT` error.
    pub fn failing() -> Self {
        Self {
            transcript: None,
            fail: true,
            drops: Arc::new(AtomicUsize::new(0)),
        }
    }
}

/// Increments the release counter when the owned request stream is dropped.
struct DropGuard(Arc<AtomicUsize>);

impl Drop for DropGuard {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

#[async_trait]
impl SttService for FakeStt {
    async fn recognize(&self, requests: ClientStream) -> Result<ServerStream, SttClientError> {
        let (tx, rx) = mpsc::channel::<Result<ServerEvent, tonic::Status>>(8);
        let this = self.clone();
        tokio::spawn(async move {
            let _release = DropGuard(Arc::clone(&this.drops));
            let mut requests = requests;
            let event = |event| Ok(ServerEvent { event: Some(event) });
            let _ = tx.send(event(server_event::Event::Ready(Ready {}))).await;
            while let Some(client_event) = requests.next().await {
                match client_event.event {
                    Some(client_event::Event::Commit(_)) => break,
                    Some(client_event::Event::Cancel(_)) => return,
                    _ => {}
                }
            }
            if this.fail {
                let _ = tx
                    .send(event(server_event::Event::Error(ErrorEvent {
                        code: ErrorCode::InvalidInput as i32,
                        message: "fake failure".to_owned(),
                    })))
                    .await;
                return;
            }
            let text = this.transcript.clone().unwrap_or_default();
            let _ = tx
                .send(event(server_event::Event::Transcript(Transcript {
                    text,
                    is_final: true,
                    source: None,
                })))
                .await;
        });
        Ok(ServerStream::new(ReceiverStream::new(rx)))
    }

    async fn languages(&self) -> Result<Vec<String>, SttClientError> {
        Ok(vec!["en".to_owned(), "ru".to_owned()])
    }
}

/// Deterministic command interpreter mapping fixture transcripts to intents.
pub struct FakeInterpreter {
    transcript: String,
}

impl FakeInterpreter {
    /// Builds an interpreter that asserts it receives the fixture transcript.
    pub fn new(transcript: &str) -> Self {
        Self {
            transcript: transcript.to_owned(),
        }
    }
}

#[async_trait]
impl CommandInterpreter for FakeInterpreter {
    async fn interpret(
        &self,
        transcript: &str,
        _locale: &str,
    ) -> Result<VoiceCommand, CommandInterpretationError> {
        assert_eq!(transcript, self.transcript);
        // Stand-in for the production LLM classifier: identical transcripts in
        // any language map to the same typed intent, proving the server path
        // below the interpreter is language-agnostic.
        let (intent, volume_level, volume_delta, query) = match transcript {
            "play rock" => (
                Intent::PlayRadio,
                None,
                None,
                Some(RadioQuery {
                    genres: vec!["rock".to_owned()],
                    ..RadioQuery::default()
                }),
            ),
            "play deep rock" => (
                Intent::PlayRadio,
                None,
                None,
                Some(RadioQuery {
                    genres: vec!["jazz".to_owned()],
                    language: Some("de".to_owned()),
                    country_code: Some("DE".to_owned()),
                    ..RadioQuery::default()
                }),
            ),
            "stop" => (Intent::Stop, None, None, None),
            "volume 37" => (Intent::SetVolume, Some(37), None, None),
            "resume" | "продолжай воспроизведение" => {
                (Intent::Resume, None, None, None)
            }
            "louder" | "громче" => (Intent::VolumeChange, None, Some(5), None),
            "quieter" | "тише" => (Intent::VolumeChange, None, Some(-5), None),
            "next" | "дальше" => (Intent::NextStation, None, None, None),
            "previous" | "назад" => (Intent::PreviousStation, None, None, None),
            "like" | "лайк" => (Intent::AddFavorite, None, None, None),
            "show sensors" | "покажи датчики" => {
                (Intent::ShowSensors, None, None, None)
            }
            _ => (Intent::Unknown, None, None, None),
        };
        Ok(VoiceCommand {
            intent,
            query,
            volume_delta,
            volume_level,
        })
    }
}

/// Native-session resolver fake holding a fixed set of token hashes.
#[derive(Default)]
pub struct FakeResolver {
    sessions: Vec<(SecretHash, ActiveSession)>,
}

impl FakeResolver {
    /// Registers one token that resolves to the supplied user and device.
    pub fn new(token: &str, user_id: Uuid, device_id: Uuid) -> Self {
        let sessions = vec![(
            SecretHash::new(Sha256::digest(token.as_bytes()).into()),
            ActiveSession {
                session_id: Uuid::new_v4(),
                user_id,
                device_id,
            },
        )];
        Self { sessions }
    }
}

#[async_trait]
impl NativeSessionResolver for FakeResolver {
    async fn resolve_active_native_session(
        &self,
        access_hash: &SecretHash,
    ) -> Result<Option<ActiveSession>, NativeSessionLookupError> {
        Ok(self
            .sessions
            .iter()
            .find(|(hash, _)| hash == access_hash)
            .map(|(_, session)| *session))
    }
}

/// Station repository fake returning fixture stations with an optional delay.
pub struct FakeRepository {
    stations: Vec<RankedStation>,
    /// Artificial search latency used to exercise timeout paths.
    pub delay: Duration,
}

impl FakeRepository {
    /// Builds a repository that returns the supplied ranked stations.
    pub fn new(stations: Vec<RankedStation>) -> Self {
        Self {
            stations,
            delay: Duration::ZERO,
        }
    }
}

#[async_trait]
impl StationRepository for FakeRepository {
    async fn search(
        &self,
        _query: &SearchQuery,
        constraints: &SearchConstraints,
        _embedding: Option<&rockserver::search::Embedding>,
    ) -> Result<Vec<RankedStation>, RepositoryError> {
        tokio::time::sleep(self.delay).await;
        Ok(self
            .stations
            .iter()
            .take(constraints.limit)
            .cloned()
            .collect())
    }

    async fn check_readiness(&self) -> Result<(), RepositoryError> {
        Ok(())
    }

    async fn get_public(&self, id: &str) -> Result<Option<Station>, RepositoryError> {
        Ok(self
            .stations
            .iter()
            .find(|station| station.station.id == id)
            .map(|station| station.station.clone()))
    }
}
