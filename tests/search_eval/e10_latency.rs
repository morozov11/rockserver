//! E10 latency stand: p95 of the voice `commit` → `result` path and of the
//! text-search request under a fixed mixed load, on the pinned full release in
//! a disposable database with the production embedding branch enabled.
//!
//! The external LLM provider cannot run offline, so the stand replaces it with
//! an in-process `llm.v1` service whose per-call delay is a parameter of the
//! measurement (typical and tail profiles; the production estimates behind the
//! defaults are recorded with the E10 result in the roadmap). The STT finalize
//! time inside the service is zero: the criterion covers the rockserver-owned
//! budget only.
//!
//! Numeric criteria (audit 12), asserted by this evaluation:
//! - fallback (deterministic parser) path: voice p95 ≤ 2000 ms;
//! - LLM path at the typical delay: voice p95 ≤ 5000 ms (the public voice
//!   search budget; above it sessions answer `search_timeout`).
//!
//! The tail profile is reported against the same 5000 ms budget without an
//! assertion: it locates the boundary production sits near, and exceeding it
//! calls for product decisions (see the E10 result in the roadmap), not for
//! silent architecture changes.

use std::{
    env,
    sync::Arc,
    time::{Duration, Instant},
};

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode},
};
use http_body_util::BodyExt;
use rockserver::{
    catalog::{CatalogImporter, FullReleaseCatalogAdapter, ImportLimits},
    http::{
        ClientRateLimits, DEFAULT_VOICE_COMMAND_TIMEOUT, PublicLimit, RouterBuilder,
        TEST_API_BEARER_TOKEN,
    },
    persistence::{PostgresGenreTaxonomySource, PostgresImportStore, PostgresStationRepository},
    providers::llm::{LlmClient, LlmConfig, LlmQueryParser},
    search::{EmbeddingProvider, SearchService},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::io::AsyncWriteExt;
use tower::util::ServiceExt;

use super::e0_semantic::e0_embedder_fill;
use super::e10_support::{StandLlm, StandStt, commit, open_stream, read_frame, send_audio_frame};

const DISPOSABLE_ENV: &str = "ROCKSERVER_SEARCH_EVAL_DISPOSABLE";
/// Typical per-call LLM parse delay of the stand (production mid estimate).
const DEFAULT_LLM_DELAY_MS: u64 = 3_000;
/// Tail LLM parse delay: the production p95 estimate the budget must survive.
const DEFAULT_LLM_TAIL_DELAY_MS: u64 = 4_500;
/// Mixed load: concurrent voice sessions plus concurrent searches per wave.
const DEFAULT_CONCURRENCY: usize = 4;
/// Measured voice sessions (and searches) per profile.
const DEFAULT_SESSIONS: usize = 16;
/// The public voice search budget of the voice flows.
const VOICE_BUDGET_MS: u64 = DEFAULT_VOICE_COMMAND_TIMEOUT.as_millis() as u64;
/// Fallback-path criterion: deterministic parse must leave the budget mostly
/// unused. Set from the E10 before-measurement (voice p95 = 1673 ms) plus
/// headroom; the gate guards against SQL or orchestration regressions.
const FALLBACK_VOICE_P95_BUDGET_MS: u64 = 2_000;

const RU_QUERIES: &[&str] = &["включи радио рок", "рок музыка", "Радио Шансон"];
const EN_QUERIES: &[&str] = &["play some rock music", "rock music", "Radio Caroline"];

/// One measured configuration of the stand.
struct Profile {
    name: &'static str,
    /// LLM parse delay injected by the stand; `None` fails every call instead
    /// (the deterministic-fallback path after the breaker opens).
    llm_delay_ms: Option<u64>,
    /// Whether the voice criterion is asserted or only reported.
    gated: bool,
}

/// Sorted percentile of the samples.
fn percentile(samples: &mut [f64], fraction: f64) -> f64 {
    samples.sort_by(f64::total_cmp);
    let index = ((samples.len() - 1) as f64 * fraction).ceil() as usize;
    samples[index]
}

/// Latency samples and terminal outcomes of one profile's voice traffic.
#[derive(Default)]
struct VoiceSamples {
    latencies_ms: Vec<f64>,
    results: usize,
    errors: usize,
}

impl VoiceSamples {
    fn summary(&mut self) -> String {
        let p50 = percentile(&mut self.latencies_ms, 0.50);
        let p95 = percentile(&mut self.latencies_ms, 0.95);
        let max = self.latencies_ms.iter().copied().fold(0.0_f64, f64::max);
        format!(
            "n={} p50_ms={:.0} p95_ms={:.0} max_ms={:.0} results={} errors={}",
            self.latencies_ms.len(),
            p50,
            p95,
            max,
            self.results,
            self.errors
        )
    }
}

/// Latency samples of the text-search requests of one profile.
#[derive(Default)]
struct SearchSamples {
    latencies_ms: Vec<f64>,
    non_ok: usize,
}

impl SearchSamples {
    fn summary(&mut self) -> String {
        let p50 = percentile(&mut self.latencies_ms, 0.50);
        let p95 = percentile(&mut self.latencies_ms, 0.95);
        let max = self.latencies_ms.iter().copied().fold(0.0_f64, f64::max);
        format!(
            "n={} p50_ms={:.0} p95_ms={:.0} max_ms={:.0} non_200={}",
            self.latencies_ms.len(),
            p50,
            p95,
            max,
            self.non_ok
        )
    }
}

/// Truncates the disposable catalog and imports the pinned full release.
async fn import_disposable_catalog(database_url: &str) -> (PostgresStationRepository, PgPool) {
    let repository = PostgresStationRepository::connect(database_url)
        .await
        .expect("PostgreSQL migrations must succeed");
    let pool = PgPool::connect(database_url)
        .await
        .expect("inspection pool");
    sqlx::query("TRUNCATE TABLE stations CASCADE")
        .execute(&pool)
        .await
        .expect("reset disposable catalog");
    let import_store = PostgresImportStore::connect(database_url)
        .await
        .expect("import store");
    let adapter = FullReleaseCatalogAdapter::pinned()
        .await
        .expect("pinned full release");
    let import = CatalogImporter::new(
        adapter,
        import_store,
        ImportLimits {
            page_size: 500,
            max_pages: 40,
        },
    )
    .run()
    .await
    .expect("full catalog import");
    assert_eq!(import.counts.imported, 16_825);
    (repository, pool)
}

/// Serves one router on an ephemeral loopback port; returns `host:port`.
async fn serve(app: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("127.0.0.1:{}", listener.local_addr().unwrap().port());
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    address
}

/// One full voice session through the public WebSocket; returns the
/// `commit` → `result`/terminal-error latency in milliseconds and the outcome.
async fn voice_session(address: &str, locale: &str) -> (f64, &'static str) {
    let mut stream = open_stream(address, TEST_API_BEARER_TOKEN, locale).await;
    let ready = read_frame(&mut stream).await;
    assert_eq!(ready["type"], "ready", "session must be accepted");
    send_audio_frame(&mut stream, 4096).await;
    send_audio_frame(&mut stream, 4096).await;
    let started = Instant::now();
    commit(&mut stream).await;
    let outcome = loop {
        let frame = read_frame(&mut stream).await;
        match frame["type"].as_str().unwrap_or_default() {
            "result" => break "result",
            "error" => {
                let code = frame["error"]["code"].as_str().unwrap_or_default();
                break if code == "search_timeout" {
                    "search_timeout"
                } else {
                    "error"
                };
            }
            _ => continue, // transcript frames precede the terminal event
        }
    };
    let _ = stream.shutdown().await;
    (started.elapsed().as_secs_f64() * 1000.0, outcome)
}

/// One anonymous text-search request; returns its latency in milliseconds.
async fn search_request(app: &Router, locale: &str, query: &str) -> (f64, StatusCode) {
    let request = Request::builder()
        .method("POST")
        .uri("/api/v1/search")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"query": query, "locale": locale, "limit": 10}).to_string(),
        ))
        .unwrap();
    let started = Instant::now();
    let response = app.clone().oneshot(request).await.expect("search request");
    let elapsed = started.elapsed().as_secs_f64() * 1000.0;
    let status = response.status();
    let body = response
        .into_body()
        .collect()
        .await
        .expect("search body")
        .to_bytes();
    let _: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    (elapsed, status)
}

