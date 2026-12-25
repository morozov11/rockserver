//! Deterministic fake v2 Home Assistant bridge over the real WebSocket endpoint.

use std::{collections::HashMap, net::SocketAddr, sync::Arc, time::Duration};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::{
    sync::{mpsc, oneshot, watch},
    task::JoinHandle,
};
use uuid::Uuid;

use super::ws::{Frame, WsClient};

/// Decoded server-to-bridge binary recording chunk frame.
#[derive(Debug)]
pub struct ChunkFrame {
    pub version: u8,
    pub recording_id: Uuid,
    pub seq: u32,
    pub payload: Vec<u8>,
}

/// Decodes `[version u8][recording_id 16 bytes][seq u32 BE][payload]`.
pub fn decode_chunk_frame(frame: &[u8]) -> ChunkFrame {
    assert!(frame.len() > 21, "chunk frame carries header and payload");
    let version = frame[0];
    let recording_id = Uuid::from_slice(&frame[1..17]).expect("16-byte recording UUID");
    let seq = u32::from_be_bytes([frame[17], frame[18], frame[19], frame[20]]);
    ChunkFrame {
        version,
        recording_id,
        seq,
        payload: frame[21..].to_vec(),
    }
}

fn sha_hex(bytes: &[u8]) -> String {
    let mut digest = Sha256::new();
    digest.update(bytes);
    digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Ready-response policy for the fake bridge driver.
#[derive(Clone, Debug)]
pub enum ReadyMode {
    /// Echo actual received chunk bytes/sha/size and the finish source duration.
    PassthroughEcho,
    /// Send fixed transcode ready values.
    Ogg {
        duration_ms: i64,
        byte_size: i64,
        sha: [u8; 32],
    },
    /// Reject the recording with a bounded `recording.error` code.
    RemoteError(String),
    /// Send a passthrough-mismatched ready report.
    BadReady,
    /// Never answer `recording.ready` (drives timeout handling).
    NoReady,
}

/// Commit-response policy for the fake bridge driver.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CommitMode {
    Ack,
    NoAck,
}

/// Per-test fake bridge response configuration.
#[derive(Clone, Debug)]
pub struct DriverConfig {
    pub ready: ReadyMode,
    pub commit: CommitMode,
}

impl Default for DriverConfig {
    fn default() -> Self {
        Self {
            ready: ReadyMode::PassthroughEcho,
            commit: CommitMode::Ack,
        }
    }
}

/// Shared observation log written by the fake bridge driver.
#[derive(Clone, Default)]
pub struct BridgeLog {
    pub starts: Vec<Value>,
    pub chunks: HashMap<Uuid, Vec<u8>>,
    pub chunk_seqs: HashMap<Uuid, Vec<u32>>,
    pub finishes: Vec<Value>,
    pub discards: Vec<Value>,
    pub commits: Vec<Value>,
    pub settings: Vec<Value>,
    pub sent: Vec<Value>,
}

/// Control commands executed by the fake bridge task over its live socket.
enum DriverCommand {
    /// Sends a v2 heartbeat updating bridge capabilities and acknowledges the heartbeat reply.
    UpdateCapabilities {
        caps: Vec<String>,
        ack: oneshot::Sender<()>,
    },
}

/// Running fake bridge driver task with a shared log and explicit stop handle.
pub struct RunningBridge {
    pub log: Arc<std::sync::Mutex<BridgeLog>>,
    stop: watch::Sender<bool>,
    command: mpsc::UnboundedSender<DriverCommand>,
    task: JoinHandle<()>,
}

impl RunningBridge {
    /// Stops the driver, awaits task completion, and returns a snapshot of its log.
    pub async fn stop(self) -> BridgeLog {
        let _ = self.stop.send(true);
        self.task.await.expect("bridge driver task must finish");
        self.log.lock().unwrap().clone()
    }

    /// Sends a v2 heartbeat with new recording capabilities and waits for the server reply.
    pub async fn update_capabilities(&self, recording_capabilities: &[&str]) {
        let caps = recording_capabilities
            .iter()
            .map(|value| (*value).to_owned())
            .collect();
        let (ack, ack_rx) = oneshot::channel();
        if self
            .command
            .send(DriverCommand::UpdateCapabilities { caps, ack })
            .is_ok()
        {
            let _ = tokio::time::timeout(Duration::from_secs(2), ack_rx).await;
        }
    }
}

/// Opens the real bridge WebSocket, performs a strict v2 hello, and starts the driver loop.
pub async fn connect_bridge(
    address: SocketAddr,
    token: &str,
    recording_capabilities: &[&str],
    config: DriverConfig,
) -> RunningBridge {
    let mut client = WsClient::connect(address, token)
        .await
        .expect("bridge WebSocket upgrade must succeed");
    let hello = json!({
        "type": "integration.hello",
        "protocol_version": 2,
        "recording_capabilities": recording_capabilities,
    });
    assert!(client.send_json(&hello).await, "send v2 hello");
    let welcome = client.read_json().await.expect("v2 welcome frame");
    assert_eq!(welcome["type"], "integration.welcome");
    assert_eq!(welcome["protocol_version"], 2);
    assert_eq!(welcome["capabilities"], json!(["recordings"]));
    assert!(welcome["recording_enabled"].is_boolean());
    assert!(
        client
            .send_json(&json!({
                "type": "integration.snapshot",
                "revision": 1,
                "sensors": [],
            }))
            .await
    );
    let ack = client.read_json().await.expect("snapshot ack");
    assert_eq!(ack, json!({"type": "integration.ack", "revision": 1}));

    let log = Arc::new(std::sync::Mutex::new(BridgeLog::default()));
    let (stop, stop_rx) = watch::channel(false);
    let (command, command_rx) = mpsc::unbounded_channel();
    let task_log = Arc::clone(&log);
    let task = tokio::spawn(async move {
        run_driver(client, config, task_log, stop_rx, command_rx).await;
    });
    RunningBridge {
        log,
        stop,
        command,
        task,
    }
}

