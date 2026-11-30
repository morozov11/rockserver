//! Shared fixture of the E7 voice-proxy suite: a deterministic in-process fake of
//! the `stt.v1` contract and a hand-rolled voice WebSocket client.

use std::{
    net::SocketAddr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use async_trait::async_trait;
use axum::Router;
use http_body_util::BodyExt;
use rockserver::{
    grpc::stt::v1::{
        Error as ErrorEvent, ErrorCode, Ready, ServerEvent, Start, Transcript, client_event,
        server_event,
    },
    http::{TEST_API_BEARER_TOKEN, router_with_services_and_bearer_token},
    providers::stt::{ClientStream, ServerStream, SttClientError, SttService},
    search::SearchService,
};
use serde_json::Value;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::mpsc,
};
use tokio_stream::{StreamExt, wrappers::ReceiverStream};
/// One 16 kHz PCM frame the public protocol accepts per binary message.
pub const MAX_CHUNK_BYTES: usize = 32 * 1024;
/// Full frames that still fit the 60-second public limit (a whole extra second is cut).
pub const FRAMES_WITHIN_LIMIT: usize = 59;

/// What the fake service does with one recognition session.
#[derive(Clone, Debug)]
pub enum Behaviour {
    /// Buffered provider: the single final (possibly empty for silence) after `Commit`.
    FinalAfterCommit(String),
    /// Rejects `Start` with the typed error instead of `Ready`.
    RejectStart(ErrorCode),
    /// Answers `Ready`, then fails with the typed error once audio or commit arrives.
    FailAfterReady(ErrorCode),
    /// Streaming provider: interim transcripts, then the final after `Commit`.
    Partials(Vec<String>),
    /// Streaming provider that finalizes on its own before the client commits.
    FinalBeforeCommit(String),
    /// Closes the stream without a final and without an error once audio arrives.
    CloseWithoutFinal,
}

/// Deterministic in-process fake of the `stt.v1` contract.
#[derive(Clone, Default)]
pub struct FakeStt {
    pub behaviour: Option<Behaviour>,
    pub starts: Arc<Mutex<Vec<Start>>>,
    pub commits: Arc<AtomicUsize>,
    pub cancels: Arc<AtomicUsize>,
    pub audio_bytes: Arc<AtomicUsize>,
    /// Released recognition streams: every session must end here exactly once.
    pub drops: Arc<AtomicUsize>,
}

impl FakeStt {
    pub fn new(behaviour: Behaviour) -> Arc<Self> {
        Arc::new(Self {
            behaviour: Some(behaviour),
            ..Self::default()
        })
    }

    /// Language and sample rate announced to the service by the first session.
    pub fn start(&self) -> Start {
        self.starts.lock().unwrap()[0].clone()
    }

    pub fn commits(&self) -> usize {
        self.commits.load(Ordering::SeqCst)
    }

    pub fn audio_bytes(&self) -> usize {
        self.audio_bytes.load(Ordering::SeqCst)
    }
}

/// Counts a released recognition stream when the fake's pump task ends.
pub struct ReleaseOnDrop(pub Arc<AtomicUsize>);

impl Drop for ReleaseOnDrop {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

#[async_trait]
impl SttService for FakeStt {
    async fn recognize(&self, requests: ClientStream) -> Result<ServerStream, SttClientError> {
        let (tx, rx) = mpsc::channel::<Result<ServerEvent, tonic::Status>>(16);
        let this = self.clone();
        tokio::spawn(async move {
            let _release = ReleaseOnDrop(Arc::clone(&this.drops));
            let mut requests = requests;
            let event = |event| Ok(ServerEvent { event: Some(event) });
            let transcript = |text: &str, is_final: bool| {
                event(server_event::Event::Transcript(Transcript {
                    text: text.to_owned(),
                    is_final,
                    source: None,
                }))
            };
            let error = |code: ErrorCode| {
                event(server_event::Event::Error(ErrorEvent {
                    code: code as i32,
                    message: "fake service detail that must not reach users".to_owned(),
                }))
            };

            let Some(first) = requests.next().await else {
                return;
            };
            let Some(client_event::Event::Start(start)) = first.event else {
                return;
            };
            this.starts.lock().unwrap().push(start);
            let Some(behaviour) = this.behaviour.clone() else {
                return;
            };
            if let Behaviour::RejectStart(code) = behaviour {
                let _ = tx.send(error(code)).await;
                return;
            }
            if tx
                .send(event(server_event::Event::Ready(Ready {})))
                .await
                .is_err()
            {
                return;
            }

            // Behaviours reacting to the first audio stop reading the request side
            // there; buffered providers keep draining until the commit.
            let reacts_to_audio = matches!(
                behaviour,
                Behaviour::FailAfterReady(_)
                    | Behaviour::FinalBeforeCommit(_)
                    | Behaviour::CloseWithoutFinal
            );
            let mut committed = false;
            while let Some(next) = requests.next().await {
                match next.event {
                    Some(client_event::Event::Audio(audio)) => {
                        this.audio_bytes.fetch_add(audio.len(), Ordering::SeqCst);
                    }
                    Some(client_event::Event::Commit(_)) => {
                        this.commits.fetch_add(1, Ordering::SeqCst);
                        committed = true;
                    }
                    Some(client_event::Event::Cancel(_)) => {
                        this.cancels.fetch_add(1, Ordering::SeqCst);
                        return;
                    }
                    _ => {}
                }
                if committed || reacts_to_audio {
                    break;
                }
            }

            match behaviour {
                Behaviour::FailAfterReady(code) => {
                    let _ = tx.send(error(code)).await;
                }
                Behaviour::CloseWithoutFinal => {}
                Behaviour::FinalBeforeCommit(text) => {
                    let _ = tx.send(transcript(&text, true)).await;
                    // The contract's single final is spent: a later commit only
                    // closes the session instead of producing a second final.
                    while let Some(next) = requests.next().await {
                        match next.event {
                            Some(client_event::Event::Commit(_)) => {
                                this.commits.fetch_add(1, Ordering::SeqCst);
                                break;
                            }
                            Some(client_event::Event::Cancel(_)) => {
                                this.cancels.fetch_add(1, Ordering::SeqCst);
                                return;
                            }
                            _ => {}
                        }
                    }
                }
                Behaviour::FinalAfterCommit(text) if committed => {
                    let _ = tx.send(transcript(&text, true)).await;
                }
                Behaviour::Partials(partials) if committed => {
                    for partial in &partials {
                        if tx.send(transcript(partial, false)).await.is_err() {
                            return;
                        }
                    }
                    let _ = tx.send(transcript("calm jazz", true)).await;
                }
                // The client left before committing: no final is ever produced.
                _ => {}
            }
        });
        Ok(ServerStream::new(ReceiverStream::new(rx)))
    }