/// Builds the production-like router for one profile: the real repository SQL,
/// the real gRPC embedder, the real LLM client against the stand service, and
/// the buffered stand STT.
async fn build_profile_router(
    repository: &PostgresStationRepository,
    database_url: &str,
    embedder: &Arc<dyn EmbeddingProvider>,
    delay_ms: Option<u64>,
) -> Router {
    let stand = StandLlm::new(
        Duration::from_millis(delay_ms.unwrap_or(0)),
        delay_ms.is_none(),
    )
    .serve()
    .await
    .expect("stand LLM listener");
    let client = Arc::new(
        LlmClient::lazy(LlmConfig::new(
            stand,
            "stand-token",
            Duration::from_secs(5),
            Duration::from_millis(4500),
            Duration::from_secs(5),
        ))
        .expect("LLM client"),
    );
    let taxonomy_pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(2)
        .connect_lazy(database_url)
        .expect("taxonomy pool");
    let search_service = SearchService::with_providers(
        Arc::new(repository.clone()),
        Arc::new(LlmQueryParser::new(client)),
        Some(Arc::clone(embedder)),
    )
    .with_taxonomy_source(Arc::new(PostgresGenreTaxonomySource::from_pool(
        taxonomy_pool,
    )));
    let stt = StandStt::new(stand_transcripts(), Duration::ZERO);
    // The stand drives one deployment-bearer client through dozens of sessions,
    // so the E10 per-client admission budgets (tested separately in
    // `tests/search_api.rs` and `src/http/state/client_limits/tests.rs`) are
    // raised out of the measurement's way: the profiles measure search-path
    // latency, and a 429 before the upgrade would pollute the samples.
    RouterBuilder::default()
        .with_search_service(search_service)
        .with_stt_service(Some(stt))
        .with_voice_command_timeout(DEFAULT_VOICE_COMMAND_TIMEOUT)
        .with_api_bearer_token(TEST_API_BEARER_TOKEN)
        .with_client_rate_limits(ClientRateLimits {
            search: PublicLimit {
                requests: 10_000,
                burst: 10_000,
            },
            voice_stream: PublicLimit {
                requests: 10_000,
                burst: 10_000,
            },
            voice_command: PublicLimit {
                requests: 10_000,
                burst: 10_000,
            },
        })
        .build()
}

