//! Semantic-mode helpers of the E0 evaluator: pinned E0 baselines and metrics
//! live in the `baselines` submodule, while this module provides table-fill
//! helpers for the gRPC-embedder mode plus ANN-vs-exact recall and EXPLAIN
//! evidence collection.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Instant;

use rockserver::search::EmbeddingProvider;
use sqlx::PgPool;

use rockserver::persistence::{
    EMBEDDINGS_DIMENSION, EMBEDDINGS_MODEL, EMBEDDINGS_VERSION, EmbeddingVersionStore,
    MAX_BATCH_STATIONS,
};

use super::e0_full_catalog::{E0Fixture, E0Set};

#[path = "e0_semantic/baselines.rs"]
mod baselines;

use baselines::ANN_CANDIDATE_LIMIT;
pub(super) use baselines::{
    Baseline, Metrics, Mode, assert_against_metadata_baseline, assert_against_semantic_baseline,
    baseline, regression,
};

/// Ensures the versioned table and fills it through the real gRPC pipeline.
pub(super) async fn e0_embedder_fill(database_url: &str) -> (Arc<dyn EmbeddingProvider>, String) {
    use rockserver::providers::embedder::{
        EmbedderClient, EmbedderConfig, EmbedderService, ServiceEmbeddingProvider, fill_version,
    };

    let config = EmbedderConfig::from_env()
        .expect("embedder configuration")
        .expect("ROCKSERVER_EMBEDDER_ADDR is required for the embedder evaluation mode");
    let client = Arc::new(EmbedderClient::lazy(config).expect("embedding service client"));
    let provenance = client.info().await.expect("embedding service info");
    assert_eq!(provenance.model, EMBEDDINGS_MODEL);
    assert_eq!(provenance.dimension, EMBEDDINGS_DIMENSION);
    let mut store = EmbeddingVersionStore::connect(database_url)
        .await
        .expect("versioned embedding store");
    store
        .acquire_advisory_lock(EMBEDDINGS_VERSION)
        .await
        .expect("backfill lock");
    store
        .ensure_table(EMBEDDINGS_VERSION, EMBEDDINGS_DIMENSION)
        .await
        .expect("versioned table");
    let started = Instant::now();
    let stats = fill_version(
        client.as_ref(),
        &mut store,
        EMBEDDINGS_VERSION,
        MAX_BATCH_STATIONS,
    )
    .await
    .expect("embedder backfill");
    let (active, covered) = store.coverage(EMBEDDINGS_VERSION).await.expect("coverage");
    println!(
        "e0 embedder backfill vector_version={} active={active} covered={covered} processed={} written={} in {:.0}s",
        provenance.version,
        stats.processed,
        stats.written,
        started.elapsed().as_secs_f64()
    );
    assert_eq!(covered, active, "the disposable run must cover the catalog");
    let label = format!(
        "embedder-grpc ({} v{} dim {})",
        provenance.model, provenance.version, provenance.dimension
    );
    (
        Arc::new(ServiceEmbeddingProvider::new(client)) as Arc<dyn EmbeddingProvider>,
        label,
    )
}

/// Measures vector-search recall and captures EXPLAIN evidence on the E0
/// snapshot: (a) HNSW kNN recall versus exact kNN (index disabled), (b) the
/// production candidate branch (fields-hash join plus tie-break) versus the
/// same exact baseline, and (c) plan proofs — the pure kNN query must scan
/// the v1 HNSW index, while the joined branch shape is printed as-is (the
/// deterministic two-key ordering forfeits the index-ordered path; at the
/// 16 825-station scale the planner prefers a bounded seq scan + sort).
pub(super) async fn ann_recall_and_explain(
    pool: &PgPool,
    provider: &Arc<dyn EmbeddingProvider>,
    fixture: &E0Fixture,
) {
    for set in &fixture.sets {
        report_language_recall(pool, provider, set).await;
    }
    assert_plan_proofs(pool, provider, fixture).await;
}

/// Measures and prints kNN recall at 10 and 100 for one fixture language set.
async fn report_language_recall(pool: &PgPool, provider: &Arc<dyn EmbeddingProvider>, set: &E0Set) {
    let ks = [10usize, 100usize];
    let mut index_sums = [0.0f64; 2];
    let mut branch_sums = [0.0f64; 2];
    let mut query_count = 0usize;
    for case in &set.cases {
        let embedding = provider.embed(&case.query).await.expect("query embedding");
        let literal = vector_literal(embedding.values());
        let index_ann = fetch_index_ann(pool, &literal).await;
        let branch_ann = fetch_branch_ann(pool, &literal).await;
        let exact = fetch_exact_ann(pool, &literal).await;
        accumulate_recall(
            &mut index_sums,
            &mut branch_sums,
            &exact,
            &index_ann,
            &branch_ann,
            &ks,
        );
        query_count += 1;
    }
    println!(
        "ann_recall lang={} queries={} hnsw_recall@10={:.4} hnsw_recall@100={:.4} branch_recall@10={:.4} branch_recall@100={:.4}",
        set.language,
        query_count,
        index_sums[0] / query_count as f64,
        index_sums[1] / query_count as f64,
        branch_sums[0] / query_count as f64,
        branch_sums[1] / query_count as f64,
    );
}

