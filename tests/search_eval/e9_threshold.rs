//! E9 calibration on the E0 reference sets. One pass of unthresholded fused
//! candidates per query feeds every threshold of a grid offline; each threshold
//! is scored with the service's own genre handling against the regression
//! criterion, the negative false answers, and the mandatory `rank.rs`
//! positions. The same candidates then evaluate what-if branch weights of the
//! fusion, so a formula question is answered with numbers before code moves.
//!
//! The ignored tests require the disposable database prepared by
//! `e0_full_catalog::e0_evaluates_full_catalog_through_postgres_search`
//! (pinned catalog imported; station vectors filled in semantic mode) and never
//! re-import, so a sweep reruns in seconds while the threshold is tuned.

use std::{collections::BTreeSet, env, sync::Arc};

use rockserver::{
    persistence::{EMBEDDINGS_VERSION, EmbeddingVersionStore, PostgresStationRepository},
    providers::embedder::{
        EmbedderClient, EmbedderConfig, EmbedderService, ServiceEmbeddingProvider,
    },
    search::{
        BranchSet, DeterministicQueryParser, EmbeddingProvider, QueryParserInput, RankedCandidate,
        SearchConstraints, SearchService, taxonomy::GenreTaxonomy,
    },
};
use sqlx::PgPool;

use super::e0_full_catalog::{DISPOSABLE_ENV, EMBEDDER_ENV, MANDATORY_RU_SPOKEN, fixture};
use super::e0_semantic::{Baseline, Mode, baseline};
use super::e9_diagnostics::dump_case;
use super::e9_what_if::{Best, FUSIONS, sweep_fusion};

/// Page depth of the E0 evaluation.
pub(super) const PAGE: usize = 10;
/// Depth the mandatory cases were measured at before E9.
pub(super) const MANDATORY_DEPTH: usize = 200;

/// Mode of the run: semantic when the embedder is enabled.
pub(super) fn run_mode() -> Mode {
    if env::var(EMBEDDER_ENV).ok().as_deref() == Some("1") {
        Mode::Semantic
    } else {
        Mode::Metadata
    }
}

/// Connects to the prepared disposable catalog; semantic mode also requires the
/// filled station vectors.
pub(super) async fn prepared_catalog(mode: Mode) -> (String, PostgresStationRepository, PgPool) {
    assert_eq!(
        env::var(DISPOSABLE_ENV).ok().as_deref(),
        Some("1"),
        "set {DISPOSABLE_ENV}=1 only for a disposable database"
    );
    let database_url = env::var("TEST_DATABASE_URL").expect("set TEST_DATABASE_URL");
    let repository = PostgresStationRepository::connect(&database_url)
        .await
        .expect("PostgreSQL migrations must succeed");
    let pool = PgPool::connect(&database_url)
        .await
        .expect("inspection pool");
    let active: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM stations WHERE retired_at IS NULL")
        .fetch_one(&pool)
        .await
        .expect("active station count");
    assert_eq!(
        active, 16_825,
        "run the E0 evaluator first: it imports the pinned catalog"
    );
    if mode == Mode::Semantic {
        let mut store = EmbeddingVersionStore::connect(&database_url)
            .await
            .expect("versioned embedding store");
        let (_, covered) = store
            .coverage(EMBEDDINGS_VERSION)
            .await
            .expect("vector coverage");
        assert_eq!(
            covered, 16_825,
            "run the E0 evaluator in semantic mode first: it fills the vectors"
        );
    }
    (database_url, repository, pool)
}

/// The gRPC embedder of semantic mode; its `Info` call primes the provenance.
pub(super) async fn embedding_provider(mode: Mode) -> Option<Arc<dyn EmbeddingProvider>> {
    if mode == Mode::Metadata {
        return None;
    }
    let config = EmbedderConfig::from_env()
        .expect("embedder configuration")
        .expect("ROCKSERVER_EMBEDDER_ADDR is required for the semantic mode");
    let client = Arc::new(EmbedderClient::lazy(config).expect("embedding service client"));
    client.info().await.expect("embedding service info");
    Some(Arc::new(ServiceEmbeddingProvider::new(client)))
}

/// Page constraints without exclusions.
pub(super) fn constraints(limit: usize) -> SearchConstraints {
    SearchConstraints {
        limit,
        offset: 0,
        excluded_station_ids: BTreeSet::new(),
    }
}

/// One reference query with the unthresholded candidates the page search sees.
pub(super) struct Collected {
    pub query: String,
    pub relevant: Vec<String>,
    pub tags: Vec<String>,
    /// Branches the query executed; their weights normalize the fused score.
    pub executed: BranchSet,
    pub candidates: Vec<RankedCandidate>,
}