/// Search transcripts per communication language of the stand sessions.
fn stand_transcripts() -> Vec<(String, Vec<String>)> {
    vec![
        (
            "ru".to_owned(),
            RU_QUERIES.iter().map(|q| q.to_string()).collect(),
        ),
        (
            "en".to_owned(),
            EN_QUERIES.iter().map(|q| q.to_string()).collect(),
        ),
    ]
}

/// Session i of the wave: alternating ru/en, rotating through the query sets.
fn session_query(index: usize) -> (&'static str, &'static str) {
    if index.is_multiple_of(2) {
        ("ru-RU", RU_QUERIES[(index / 2) % RU_QUERIES.len()])
    } else {
        ("en-US", EN_QUERIES[(index / 2) % EN_QUERIES.len()])
    }
}

/// Runs the mixed load of one profile and returns voice and search samples.
async fn run_profile(
    repository: &PostgresStationRepository,
    database_url: &str,
    embedder: &Arc<dyn EmbeddingProvider>,
    profile: &Profile,
    concurrency: usize,
    sessions: usize,
) -> (VoiceSamples, SearchSamples) {
    let app = build_profile_router(repository, database_url, embedder, profile.llm_delay_ms).await;
    let address = serve(app.clone()).await;
    let mut voice = VoiceSamples::default();
    let mut search = SearchSamples::default();

    // Warm-up session pair: loads the taxonomy cache and the first SQL plans.
    {
        let (locale, query) = session_query(0);
        let _ = voice_session(&address, locale).await;
        let _ = search_request(&app, locale, query).await;
    }

    let mut first_session = 0usize;
    while first_session < sessions {
        let wave = concurrency.min(sessions - first_session);
        let mut tasks = Vec::new();
        for wave_index in 0..wave {
            let (locale, query) = session_query(first_session + wave_index);
            let voice_address = address.clone();
            let voice_app = app.clone();
            tasks.push((
                tokio::spawn(async move { voice_session(&voice_address, locale).await }),
                tokio::spawn(async move { search_request(&voice_app, locale, query).await }),
            ));
        }
        for (voice_task, search_task) in tasks {
            let (latency, outcome) = voice_task.await.expect("voice session task");
            voice.latencies_ms.push(latency);
            match outcome {
                "result" => voice.results += 1,
                _ => voice.errors += 1,
            }
            let (latency, status) = search_task.await.expect("search task");
            search.latencies_ms.push(latency);
            if status != StatusCode::OK {
                search.non_ok += 1;
            }
        }
        first_session += wave;
    }
    (voice, search)
}

