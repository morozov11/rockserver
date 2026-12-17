use std::{env, error::Error, sync::Arc};

use rockserver::{
    config::Config,
    http::TRUSTED_PROXY_TOKEN_ENV,
    languages::{LanguageIntersectionService, ServiceLanguageSource, bundled_registry_arc},
    persistence::{
        DATABASE_URL_ENV, PostgresAccountStore, PostgresAdminStore, PostgresGenreTaxonomySource,
        repository_from_env,
    },
    providers::embedder::{EmbedderClient, EmbedderConfig, EmbedderGateway, EmbedderLifecycle},
    providers::llm::{LlmClient, LlmConfig, LlmLanguageSource, LlmService},
    providers::stt::{SttClient, SttConfig, SttLanguageSource, SttService},
    providers::yandex_home::YandexHomeClient,
    search::{DeterministicQueryParser, LlmQueryParser, QueryParser, SearchService},
    serve, shutdown_signal, telemetry,
    voice::{CommandInterpreter, DeterministicCommandInterpreter, LlmCommandInterpreter},
};
use tokio::net::TcpListener;

/// Minutes between two metrics snapshots logged for scraperless operators.
const METRICS_LOG_INTERVAL_SECONDS: u64 = 60 * 30;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error + Send + Sync>> {
    // Local development may supply ignored environment variables; deployed processes use env only.
    dotenvy::dotenv().ok();
    telemetry::init()?;

    let config = Config::from_env()?;
    let repository = repository_from_env().await?;
    let database_url = env::var(DATABASE_URL_ENV)?;
    let trusted_proxy_token = env::var(TRUSTED_PROXY_TOKEN_ENV)?;
    let account_store = PostgresAccountStore::connect(&database_url).await?;
    rockserver::http::recover_station_icon_imports(&account_store).await;
    let admin_store = PostgresAdminStore::connect(&database_url).await?;
    // The embedding service client configures vector search (without an address,
    // the process starts in the no-vectors mode; when configured, the background
    // task enables the vector branch after Info and schema verification).
    let embedder_config = EmbedderConfig::from_env()?;
    let (embedding_provider, embedder_lifecycle) = match embedder_config {
        Some(embedder) => {
            let service = Arc::new(EmbedderClient::lazy(embedder)?);
            let gateway = Arc::new(EmbedderGateway::disabled());
            let lifecycle = EmbedderLifecycle::new(
                Arc::clone(&service),
                Arc::clone(&gateway),
                database_url.clone(),
            );
            (
                Some(gateway as Arc<dyn rockserver::search::EmbeddingProvider>),
                Some(lifecycle),
            )
        }
        None => (None, None),
    };
    let llm_config = LlmConfig::from_env()?;
    let (llm_service, llm_language_source) = match llm_config {
        Some(config) => {
            let client = Arc::new(LlmClient::lazy(config)?);
            let source = Arc::new(LlmLanguageSource::new(Some(
                Arc::clone(&client) as Arc<dyn LlmService>
            ))) as Arc<dyn ServiceLanguageSource>;
            (Some(client as Arc<dyn LlmService>), source)
        }
        None => (
            None,
            Arc::new(LlmLanguageSource::unconnected()) as Arc<dyn ServiceLanguageSource>,
        ),
    };
    let has_structured_provider = llm_service.is_some();
    let query_parser: Arc<dyn QueryParser> = match &llm_service {
        Some(service) => Arc::new(LlmQueryParser::new(Arc::clone(service))),
        None => Arc::new(DeterministicQueryParser),
    };
    let voice_command_interpreter: Arc<dyn CommandInterpreter> = match llm_service {
        Some(service) => Arc::new(LlmCommandInterpreter::new(service)),
        None => Arc::new(DeterministicCommandInterpreter),
    };
    let mut search_service =
        SearchService::with_providers(repository, query_parser, embedding_provider);
    if has_structured_provider {
        let taxonomy_pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(2)
            .connect_lazy(&database_url)?;
        search_service = search_service.with_taxonomy_source(Arc::new(
            PostgresGenreTaxonomySource::from_pool(taxonomy_pool),
        ));
    }
    // The STT service configures audio recognition; without an address the
    // process stays healthy, public voice endpoints answer with a clear error,
    // and the transcript endpoint plus text search keep working.
    let stt_config = SttConfig::from_env()?;
    let (stt_service, stt_language_source) = match stt_config {
        Some(config) => {
            let client = Arc::new(SttClient::lazy(config)?);
            let source = Arc::new(SttLanguageSource::new(Some(
                Arc::clone(&client) as Arc<dyn SttService>
            ))) as Arc<dyn ServiceLanguageSource>;
            (Some(client as Arc<dyn SttService>), source)
        }
        None => (
            None,
            Arc::new(SttLanguageSource::unconnected()) as Arc<dyn ServiceLanguageSource>,
        ),
    };
    let language_registry = bundled_registry_arc();
    let language_intersection = Arc::new(LanguageIntersectionService::new(
        language_registry,
        llm_language_source,
        stt_language_source,
    ));
    language_intersection.refresh().await;
    tokio::spawn(Arc::clone(&language_intersection).run_polling());
    // Periodic metrics snapshot in the log (E10): operators without a
    // Prometheus scraper still see counters, gauges, and latency histograms.
    tokio::spawn(async move {
        let mut interval =
            tokio::time::interval(std::time::Duration::from_secs(METRICS_LOG_INTERVAL_SECONDS));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            for row in rockserver::metrics::Registry::global().snapshot() {
                let labels = row
                    .labels
                    .iter()
                    .map(|(name, value)| format!("{name}={value}"))
                    .collect::<Vec<_>>()
                    .join(",");
                match row.value {
                    rockserver::metrics::SnapshotValue::Counter(count) => {
                        tracing::info!(metric = row.metric.name, labels = %labels, count, "metrics snapshot")
                    }
                    rockserver::metrics::SnapshotValue::Gauge(value) => {
                        tracing::info!(metric = row.metric.name, labels = %labels, value, "metrics snapshot")
                    }
                    rockserver::metrics::SnapshotValue::Histogram {
                        count,
                        sum_ms,
                        min_ms,
                        max_ms,
                        ..
                    } => {
                        tracing::info!(
                            metric = row.metric.name,
                            labels = %labels,
                            count,
                            sum_ms,
                            min_ms,
                            max_ms,
                            "metrics snapshot"
                        )
                    }
                }
            }
        }
    });

    let listener = TcpListener::bind(config.bind_addr).await?;
    tracing::info!(address = %config.bind_addr, "RockServer listening");

    let yandex_home = YandexHomeClient::optional_from_env()?;
    if let Some(lifecycle) = embedder_lifecycle {
        tokio::spawn(lifecycle.run());
    }
    serve(
        listener,
        rockserver::http::router_with_all_services(
            search_service,
            (stt_service, voice_command_interpreter),
            rockserver::http::DEFAULT_VOICE_COMMAND_TIMEOUT,
            config.api_bearer_token,
            account_store,
            admin_store,
            trusted_proxy_token,
            yandex_home,
            language_intersection,
        ),
        shutdown_signal(),
    )
    .await?;
    Ok(())
}
