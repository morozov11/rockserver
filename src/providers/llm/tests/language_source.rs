//! Language capability mapping tests for the LLM language source adapter.

use std::sync::Arc;

use crate::grpc::llm::v1::LanguagesResponse;
use crate::languages::{ServiceLanguageSource, ServiceLanguageStatus};
use crate::providers::llm::client::LlmClient;
use crate::providers::llm::language_source::LlmLanguageSource;

use super::support::{ScriptedLlmServer, make_config, start_fake_server};

#[tokio::test]
async fn language_source_maps_available_and_unknown() {
    let (server, _calls) = ScriptedLlmServer::new();
    server
        .languages_result
        .lock()
        .unwrap()
        .replace(Ok(LanguagesResponse {
            languages: vec!["en".into(), "ru".into()],
        }));

    let (addr, _shutdown) = start_fake_server(server.clone()).await;
    let config = make_config(addr);
    let client = Arc::new(LlmClient::lazy(config).unwrap());
    let source = LlmLanguageSource::new(Some(client.clone()));

    assert_eq!(
        source.poll_languages().await,
        ServiceLanguageStatus::Available(["en".into(), "ru".into()].into())
    );

    // Unconnected returns NotConnected
    let unconnected = LlmLanguageSource::unconnected();
    assert_eq!(
        unconnected.poll_languages().await,
        ServiceLanguageStatus::NotConnected
    );
}
