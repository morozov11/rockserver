//! SQL of the PostgreSQL station search: four ranked candidate branches fused by
//! reciprocal rank fusion. The fusion and text-strength expressions are generated
//! from the ranking module, so the statement and the Rust score share one source.

use std::sync::LazyLock;

use crate::search::{MIN_TRIGRAM_TERM_LEN, ORDERED_NAME_BONUS, SUBSTRING_WEIGHT, rrf_expression};

/// Parameter numbers of [`SEARCH_SQL`], shared by the statement and its bindings.
pub(super) mod param {
    /// Term variants, parallel to [`GROUP_INDEX`].
    pub(super) const TERMS: &str = "$1";
    /// Group index of every term variant, parallel to [`TERMS`].
    pub(super) const GROUP_INDEX: &str = "$2";
    /// Requested catalog tags.
    pub(super) const TAGS: &str = "$3";
    /// Explicit station-language hard filter.
    pub(super) const LANGUAGE: &str = "$4";
    /// Country hard filter.
    pub(super) const COUNTRY: &str = "$5";
    /// Excluded station identifiers.
    pub(super) const EXCLUDED: &str = "$6";
    /// Number of core query terms.
    pub(super) const CORE_TERMS: &str = "$7";
    /// Whether ordered station-name phrases are preferred.
    pub(super) const PREFER_NAME: &str = "$8";
    /// Ordered station-name phrases of the command.
    pub(super) const NAME_HINTS: &str = "$9";
    /// Query vector literal for the ANN branch (`NULL` disables the branch).
    pub(super) const VECTOR: &str = "$10";
    /// Number of executed branches (`M`).
    pub(super) const EXECUTED: &str = "$11";
    /// Minimum fused score of a returned row.
    pub(super) const MIN_SCORE: &str = "$12";
    /// Candidates each branch contributes.
    pub(super) const BUDGET: &str = "$13";
    /// Page size.
    pub(super) const LIMIT: &str = "$14";
    /// Page offset.
    pub(super) const OFFSET: &str = "$15";
    /// `tsquery` matching any term variant (`NULL` when the query has no terms).
    pub(super) const ANY_TERM_QUERY: &str = "$16";
}

/// Hard filters shared by every branch (station alias `s`), applied before any
/// limit: active stations, the explicit language and country filters, exclusions.
fn hard_filters(language: &str, country: &str, excluded: &str) -> String {
    format!(
        "s.retired_at IS NULL\n      AND ({language}::text IS NULL OR s.language = {language})\n      AND ({country}::text IS NULL OR s.country_code = {country})\n      AND NOT (s.id = ANY({excluded}::text[]))"
    )
}

/// Playable-stream join on station alias `s`: the top-priority non-retired stream
/// must not be degraded, so a station without a playable stream is excluded.
const PLAYABLE_STREAM_JOIN: &str = "JOIN LATERAL (\n        SELECT stream_url, codec, bitrate_kbps, health\n        FROM station_streams\n        WHERE station_id = s.id AND retired_at IS NULL\n        ORDER BY is_primary DESC, id ASC\n        LIMIT 1\n    ) AS primary_stream ON primary_stream.health <> 'degraded'";

/// The ANN branch body: nearest stations of the versioned table whose vector
/// still matches the station fields, after hard filters and stream health,
/// ordered by distance with the station-ID tie-break and limited to the budget.
///
/// Placeholders: `{playable_join}`, `{vector}`, `{budget}`, `{language}`,
/// `{country}`, `{excluded}`.
const ANN_BRANCH_BODY: &str = "SELECT\n        station_embedding.station_id AS id,\n        station_embedding.embedding <=> ({vector}::text)::vector(384) AS distance\n    FROM station_embeddings_v1 AS station_embedding\n    JOIN stations AS s\n      ON s.id = station_embedding.station_id\n     AND station_embedding.fields_hash = s.fields_hash\n    {playable_join}\n    WHERE {vector}::text IS NOT NULL\n      AND s.retired_at IS NULL\n      AND ({language}::text IS NULL OR s.language = {language})\n      AND ({country}::text IS NULL OR s.country_code = {country})\n      AND NOT (s.id = ANY({excluded}::text[]))\n    ORDER BY station_embedding.embedding <=> ({vector}::text)::vector(384), station_embedding.station_id ASC\n    LIMIT {budget}";