struct RecState {
    chunks: Vec<u8>,
    next_seq: u32,
}

async fn run_driver(
    mut client: WsClient,
    config: DriverConfig,
    log: Arc<std::sync::Mutex<BridgeLog>>,
    mut stop: watch::Receiver<bool>,
    mut commands: mpsc::UnboundedReceiver<DriverCommand>,
) {
    let mut states: HashMap<Uuid, RecState> = HashMap::new();
    let mut pending_heartbeat_ack: Option<oneshot::Sender<()>> = None;
    loop {
        tokio::select! {
            biased;
            changed = stop.changed() => {
                if changed.is_err() || *stop.borrow() {
                    break;
                }
            }
            command = commands.recv() => {
                let Some(DriverCommand::UpdateCapabilities { caps, ack }) = command else {
                    break;
                };
                let heartbeat = json!({
                    "type": "integration.heartbeat",
                    "recording_capabilities": caps,
                });
                if !client.send_json(&heartbeat).await {
                    break;
                }
                pending_heartbeat_ack = Some(ack);
            }
            frame = client.read_frame() => {
                let Some(frame) = frame else { break; };
                match frame {
                    Frame::Close => break,
                    Frame::Text(value) => {
                        let Some(kind) = value["type"].as_str() else { continue; };
                        if kind == "integration.heartbeat" {
                            if let Some(ack) = pending_heartbeat_ack.take() {
                                let _ = ack.send(());
                            }
                            continue;
                        }
                        match kind {
                            "recording.start" => {
                                let id = parse_id(&value);
                                states.insert(id, RecState { chunks: Vec::new(), next_seq: 0 });
                                log.lock().unwrap().starts.push(value);
                            }
                            "recording.finish" => {
                                let id = parse_id(&value);
                                log.lock().unwrap().finishes.push(value.clone());
                                let response = build_ready_response(&value, id, &config, states.get(&id));
                                if let Some(response) = response {
                                    if !client.send_json(&response).await { break; }
                                    log.lock().unwrap().sent.push(response);
                                }
                            }
                            "recording.commit" => {
                                log.lock().unwrap().commits.push(value.clone());
                                if config.commit == CommitMode::Ack {
                                    let response = json!({
                                        "type": "recording.committed",
                                        "recording_id": parse_id(&value).to_string(),
                                    });
                                    if !client.send_json(&response).await { break; }
                                    log.lock().unwrap().sent.push(response);
                                }
                            }
                            "recording.discard" => {
                                log.lock().unwrap().discards.push(value);
                            }
                            "recording.settings" => {
                                log.lock().unwrap().settings.push(value);
                            }
                            _ => {}
                        }
                    }
                    Frame::Binary(bytes) => {
                        let chunk = decode_chunk_frame(&bytes);
                        assert_eq!(chunk.version, 1, "binary frame version");
                        assert!(!chunk.payload.is_empty(), "chunk payload non-empty");
                        assert!(chunk.payload.len() <= 16 * 1024, "chunk payload <= 16 KiB");
                        let state = states
                            .get_mut(&chunk.recording_id)
                            .expect("chunk belongs to a started recording");
                        assert_eq!(chunk.seq, state.next_seq, "sequential recording chunk");
                        state.next_seq += 1;
                        state.chunks.extend_from_slice(&chunk.payload);
                        let mut log = log.lock().unwrap();
                        log.chunk_seqs
                            .entry(chunk.recording_id)
                            .or_default()
                            .push(chunk.seq);
                        log.chunks
                            .entry(chunk.recording_id)
                            .or_default()
                            .extend_from_slice(&chunk.payload);
                    }
                    Frame::Ping | Frame::Pong => {}
                }
            }
        }
    }
}

fn parse_id(value: &Value) -> Uuid {
    Uuid::parse_str(value["recording_id"].as_str().expect("recording_id string"))
        .expect("valid recording UUID")
}

fn build_ready_response(
    finish: &Value,
    id: Uuid,
    config: &DriverConfig,
    state: Option<&RecState>,
) -> Option<Value> {
    match &config.ready {
        ReadyMode::PassthroughEcho => {
            let state = state.expect("passthrough finish has chunks state");
            let source_duration = finish["source_duration_ms"].as_i64().unwrap_or(0);
            Some(json!({
                "type": "recording.ready",
                "recording_id": id.to_string(),
                "byte_size": state.chunks.len() as i64,
                "sha256": sha_hex(&state.chunks),
                "duration_ms": source_duration,
            }))
        }
        ReadyMode::Ogg {
            duration_ms,
            byte_size,
            sha,
        } => Some(json!({
            "type": "recording.ready",
            "recording_id": id.to_string(),
            "byte_size": byte_size,
            "sha256": sha.iter().map(|byte| format!("{byte:02x}")).collect::<String>(),
            "duration_ms": duration_ms,
        })),
        ReadyMode::RemoteError(code) => Some(json!({
            "type": "recording.error",
            "recording_id": id.to_string(),
            "code": code,
        })),
        ReadyMode::BadReady => {
            let source_duration = finish["source_duration_ms"].as_i64().unwrap_or(0);
            let expected_size = finish["expected_byte_size"]
                .as_i64()
                .unwrap_or(1)
                .saturating_add(1);
            Some(json!({
                "type": "recording.ready",
                "recording_id": id.to_string(),
                "byte_size": expected_size,
                "sha256": "00".repeat(32),
                "duration_ms": source_duration,
            }))
        }
        ReadyMode::NoReady => None,
    }
}