fn env_or(name: &str, default: u64) -> u64 {
    env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL for a disposable PostgreSQL database, the gRPC embedder address, and explicit destructive opt-in"]
async fn e10_measures_commit_to_result_p95() {
    assert_eq!(
        env::var(DISPOSABLE_ENV).ok().as_deref(),
        Some("1"),
        "set {DISPOSABLE_ENV}=1 only for a disposable database: this test truncates stations"
    );
    let database_url = env::var("TEST_DATABASE_URL").expect("set TEST_DATABASE_URL");
    let llm_delay_ms = env_or("E10_LLM_DELAY_MS", DEFAULT_LLM_DELAY_MS);
    let llm_tail_delay_ms = env_or("E10_LLM_TAIL_DELAY_MS", DEFAULT_LLM_TAIL_DELAY_MS);
    let concurrency = env_or("E10_CONCURRENCY", DEFAULT_CONCURRENCY as u64) as usize;
    let sessions = env_or("E10_SESSIONS", DEFAULT_SESSIONS as u64) as usize;

    let (repository, pool) = import_disposable_catalog(&database_url).await;
    let (embedder, label) = e0_embedder_fill(&database_url).await;
    for table in ["stations", "station_embeddings_v1"] {
        sqlx::query(&format!("ANALYZE {table}"))
            .execute(&pool)
            .await
            .expect("planner statistics");
    }
    println!(
        "e10 stand embeddings={label} load=voice:{concurrency}+search:{concurrency} sessions_per_profile={sessions} voice_budget_ms={VOICE_BUDGET_MS}"
    );

    let profiles = [
        Profile {
            name: "llm_typical",
            llm_delay_ms: Some(llm_delay_ms),
            gated: true,
        },
        Profile {
            name: "llm_tail",
            llm_delay_ms: Some(llm_tail_delay_ms),
            gated: false,
        },
        Profile {
            name: "fallback",
            llm_delay_ms: None,
            gated: true,
        },
    ];
    let embedder: Arc<dyn EmbeddingProvider> = embedder;
    for profile in &profiles {
        let (mut voice, mut search) = run_profile(
            &repository,
            &database_url,
            &embedder,
            profile,
            concurrency,
            sessions,
        )
        .await;
        let voice_p95 = percentile(&mut voice.latencies_ms, 0.95);
        println!(
            "e10 profile={} llm_delay_ms={} voice[{}] search[{}]",
            profile.name,
            profile
                .llm_delay_ms
                .map_or_else(|| "failing".to_owned(), |delay| delay.to_string()),
            voice.summary(),
            search.summary(),
        );
        let budget = if profile.name == "fallback" {
            FALLBACK_VOICE_P95_BUDGET_MS
        } else {
            VOICE_BUDGET_MS
        };
        let met = voice_p95 <= budget as f64;
        println!(
            "e10 verdict profile={} voice_p95_ms={:.0} budget_ms={budget} met={met}",
            profile.name, voice_p95
        );
        if profile.gated {
            assert!(
                met,
                "profile {} voice p95 {:.0} ms exceeds the {} ms budget",
                profile.name, voice_p95, budget
            );
        }
        assert_eq!(
            search.non_ok, 0,
            "text search must not fail under the stand load"
        );
    }
}