/// Adds the overlap-at-k recall of index and production-branch candidates to the sums.
fn accumulate_recall(
    index_sums: &mut [f64; 2],
    branch_sums: &mut [f64; 2],
    exact: &[String],
    index_ann: &[String],
    branch_ann: &[String],
    ks: &[usize; 2],
) {
    for (index, k) in ks.iter().enumerate() {
        for (sums, candidates) in [
            (&mut *index_sums, index_ann),
            (&mut *branch_sums, branch_ann),
        ] {
            let candidate_set: BTreeSet<&str> =
                candidates.iter().take(*k).map(String::as_str).collect();
            let overlap = exact
                .iter()
                .take(*k)
                .filter(|id| candidate_set.contains(id.as_str()))
                .count();
            sums[index] += overlap as f64 / *k as f64;
        }
    }
}

/// Fetches the HNSW kNN candidate IDs over the versioned embedding table.
async fn fetch_index_ann(pool: &PgPool, literal: &str) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT station_id FROM station_embeddings_v1                  ORDER BY embedding <=> $1::vector LIMIT $2",
    )
    .bind(literal)
    .bind(ANN_CANDIDATE_LIMIT)
    .fetch_all(pool)
    .await
    .expect("HNSW kNN")
}

/// Fetches the production candidate branch: fields-hash join, tie-break, and budget.
async fn fetch_branch_ann(pool: &PgPool, literal: &str) -> Vec<String> {
    sqlx::query_scalar(
        r#"
SELECT e.station_id
FROM station_embeddings_v1 AS e
JOIN stations AS s ON s.id = e.station_id AND e.fields_hash = s.fields_hash
WHERE s.retired_at IS NULL
ORDER BY e.embedding <=> $1::vector, e.station_id ASC
LIMIT $2
"#,
    )
    .bind(literal)
    .bind(ANN_CANDIDATE_LIMIT)
    .fetch_all(pool)
    .await
    .expect("ANN branch replica")
}

/// Runs the exact sequential-scan baseline with index and bitmap scans disabled.
async fn fetch_exact_ann(pool: &PgPool, literal: &str) -> Vec<String> {
    let mut transaction = pool.begin().await.expect("exact transaction");
    sqlx::query("SET LOCAL enable_indexscan = off")
        .execute(&mut *transaction)
        .await
        .expect("disable index scans");
    sqlx::query("SET LOCAL enable_bitmapscan = off")
        .execute(&mut *transaction)
        .await
        .expect("disable bitmap scans");
    let exact: Vec<String> = sqlx::query_scalar(
        "SELECT station_id FROM station_embeddings_v1                  ORDER BY embedding <=> $1::vector, station_id ASC LIMIT $2",
    )
    .bind(literal)
    .bind(100_i64)
    .fetch_all(&mut *transaction)
    .await
    .expect("exact kNN");
    transaction.rollback().await.expect("rollback exact read");
    exact
}

/// Prints EXPLAIN plans and asserts the pure kNN probe uses the v1 HNSW index.
async fn assert_plan_proofs(
    pool: &PgPool,
    provider: &Arc<dyn EmbeddingProvider>,
    fixture: &E0Fixture,
) {
    // Plan proofs for the selective query: the pure kNN must use the v1 HNSW
    // index; the joined production shape is printed for the record.
    let probe = fixture
        .sets
        .iter()
        .find(|set| set.language == "en")
        .unwrap();
    let embedding = provider
        .embed(&probe.cases[0].query)
        .await
        .expect("probe embedding");
    let literal = vector_literal(embedding.values());
    let index_plan: Vec<String> = sqlx::query_scalar(
        "EXPLAIN (COSTS) SELECT station_id FROM station_embeddings_v1          ORDER BY embedding <=> $1::vector LIMIT $2",
    )
    .bind(&literal)
    .bind(ANN_CANDIDATE_LIMIT)
    .fetch_all(pool)
    .await
    .expect("kNN EXPLAIN");
    let joined_index_plan = index_plan.join(
        "
",
    );
    println!(
        "explain_hnsw_knn lang=en
{joined_index_plan}"
    );
    assert!(
        joined_index_plan.contains("station_embeddings_v1_hnsw_cosine_idx"),
        "the pure kNN query must use the v1 HNSW index"
    );
    let branch_plan: Vec<String> = sqlx::query_scalar(
        r#"
EXPLAIN (COSTS)
SELECT e.station_id
FROM station_embeddings_v1 AS e
JOIN stations AS s ON s.id = e.station_id AND e.fields_hash = s.fields_hash
WHERE s.retired_at IS NULL
  AND s.language = 'en'
ORDER BY e.embedding <=> $1::vector, e.station_id ASC
LIMIT $2
"#,
    )
    .bind(&literal)
    .bind(ANN_CANDIDATE_LIMIT)
    .fetch_all(pool)
    .await
    .expect("branch EXPLAIN");
    println!(
        "explain_filtered_ann_branch lang=en
{}",
        branch_plan.join(
            "
"
        )
    );
}

/// Formats finite f32 components as a pgvector input literal.
fn vector_literal(values: &[f32]) -> String {
    let joined = values
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",");
    format!("[{joined}]")
}