const SEARCH_TEMPLATE: &str = r#"
WITH query_terms AS MATERIALIZED (
    SELECT
        t.term,
        t.group_index,
        CASE
            WHEN t.term = '' THEN NULL
            ELSE plainto_tsquery('simple', t.term)
        END AS fts_query
    FROM UNNEST({terms}::text[], {group_index}::int[]) AS t(term, group_index)
),
query_tags AS MATERIALIZED (
    SELECT tag FROM UNNEST({tags}::text[]) AS t(tag)
),
-- Trigram candidates come from the GIN index; `similarity()` runs once per hit.
trigram_hits AS MATERIALIZED (
    SELECT s.id, qt.group_index, MAX(similarity(lower(s.name), qt.term)) AS similarity
    FROM stations AS s
    JOIN query_terms AS qt ON length(qt.term) >= {min_term} AND lower(s.name) % qt.term
    WHERE {lexical_filters}
    GROUP BY s.id, qt.group_index
),
-- One index scan matches every term variant; per-variant attribution runs on
-- the candidates only.
lexical_candidate_ids AS MATERIALIZED (
    SELECT s.id
    FROM stations AS s
    JOIN query_tags AS qt ON s.tags @> ARRAY[qt.tag]::text[]
    WHERE {lexical_filters}
    UNION
    SELECT s.id
    FROM stations AS s
    WHERE {lexical_filters}
      AND s.searchable_tsv @@ to_tsquery('simple', {any_term_query}::text)
    UNION
    SELECT id FROM trigram_hits
),
-- Stream health is checked once for every lexical candidate, before any limit.
-- The CTE stays narrow (no tsvector, no tags) so it fits in memory: every later
-- stage reads it repeatedly.
playable AS MATERIALIZED (
    SELECT s.id, s.name, lower(s.name) AS normalized_name
    FROM lexical_candidate_ids AS candidate
    JOIN stations AS s ON s.id = candidate.id
    {playable_join}
),
text_group_matches AS MATERIALIZED (
    -- One row per (station, matched term variant): exact text match or fuzzy
    -- name match. The lateral join evaluates every variant against a candidate
    -- in one pass over the catalog rows instead of re-reading the candidates per
    -- variant; the substring signal is computed in the same pass (plain LIKE).
    SELECT id, group_index, substring
    FROM (
        SELECT
            s.id,
            qt.group_index,
            EXISTS (
                SELECT 1 FROM query_terms AS variant
                WHERE variant.group_index = qt.group_index
                  AND length(variant.term) >= {min_term}
                  AND lower(s.name) LIKE '%' || variant.term || '%'
            ) AS substring
        FROM stations AS s
        JOIN playable AS p ON p.id = s.id
        CROSS JOIN LATERAL (
            SELECT group_index, fts_query FROM query_terms WHERE fts_query IS NOT NULL
        ) AS qt
        WHERE s.searchable_tsv @@ qt.fts_query
        UNION ALL
        SELECT
            p.id,
            hits.group_index,
            EXISTS (
                SELECT 1 FROM query_terms AS variant
                WHERE variant.group_index = hits.group_index
                  AND length(variant.term) >= {min_term}
                  AND p.normalized_name LIKE '%' || variant.term || '%'
            ) AS substring
        FROM playable AS p
        JOIN trigram_hits AS hits ON hits.id = p.id
    ) AS matches
),
text_base AS MATERIALIZED (
    -- Term groups are counted once per station: a word and its transliterations
    -- are one match. No regex runs here.
    SELECT
        p.id,
        COUNT(DISTINCT matches.group_index)::float8 AS matched_groups,
        COUNT(DISTINCT matches.group_index) FILTER (WHERE matches.substring)::float8 AS substring_groups,
        CASE
            -- The regex folding runs only behind a plain LIKE on the first hint word.
            WHEN {prefer}::bool THEN EXISTS (
                SELECT 1 FROM UNNEST({hints}::text[]) AS hinted(query)
                WHERE hinted.query <> ''
                  AND p.normalized_name LIKE '%' || split_part(hinted.query, ' ', 1) || '%'
                  AND regexp_replace(lower(p.name), '[^[:alnum:]]+', ' ', 'g') LIKE '%' || hinted.query || '%'
            )
            ELSE FALSE
        END AS ordered_name_match
    FROM text_group_matches AS matches
    JOIN playable AS p ON p.id = matches.id
    GROUP BY p.id, p.name, p.normalized_name
),
-- Name tokens are split only where they can matter. A variant that equals a
-- name token is a substring of the name whenever it is long enough to count as
-- one, so a name that contains a long variant of every core term is the only
-- candidate while the query has no short term. A short variant can only be a
-- token, so with short terms every text member is split.
text_name_tokens AS MATERIALIZED (
    SELECT base.id, name_tokens.tokens AS tokens
    FROM text_base AS base
    JOIN playable AS p ON p.id = base.id
    CROSS JOIN LATERAL (
        SELECT ARRAY(
            SELECT token
            FROM regexp_split_to_table(lower(p.name), '[^[:alnum:]]+') AS token
            WHERE token <> ''
        ) AS tokens
    ) AS name_tokens
    WHERE {core}::int > 0
      AND (
          base.substring_groups >= {core}::int
          OR EXISTS (SELECT 1 FROM query_terms AS short WHERE length(short.term) < {min_term})
      )
),
text_name_signals AS MATERIALIZED (
    SELECT
        id,
        COUNT(DISTINCT group_index) FILTER (WHERE token_match)::float8 AS name_token_groups,
        MAX(name_token_count) AS name_token_count
    FROM (
        SELECT
            tokens.id,
            matches.group_index,
            cardinality(tokens.tokens) AS name_token_count,
            EXISTS (
                SELECT 1 FROM UNNEST(tokens.tokens) AS token WHERE token = qt.term
            ) AS token_match
        FROM text_name_tokens AS tokens
        JOIN text_group_matches AS matches ON matches.id = tokens.id
        JOIN query_terms AS qt ON qt.group_index = matches.group_index
    ) AS signals
    GROUP BY id
),
-- Ranking key of the text branch for every text member.
text_strength AS MATERIALIZED (
    SELECT
        base.id,
        (
            base.matched_groups
            + base.substring_groups * {substring_weight}::float8
            + CASE
                WHEN {core}::int > 0 AND COALESCE(names.name_token_groups, 0.0) >= {core}::int
                THEN 1.0 / GREATEST(COALESCE(names.name_token_count, 0), 1)::float8
                ELSE 0.0
              END
            + CASE
                WHEN base.ordered_name_match THEN {ordered_bonus}::float8
                ELSE 0.0
              END
        ) / GREATEST({core}::int, 1)::float8 AS strength
    FROM text_base AS base
    LEFT JOIN text_name_signals AS names ON names.id = base.id
),
-- Equal tag counts are ordered by the text-branch strength, the echo of the
-- request in the station text, instead of the station ID: a tag carried by
-- thousands of stations must not rank them alphabetically.
tag_ranked AS MATERIALIZED (
    SELECT id, ROW_NUMBER() OVER (ORDER BY tags DESC, echo DESC NULLS LAST, id ASC) AS rank
    FROM (
        SELECT
            p.id,
            COUNT(DISTINCT qt.tag)::float8 AS tags,
            MAX(text_strength.strength) AS echo
        FROM playable AS p
        JOIN stations AS s ON s.id = p.id
        JOIN query_tags AS qt ON s.tags @> ARRAY[qt.tag]::text[]
        LEFT JOIN text_strength ON text_strength.id = p.id
        GROUP BY p.id
    ) AS signals
),
text_ranked AS MATERIALIZED (
    SELECT id, ROW_NUMBER() OVER (ORDER BY strength DESC, id ASC) AS rank
    FROM text_strength
),
trigram_ranked AS MATERIALIZED (
    SELECT id, ROW_NUMBER() OVER (ORDER BY strength DESC, id ASC) AS rank
    FROM (
        SELECT hits.id, MAX(hits.similarity) AS strength
        FROM trigram_hits AS hits
        JOIN playable AS p ON p.id = hits.id
        GROUP BY hits.id
    ) AS signals
),
ann_ranked AS (
    SELECT id, ROW_NUMBER() OVER (ORDER BY distance, id ASC) AS rank
    FROM (
        {ann_branch}
    ) AS nearest
),
candidate_ranks AS MATERIALIZED (
    SELECT id, rank, 0 AS branch FROM tag_ranked WHERE rank <= {budget}
    UNION ALL
    SELECT id, rank, 1 FROM text_ranked WHERE rank <= {budget}
    UNION ALL
    SELECT id, rank, 2 FROM trigram_ranked WHERE rank <= {budget}
    UNION ALL
    SELECT id, rank, 3 FROM ann_ranked WHERE rank <= {budget}
),
candidates AS MATERIALIZED (
    SELECT
        id,
        MAX(rank) FILTER (WHERE branch = 0)::int AS tag_rank,
        MAX(rank) FILTER (WHERE branch = 1)::int AS text_rank,
        MAX(rank) FILTER (WHERE branch = 2)::int AS trigram_rank,
        MAX(rank) FILTER (WHERE branch = 3)::int AS vector_rank
    FROM candidate_ranks
    GROUP BY id
),
fused AS MATERIALIZED (
    SELECT
        id,
        tag_rank,
        text_rank,
        trigram_rank,
        vector_rank,
        {rrf} AS score
    FROM candidates
)
SELECT
    s.id,
    s.name,
    primary_stream.stream_url,
    s.homepage_url,
    COALESCE(icon.status = 'ready', false) AS favicon_ready,
    s.tags,
    s.language,
    s.country_code,
    primary_stream.codec,
    primary_stream.bitrate_kbps,
    primary_stream.health,
    f.tag_rank,
    f.text_rank,
    f.trigram_rank,
    f.vector_rank,
    COUNT(*) OVER() AS total_matches
