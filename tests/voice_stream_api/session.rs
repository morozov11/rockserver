//! End-to-end WebSocket session runners on the test harness.

use std::sync::Arc;

use serde_json::Value;
use tokio::net::TcpStream;

use rockserver::device_control::{
    CommandResult, CommandStatus, DeviceCommand, DeviceControlStore, DomainError, Timestamp,
};

use super::harness::Harness;
use super::transport::{
    read_http_headers, read_json_frame, server, start, websocket_request, write_client_frame,
};

impl Harness {
    /// Starts a fresh test server and opens a raw WebSocket connection to it.
    pub async fn connect(&self, token: Option<&str>) -> (TcpStream, tokio::task::JoinHandle<()>) {
        let (address, server) = server(self.app.clone()).await;
        (websocket_request(address, token).await, server)
    }

    /// Runs one command-intent session to a succeeded terminal and returns the
    /// routed device command together with the terminal result frame.
    pub async fn run_success_pair(&self) -> (DeviceCommand, Value) {
        self.run_terminal(CommandStatus::Succeeded, "succeeded")
            .await
    }

    /// Runs one command-intent session end to end and returns the routed device
    /// command together with the terminal result frame for intent-echo checks.
    pub async fn run_terminal(
        &self,
        terminal_status: CommandStatus,
        expected_status: &str,
    ) -> (DeviceCommand, Value) {
        let mut target_messages = self.target_messages.lock().unwrap().take().unwrap();
        let router = self.router.clone();
        let registry = self.registry.clone();
        let store: Arc<dyn DeviceControlStore> = self.store.clone();
        let owner_id = self.owner_id;
        let device_id = self.device_id;
        let connection_id = self.connection_id;
        let failed = terminal_status == CommandStatus::Failed;
        let responder = tokio::spawn(async move {
            loop {
                let frame = target_messages.recv().await.unwrap();
                if frame.kind != "device.command" {
                    continue;
                }
                let command: DeviceCommand = serde_json::from_value(frame.payload).unwrap();
                router
                    .result(
                        &registry,
                        Some(&store),
                        owner_id,
                        device_id,
                        connection_id,
                        CommandResult {
                            command_id: command.command_id,
                            error: failed.then(|| DomainError {
                                code: "device_failure".to_owned(),
                                message: "Device command failed.".to_owned(),
                                request_id: "test-device-command".to_owned(),
                                details: Default::default(),
                            }),
                            status: terminal_status,
                            completed_at: Timestamp::parse("2026-09-09T00:00:00Z").unwrap(),
                        },
                    )
                    .await
                    .unwrap();
                return command;
            }
        });
        let (mut stream, server) = self.connect(Some("native-token")).await;
        assert!(
            read_http_headers(&mut stream)
                .await
                .starts_with("HTTP/1.1 101 Switching Protocols")
        );
        start(&mut stream, true, 16_000).await;
        let ready = read_json_frame(&mut stream).await;
        assert_eq!(ready["source_device_id"], self.device_id.to_string());
        assert_eq!(ready["surface_id"], "voice.main");
        write_client_frame(&mut stream, 0x1, br#"{"type":"commit"}"#).await;
        assert_eq!(read_json_frame(&mut stream).await["type"], "transcript");
        let result = read_json_frame(&mut stream).await;
        assert_eq!(result["type"], "result");
        assert_eq!(result["status"], expected_status);
        assert!(result.get("transcript").is_none());
        assert!(result.get("stations").is_none());
        let command = responder.await.unwrap();
        server.abort();
        (command, result)
    }

    /// Runs one session and returns the error code from its terminal error frame.
    pub async fn run_error(&self) -> String {
        let (mut stream, server) = self.connect(Some("native-token")).await;
        assert!(
            read_http_headers(&mut stream)
                .await
                .starts_with("HTTP/1.1 101 Switching Protocols")
        );
        start(&mut stream, true, 16_000).await;
        assert_eq!(read_json_frame(&mut stream).await["type"], "ready");
        write_client_frame(&mut stream, 0x1, br#"{"type":"commit"}"#).await;
        let first = read_json_frame(&mut stream).await;
        let error = if first["type"] == "transcript" {
            read_json_frame(&mut stream).await
        } else {
            first
        };
        server.abort();
        error["code"].as_str().unwrap().to_owned()
    }

    /// Runs one session whose terminal frame is produced without a device command
    /// (favourites) and returns that terminal frame for inspection.
    pub async fn run_direct_result(&self) -> Value {
        let (mut stream, server) = self.connect(Some("native-token")).await;
        assert!(
            read_http_headers(&mut stream)
                .await
                .starts_with("HTTP/1.1 101 Switching Protocols")
        );
        start(&mut stream, true, 16_000).await;
        assert_eq!(read_json_frame(&mut stream).await["type"], "ready");
        write_client_frame(&mut stream, 0x1, br#"{"type":"commit"}"#).await;
        assert_eq!(read_json_frame(&mut stream).await["type"], "transcript");
        let result = read_json_frame(&mut stream).await;
        server.abort();
        result
    }

    /// Starts a session and returns the code of the error emitted before ready.
    pub async fn run_start_error(&self) -> String {
        let (mut stream, server) = self.connect(Some("native-token")).await;
        assert!(
            read_http_headers(&mut stream)
                .await
                .starts_with("HTTP/1.1 101 Switching Protocols")
        );
        start(&mut stream, true, 16_000).await;
        let error = read_json_frame(&mut stream).await;
        server.abort();
        error["code"].as_str().unwrap().to_owned()
    }
}
