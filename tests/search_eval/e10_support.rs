//! Stand components of the E10 latency evaluation: a deterministic in-process
//! `llm.v1` gRPC service with an injected per-call delay (the stand replaces the
//! external YandexGPT provider, whose network time rockserver cannot reproduce
//! offline), a buffered `stt.v1`-shaped fake that finalizes after `Commit`, and
//! a hand-rolled voice WebSocket client.

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use rockserver::{
    grpc::{
        llm::v1::{
            Action, LanguagesRequest, LanguagesResponse, ParseCommandRequest, ParseCommandResponse,
            ParseIntentRequest, ParseIntentResponse, ResponseSource, VoiceIntent,
            llm_server::{Llm, LlmServer},
        },
        stt::v1::{Ready, ServerEvent, Transcript, client_event, server_event},
    },
    providers::stt::{ClientStream, ServerStream, SttClientError, SttService},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::mpsc,
};
use tokio_stream::{StreamExt, wrappers::ReceiverStream};
use tonic::{Request, Response, Status};

/// The `llm.v1` service backed by the stand: every `ParseIntent` call sleeps
/// `delay` before answering a well-formed echoed intent, or fails like an
/// unavailable transport when `fail` is set (the fallback-path measurement).
pub struct StandLlm {
    delay: Duration,
    fail: bool,
}

impl StandLlm {
    /// Creates the stand service with one injected per-call latency.
    pub fn new(delay: Duration, fail: bool) -> Self {
        Self { delay, fail }
    }

    /// Serves the stand on an ephemeral loopback port and returns its address.
    pub async fn serve(self) -> std::io::Result<String> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let address = listener.local_addr().unwrap().to_string();
        tokio::spawn(async move {
            let _ = tonic::transport::Server::builder()
                .add_service(LlmServer::new(self))
                .serve_with_incoming(tokio_stream::wrappers::TcpListenerStream::new(listener))
                .await;
        });
        Ok(address)
    }
}

#[async_trait]
impl Llm for StandLlm {
    async fn languages(
        &self,
        _request: Request<LanguagesRequest>,
    ) -> Result<Response<LanguagesResponse>, Status> {
        Ok(Response::new(LanguagesResponse {
            languages: vec!["en".to_owned(), "ru".to_owned()],
        }))
    }

    async fn parse_intent(
        &self,
        request: Request<ParseIntentRequest>,
    ) -> Result<Response<ParseIntentResponse>, Status> {
        if !self.delay.is_zero() {
            tokio::time::sleep(self.delay).await;
        }
        if self.fail {
            return Err(Status::unavailable("stand LLM transport failure"));
        }
        // A bounded, contract-valid echo intent: the first whitespace tokens of
        // the request, already inside the 32×64 limits of the response mapping.
        let terms: Vec<String> = request
            .into_inner()
            .text
            .split_whitespace()
            .take(8)
            .map(|token| token.chars().take(64).collect())
            .collect();
        Ok(Response::new(ParseIntentResponse {
            action: Action::Play as i32,
            terms,
            tags: Vec::new(),
            station_language: None,
            station_country: None,
            source: Some(ResponseSource {
                provider: "stand-llm".to_owned(),
                model: "echo".to_owned(),
                fallback_used: false,
            }),
        }))
    }

    async fn parse_command(
        &self,
        _request: Request<ParseCommandRequest>,
    ) -> Result<Response<ParseCommandResponse>, Status> {
        Ok(Response::new(ParseCommandResponse {
            intent: VoiceIntent::Unknown as i32,
            ..Default::default()
        }))
    }
}

/// Buffered `stt.v1`-shaped fake: `Ready` after `Start`, then the next
/// transcript of the session's communication language, `finalize_delay` after
/// `Commit`, mirroring the production buffered providers of ru/en with the
/// service's own finalize time set to the stand's value (zero by default: the
/// stand measures the rockserver budget).
#[derive(Clone)]
pub struct StandStt {
    transcripts: Arc<Vec<(String, Vec<String>)>>,
    finalize_delay: Duration,
    next: Arc<std::sync::atomic::AtomicUsize>,
}

impl StandStt {
    /// Creates the fake service with one transcript rotation per language.
    pub fn new(transcripts: Vec<(String, Vec<String>)>, finalize_delay: Duration) -> Arc<Self> {
        Arc::new(Self {
            transcripts: Arc::new(transcripts),
            finalize_delay,
            next: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        })
    }

    /// Deterministically selects the transcript of one session by its language.
    fn transcript_for(&self, language: &str) -> String {
        let Some((_, candidates)) = self
            .transcripts
            .iter()
            .find(|(code, _)| code == language)
            .or_else(|| self.transcripts.first())
        else {
            return String::new();
        };
        let index = self.next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        candidates[index % candidates.len()].clone()
    }
}

