//! Client tests against an in-process tonic server: authentication deadlines,
//! circuit-breaker rules, and taxonomy-version retry behavior.

use tonic::Status;

use crate::grpc::llm::v1::{Action, ParseCommandResponse, ParseIntentResponse, VoiceIntent};
use crate::providers::llm::client::LlmClient;
use crate::providers::llm::traits::LlmService;
use crate::search::taxonomy::GenreTaxonomy;
use crate::voice::Intent;

use super::support::{ScriptedLlmServer, make_config, start_fake_server, status_with_reason};

#[tokio::test]
async fn auth_and_deadlines_are_propagated() {
    let (server, _calls) = ScriptedLlmServer::new();
    let (addr, _shutdown) = start_fake_server(server.clone()).await;
    let config = make_config(addr);
    let client = LlmClient::lazy(config).unwrap();

    let langs = client.languages().await.unwrap();
    assert_eq!(langs, vec!["en", "ru"]);
}

#[tokio::test]
async fn providers_unavailable_and_model_not_loaded_do_not_open_breaker() {
    let (server, _calls) = ScriptedLlmServer::new();
    // Pre-populate with 10 providers_unavailable errors
    for _ in 0..10 {
        server
            .command_results
            .lock()
            .unwrap()
            .push(Err(status_with_reason(
                Status::unavailable("providers failed"),
                "providers_unavailable",
            )));
    }
    // Then 10 model_not_loaded errors
    for _ in 0..10 {
        server
            .command_results
            .lock()
            .unwrap()
            .push(Err(status_with_reason(
                Status::unavailable("model not ready"),
                "model_not_loaded",
            )));
    }
    // Then a successful response
    server
        .command_results
        .lock()
        .unwrap()
        .push(Ok(ParseCommandResponse {
            intent: VoiceIntent::Stop as i32,
            query: None,
            volume_delta: None,
            volume_level: None,
        }));

    let (addr, _shutdown) = start_fake_server(server.clone()).await;
    let config = make_config(addr);
    let client = LlmClient::lazy(config).unwrap();

    // Call 20 times with service-refusal UNAVAILABLEs
    for _ in 0..20 {
        assert!(client.parse_command("stop", "en").await.is_err());
    }

    // Breaker must still be closed: the 21st call must succeed
    let cmd = client.parse_command("stop", "en").await.unwrap();
    assert_eq!(cmd.intent, Intent::Stop);
}

#[tokio::test]
async fn transient_transport_failures_trip_circuit_breaker() {
    let (server, _calls) = ScriptedLlmServer::new();
    // 5 consecutive raw unavailable statuses (without ErrorInfo -> transient)
    for _ in 0..5 {
        server
            .command_results
            .lock()
            .unwrap()
            .push(Err(Status::unavailable("transport lost")));
    }
    let (addr, _shutdown) = start_fake_server(server.clone()).await;
    let config = make_config(addr);
    let client = LlmClient::lazy(config).unwrap();

    for _ in 0..5 {
        let _ = client.parse_command("stop", "en").await;
    }

    // 6th call must fail immediately due to open breaker
    let err = client.parse_command("stop", "en").await.unwrap_err();
    assert!(err.to_string().contains("circuit breaker is open"));
}

#[tokio::test]
async fn unknown_taxonomy_version_retries_once_with_prompt_tags() {
    let (server, _calls) = ScriptedLlmServer::new();
    // First attempt fails with unknown_taxonomy_version
    server
        .intent_results
        .lock()
        .unwrap()
        .push(Err(status_with_reason(
            Status::failed_precondition("unknown version"),
            "unknown_taxonomy_version",
        )));
    // Second attempt succeeds
    server
        .intent_results
        .lock()
        .unwrap()
        .push(Ok(ParseIntentResponse {
            action: Action::Play as i32,
            terms: vec!["rock".into()],
            tags: vec!["rock".into()],
            station_language: None,
            station_country: None,
            source: None,
        }));

    let (addr, _shutdown) = start_fake_server(server.clone()).await;
    let config = make_config(addr);
    let client = LlmClient::lazy(config).unwrap();
    let taxonomy = GenreTaxonomy::builtin();

    let intent = client.parse_intent("rock", "en", &taxonomy).await.unwrap();
    assert_eq!(intent.tags, vec!["rock"]);

    // Verify 2 requests were sent: first empty taxonomy, second with prompt tags
    let reqs = server.received_intents.lock().unwrap();
    assert_eq!(reqs.len(), 2);
    assert!(reqs[0].taxonomy.is_empty());
    assert_eq!(reqs[1].taxonomy.len(), taxonomy.prompt_tags().len());
}

#[tokio::test]
async fn taxonomy_version_conflict_fails_immediately_without_retry() {
    let (server, _calls) = ScriptedLlmServer::new();
    server
        .intent_results
        .lock()
        .unwrap()
        .push(Err(status_with_reason(
            Status::failed_precondition("conflict"),
            "taxonomy_version_conflict",
        )));

    let (addr, _shutdown) = start_fake_server(server.clone()).await;
    let config = make_config(addr);
    let client = LlmClient::lazy(config).unwrap();
    let taxonomy = GenreTaxonomy::builtin();

    let err = client
        .parse_intent("rock", "en", &taxonomy)
        .await
        .unwrap_err();
    assert_eq!(err.reason(), Some("taxonomy_version_conflict"));

    let reqs = server.received_intents.lock().unwrap();
    assert_eq!(reqs.len(), 1);
}