FROM fused AS f
JOIN stations AS s ON s.id = f.id
JOIN LATERAL (
    SELECT stream_url, codec, bitrate_kbps, health
    FROM station_streams
    WHERE station_id = s.id AND retired_at IS NULL
    ORDER BY is_primary DESC, id ASC
    LIMIT 1
) AS primary_stream ON TRUE
LEFT JOIN station_icons AS icon ON icon.station_id = s.id
WHERE f.score >= {min_score}::float8
ORDER BY f.score DESC, f.id ASC
LIMIT {limit} OFFSET {offset}
"#;

/// Replaces every `{placeholder}` of the template with `value`.
fn fill(template: &str, placeholder: &str, value: &str) -> String {
    template.replace(&format!("{{{placeholder}}}"), value)
}

/// The production search statement, assembled once from the ranking definitions.
pub(super) static SEARCH_SQL: LazyLock<String> = LazyLock::new(|| {
    let lexical_filters = hard_filters(param::LANGUAGE, param::COUNTRY, param::EXCLUDED);
    let ann_branch = ann_branch(
        param::VECTOR,
        param::BUDGET,
        param::LANGUAGE,
        param::COUNTRY,
        param::EXCLUDED,
    );
    let template = fill(SEARCH_TEMPLATE, "terms", param::TERMS);
    let template = fill(&template, "group_index", param::GROUP_INDEX);
    let template = fill(&template, "tags", param::TAGS);
    let template = fill(&template, "min_term", &MIN_TRIGRAM_TERM_LEN.to_string());
    let template = fill(&template, "lexical_filters", &lexical_filters);
    let template = fill(&template, "any_term_query", param::ANY_TERM_QUERY);
    let template = fill(&template, "playable_join", PLAYABLE_STREAM_JOIN);
    let template = fill(&template, "substring_weight", &SUBSTRING_WEIGHT.to_string());
    let template = fill(&template, "core", param::CORE_TERMS);
    let template = fill(&template, "prefer", param::PREFER_NAME);
    let template = fill(&template, "hints", param::NAME_HINTS);
    let template = fill(&template, "ordered_bonus", &ORDERED_NAME_BONUS.to_string());
    let template = fill(&template, "ann_branch", &ann_branch);
    let template = fill(&template, "budget", param::BUDGET);
    let template = fill(&template, "rrf", &rrf_expression(param::EXECUTED));
    let template = fill(&template, "min_score", param::MIN_SCORE);
    let template = fill(&template, "limit", param::LIMIT);
    fill(&template, "offset", param::OFFSET)
});

/// The ANN branch body with its placeholders bound.
///
/// Exposed so evaluators run the production branch shape for EXPLAIN and recall
/// measurements; `vector`, `budget`, `language`, `country`, and `excluded` are
/// SQL parameter references (or literals) substituted verbatim.
pub fn ann_branch(
    vector: &str,
    budget: &str,
    language: &str,
    country: &str,
    excluded: &str,
) -> String {
    ANN_BRANCH_BODY
        .replace("{playable_join}", PLAYABLE_STREAM_JOIN)
        .replace("{vector}", vector)
        .replace("{budget}", budget)
        .replace("{language}", language)
        .replace("{country}", country)
        .replace("{excluded}", excluded)
}

/// The `tsquery` text matching any term variant, or `None` without terms.
///
/// Every variant is quoted, so the text depends on no `tsquery` syntax beyond
/// the alternation; variants are alphanumeric tokens and cannot contain quotes.
pub(super) fn any_term_query(term_variants: &[String]) -> Option<String> {
    (!term_variants.is_empty()).then(|| {
        term_variants
            .iter()
            .map(|variant| format!("\"{variant}\""))
            .collect::<Vec<_>>()
            .join(" | ")
    })
}