#[async_trait]
impl SttService for StandStt {
    async fn recognize(&self, requests: ClientStream) -> Result<ServerStream, SttClientError> {
        let (tx, rx) = mpsc::channel::<Result<ServerEvent, Status>>(16);
        let this = self.clone();
        tokio::spawn(async move {
            let mut requests = requests;
            let Some(first) = requests.next().await else {
                return;
            };
            let Some(client_event::Event::Start(start)) = first.event else {
                return;
            };
            let transcript = this.transcript_for(&start.language);
            let ready = Ok(ServerEvent {
                event: Some(server_event::Event::Ready(Ready {})),
            });
            if tx.send(ready).await.is_err() {
                return;
            }
            let mut committed = false;
            while let Some(next) = requests.next().await {
                if matches!(next.event, Some(client_event::Event::Commit(_))) {
                    committed = true;
                    break;
                }
            }
            if committed {
                if !this.finalize_delay.is_zero() {
                    tokio::time::sleep(this.finalize_delay).await;
                }
                let final_event = Ok(ServerEvent {
                    event: Some(server_event::Event::Transcript(Transcript {
                        text: transcript,
                        is_final: true,
                        source: None,
                    })),
                });
                let _ = tx.send(final_event).await;
            }
        });
        Ok(ServerStream::new(ReceiverStream::new(rx)))
    }

    async fn languages(&self) -> Result<Vec<String>, SttClientError> {
        Ok(vec!["en".to_owned(), "ru".to_owned()])
    }
}

/// Client-masked frame writer for text and binary frames.
pub async fn write_frame(stream: &mut TcpStream, opcode: u8, payload: &[u8]) {
    let mut frame = vec![0x80 | opcode];
    match payload.len() {
        length @ 0..=125 => frame.push(0x80 | length as u8),
        length if length <= usize::from(u16::MAX) => {
            frame.push(0x80 | 126);
            frame.extend_from_slice(&(length as u16).to_be_bytes());
        }
        length => {
            frame.push(0x80 | 127);
            frame.extend_from_slice(&(length as u64).to_be_bytes());
        }
    }
    let mask = [1_u8, 2, 3, 4];
    frame.extend_from_slice(&mask);
    frame.extend(
        payload
            .iter()
            .enumerate()
            .map(|(index, byte)| byte ^ mask[index % 4]),
    );
    stream.write_all(&frame).await.unwrap();
}

/// Upgrades with the deployment bearer, sends the start frame, and returns the
/// socket after the server accepted the session (`ready` still unread).
pub async fn open_stream(address: &str, bearer: &str, locale: &str) -> TcpStream {
    let mut stream = TcpStream::connect(address).await.unwrap();
    stream
        .write_all(
            format!(
                "GET /api/v1/voice/stream HTTP/1.1\r\nHost: {address}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nAuthorization: Bearer {bearer}\r\n\r\n"
            )
            .as_bytes(),
        )
        .await
        .unwrap();
    let mut response = Vec::new();
    loop {
        let byte = stream.read_u8().await.unwrap();
        response.push(byte);
        if response.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    let response = String::from_utf8(response).unwrap();
    assert!(
        response.starts_with("HTTP/1.1 101"),
        "upgrade failed: {response}"
    );
    write_frame(
        &mut stream,
        0x1,
        format!(r#"{{"type":"start","sample_rate_hz":16000,"locale":"{locale}"}}"#).as_bytes(),
    )
    .await;
    stream
}

/// Sends one binary frame of the given size.
pub async fn send_audio_frame(stream: &mut TcpStream, size: usize) {
    write_frame(stream, 0x2, &vec![0_u8; size]).await;
}

/// Sends the commit frame.
pub async fn commit(stream: &mut TcpStream) {
    write_frame(stream, 0x1, br#"{"type":"commit"}"#).await;
}

/// Reads one server text frame as JSON within fifteen seconds (the voice
/// budget itself is five seconds; the margin keeps failure diagnostics).
pub async fn read_frame(stream: &mut TcpStream) -> serde_json::Value {
    let first = tokio::time::timeout(Duration::from_secs(15), stream.read_u8())
        .await
        .expect("a server frame must arrive")
        .unwrap();
    let opcode = first & 0x0f;
    let second = stream.read_u8().await.unwrap();
    assert_eq!(second & 0x80, 0, "server frames are never masked");
    let length = match second & 0x7f {
        value @ 0..=125 => usize::from(value),
        126 => usize::from(stream.read_u16().await.unwrap()),
        127 => usize::try_from(stream.read_u64().await.unwrap()).unwrap(),
        _ => unreachable!(),
    };
    let mut payload = vec![0; length];
    stream.read_exact(&mut payload).await.unwrap();
    assert_eq!(opcode, 0x1, "the server only sends text frames");
    serde_json::from_slice(&payload).unwrap()
}
