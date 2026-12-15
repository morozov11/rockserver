//! `EXPLAIN ANALYZE` of the production search statement for representative
//! queries: latency and index evidence of the fused PostgreSQL search.

use rockserver::search::normalize_query;

use super::e0_full_catalog::fixture;
use super::e9_threshold::{constraints, embedding_provider, prepared_catalog, run_mode};

#[tokio::test]
#[ignore = "requires the disposable database prepared by the E0 evaluator"]
async fn e9_explains_the_search_statement() {
    let mode = run_mode();
    let (_database_url, repository, pool) = prepared_catalog(mode).await;
    let provider = embedding_provider(mode).await;
    for set in fixture().sets {
        // One query per shape: exact name, genre, spoken command, negative.
        let mut probes: Vec<(&str, &str)> = Vec::new();
        for category in ["exact", "genre", "spoken", "negative"] {
            let query = if category == "negative" {
                set.negative_cases.first().map(String::as_str)
            } else {
                set.cases
                    .iter()
                    .find(|case| case.category == category)
                    .map(|case| case.query.as_str())
            };
            if let Some(query) = query {
                probes.push((category, query));
            }
        }
        for (category, query) in probes {
            let interpreted = normalize_query(query.to_owned(), set.locale.clone());
            let embedding = match provider.as_ref() {
                Some(provider) => Some(provider.embed(query).await.expect("query embedding")),
                None => None,
            };
            let started = std::time::Instant::now();
            let plan = repository
                .explain_search(&interpreted, &constraints(10), embedding.as_ref(), true)
                .await
                .expect("explain");
            let elapsed = started.elapsed().as_millis();
            println!(
                "explain mode={mode:?} lang={} category={category} query={query:?} wall_ms={elapsed}\n{}",
                set.language,
                plan.join("\n")
            );
        }
    }
    pool.close().await;
    repository.close().await;
}
