//! Deterministic fallback tests for query parsing and command interpretation.

use std::sync::Arc;

use tonic::Status;

use crate::providers::llm::client::LlmClient;
use crate::providers::llm::provider::{LlmCommandInterpreter, LlmQueryParser};
use crate::search::{QueryParser, QueryParserInput};
use crate::voice::{CommandInterpreter, Intent};

use super::support::{ScriptedLlmServer, make_config, start_fake_server, status_with_reason};

#[tokio::test]
async fn invalid_model_output_triggers_deterministic_fallback_for_query_parser() {
    let (server, _calls) = ScriptedLlmServer::new();
    server
        .intent_results
        .lock()
        .unwrap()
        .push(Err(status_with_reason(
            Status::failed_precondition("invalid output"),
            "invalid_model_output",
        )));

    let (addr, _shutdown) = start_fake_server(server.clone()).await;
    let config = make_config(addr);
    let client = Arc::new(LlmClient::lazy(config).unwrap());
    let parser = LlmQueryParser::new(client);

    let input = QueryParserInput {
        query: "включи рок".into(),
        locale: "ru-RU".into(),
    };
    let intent = parser.parse(&input).await.unwrap();
    // Deterministic fallback extracted "rock" genre tag
    assert_eq!(intent.tags, vec!["rock"]);
}

#[tokio::test]
async fn volume_phrases_from_live_run_fall_back_end_to_end() {
    let (server, _calls) = ScriptedLlmServer::new();
    // Server produces invalid_model_output on command
    server
        .command_results
        .lock()
        .unwrap()
        .push(Err(status_with_reason(
            Status::failed_precondition("invalid output"),
            "invalid_model_output",
        )));
    server
        .command_results
        .lock()
        .unwrap()
        .push(Err(status_with_reason(
            Status::failed_precondition("invalid output"),
            "invalid_model_output",
        )));

    let (addr, _shutdown) = start_fake_server(server.clone()).await;
    let config = make_config(addr);
    let client = Arc::new(LlmClient::lazy(config).unwrap());
    let interpreter = LlmCommandInterpreter::new(client);

    // 1. «громче» -> VolumeChange(5)
    let cmd1 = interpreter.interpret("громче", "ru").await.unwrap();
    assert_eq!(cmd1.intent, Intent::VolumeChange);
    assert_eq!(cmd1.volume_delta, Some(5));

    // 2. "set volume to 50" -> SetVolume(50)
    let cmd2 = interpreter
        .interpret("set volume to 50", "en")
        .await
        .unwrap();
    assert_eq!(cmd2.intent, Intent::SetVolume);
    assert_eq!(cmd2.volume_level, Some(50));
}