/// Runs the real service path (for the interpreted query) and collects the
/// candidates of that query with the same page budget.
async fn collect(
    service: &SearchService,
    repository: &PostgresStationRepository,
    provider: Option<&Arc<dyn EmbeddingProvider>>,
    locale: &str,
    query: &str,
    relevant: Vec<String>,
    limit: usize,
) -> Collected {
    let outcome = service
        .interpret_and_search_private(
            QueryParserInput {
                query: query.to_owned(),
                locale: locale.to_owned(),
            },
            &constraints(limit),
        )
        .await
        .expect("search must succeed");
    let embedding = match provider {
        Some(provider) => Some(provider.embed(query).await.expect("query embedding")),
        None => None,
    };
    let candidates = repository
        .search_candidates(&outcome.query, &constraints(limit), embedding.as_ref())
        .await
        .expect("candidates");
    let executed = BranchSet::for_query(
        !outcome.query.tags.is_empty(),
        !outcome.query.term_groups.is_empty(),
        embedding.is_some(),
    );
    Collected {
        query: query.to_owned(),
        relevant,
        tags: outcome.query.tags,
        executed,
        candidates,
    }
}

/// The collected reference queries of one language set.
pub(super) struct LanguageSets {
    pub language: String,
    pub positives: Vec<Collected>,
    pub negatives: Vec<Collected>,
    pub mandatory: Vec<Collected>,
    pub reference: &'static Baseline,
}

/// Collects the candidates of every reference query of one language.
///
/// The reference metrics of the E0 evaluator cover the reference cases; the
/// paraphrase set is reported separately there and is not swept.
async fn collect_language(
    service: &SearchService,
    repository: &PostgresStationRepository,
    provider: Option<&Arc<dyn EmbeddingProvider>>,
    mode: Mode,
    language: &str,
) -> LanguageSets {
    let set = fixture()
        .sets
        .into_iter()
        .find(|set| set.language == language)
        .expect("language set of the fixture");
    let locale = set.locale.as_str();
    let mut positives = Vec::new();
    for case in &set.cases {
        positives.push(
            collect(
                service,
                repository,
                provider,
                locale,
                &case.query,
                case.relevant.clone(),
                PAGE,
            )
            .await,
        );
    }
    let mut negatives = Vec::new();
    for query in &set.negative_cases {
        negatives.push(
            collect(
                service,
                repository,
                provider,
                locale,
                query,
                Vec::new(),
                PAGE,
            )
            .await,
        );
    }
    let mut mandatory = Vec::new();
    // The mandatory cases are the Russian spoken commands of the reference set.
    for (query, station) in MANDATORY_RU_SPOKEN.iter().filter(|_| language == "ru") {
        mandatory.push(
            collect(
                service,
                repository,
                provider,
                locale,
                query,
                vec![station.to_string()],
                MANDATORY_DEPTH,
            )
            .await,
        );
    }
    LanguageSets {
        language: set.language,
        positives,
        negatives,
        mandatory,
        reference: baseline(mode, language),
    }
}

/// Mandatory-case positions of the accepted E9 ranking (owner decision
/// 2026-12-11, measured at threshold 0.35): a recalibration or ranking change
/// must not fall below them.
pub(super) fn mandatory_baseline(mode: Mode, query: &str) -> Option<usize> {
    match (mode, query) {
        (Mode::Semantic, "включи радио рок") => Some(6),
        (Mode::Semantic, "включи радио рокс") => Some(11),
        (Mode::Metadata, "включи радио рок") => Some(4),
        (Mode::Metadata, "включи радио рокс") => Some(14),
        _ => None,
    }
}

/// Whether every mandatory case is at least as good as before E9.
pub(super) fn mandatory_not_worse(mode: Mode, positions: &[(String, Option<usize>)]) -> bool {
    positions.iter().all(|(query, position)| {
        let reference = mandatory_baseline(mode, query);
        match (reference, position) {
            (Some(reference), Some(position)) => *position <= reference,
            (Some(_), None) => false,
            (None, _) => true,
        }
    })
}

#[tokio::test]
#[ignore = "requires the disposable database prepared by the E0 evaluator"]
async fn e9_sweeps_the_relevance_threshold() {
    let mode = run_mode();
    let (_database_url, repository, pool) = prepared_catalog(mode).await;
    let provider = embedding_provider(mode).await;
    let service = SearchService::with_providers(
        Arc::new(repository.clone()),
        Arc::new(DeterministicQueryParser),
        provider.clone(),
    );
    let taxonomy = GenreTaxonomy::builtin();
    println!(
        "e9_sweep_header mode={mode:?} min_relevance_score={}",
        rockserver::search::MIN_RELEVANCE_SCORE
    );
    let mut choices: Vec<(&'static str, Vec<Best>)> = FUSIONS
        .iter()
        .map(|(name, _)| (*name, Vec::new()))
        .collect();
    for language in ["en", "ru"] {
        let sets = collect_language(&service, &repository, provider.as_ref(), mode, language).await;
        for case in sets
            .positives
            .iter()
            .chain(&sets.mandatory)
            .chain(&sets.negatives)
        {
            dump_case(mode, &sets.language, case, &taxonomy);
        }
        for (choice, (_, best)) in choices.iter_mut().zip(sweep_fusion(mode, &sets, &taxonomy)) {
            choice.1.push(best);
        }
    }
    for (name, bests) in choices {
        let valid = bests.iter().all(Option::is_some);
        let negatives: usize = bests.iter().flatten().map(|(_, count)| count).sum();
        println!(
            "e9_summary mode={mode:?} fusion={name} valid_in_every_language={valid} negatives_total={negatives} bests={bests:?}"
        );
    }
    pool.close().await;
    repository.close().await;
}