    async fn languages(&self) -> Result<Vec<String>, SttClientError> {
        Ok(vec!["en".to_owned(), "ru".to_owned()])
    }
}

// ---------------------------------------------------------------------------
// Transport helpers
// ---------------------------------------------------------------------------

/// Serves one router and returns its address.
pub async fn serve(app: Router) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    address
}

/// Router with the fake STT service and the deployment bearer (no anonymous quota).
pub fn app_with_stt(stt: Arc<FakeStt>) -> Router {
    router_with_services_and_bearer_token(
        SearchService::new(Arc::new(
            rockserver::search::InMemoryStationRepository::with_builtin_catalog().unwrap(),
        )),
        Some(Arc::clone(&stt) as Arc<dyn SttService>),
        Duration::from_secs(5),
        TEST_API_BEARER_TOKEN,
    )
}

/// Client-masked frame writer for text, binary, and close frames.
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

/// Upgrades with the deployment bearer and sends the start frame.
///
/// `extra` is spliced into the start JSON, for example `,"locale":"ru-RU"`.
pub async fn open_stream(address: SocketAddr, extra: &str) -> TcpStream {
    let mut stream = TcpStream::connect(address).await.unwrap();
    stream
        .write_all(
            format!(
                "GET /api/v1/voice/stream HTTP/1.1\r\nHost: {address}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nAuthorization: Bearer {TEST_API_BEARER_TOKEN}\r\n\r\n"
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
        format!(r#"{{"type":"start","sample_rate_hz":16000{extra}}}"#).as_bytes(),
    )
    .await;
    stream
}

/// Sends one binary frame of the given size.
pub async fn send_audio_frame(stream: &mut TcpStream, size: usize) {
    write_frame(stream, 0x2, &vec![0_u8; size]).await;
}

pub async fn commit(stream: &mut TcpStream) {
    write_frame(stream, 0x1, br#"{"type":"commit"}"#).await;
}

pub async fn cancel(stream: &mut TcpStream) {
    write_frame(stream, 0x1, br#"{"type":"cancel"}"#).await;
}

/// Reads one server text frame as JSON within five seconds.
pub async fn read_frame(stream: &mut TcpStream) -> Value {
    let first = tokio::time::timeout(Duration::from_secs(5), stream.read_u8())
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

/// Reads frames until one of `kind` arrives; unrelated frames are skipped.
pub async fn read_until(stream: &mut TcpStream, kind: &str) -> Value {
    for _ in 0..20 {
        let frame = read_frame(stream).await;
        if frame["type"] == kind {
            return frame;
        }
    }
    panic!("frame of kind {kind} never arrived");
}

pub async fn response_body(response: axum::response::Response) -> Value {
    let body = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&body).unwrap()
}

/// Waits until the predicate holds, failing the test after roughly five seconds.
pub async fn wait_until(mut predicate: impl FnMut() -> bool) {
    for _ in 0..250 {
        if predicate() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(predicate(), "condition was not met in time");
}

/// Runs the buffered cycle up to `ready` and returns the socket.
pub async fn ready_socket(stt: &Arc<FakeStt>) -> (TcpStream, SocketAddr) {
    let address = serve(app_with_stt(Arc::clone(stt))).await;
    let mut stream = open_stream(address, "").await;
    assert_eq!(read_frame(&mut stream).await["type"], "ready");
    (stream, address)
}
