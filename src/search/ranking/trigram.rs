//! Trigram similarity compatible with PostgreSQL `pg_trgm`: padded word trigrams
//! compared by Jaccard over distinct trigrams. The in-memory repository uses it to
//! reproduce the SQL `%` operator and `similarity()` ranking of the trigram branch.

use std::collections::BTreeSet;

/// Default `pg_trgm.similarity_threshold` behind the `%` operator (`>` comparison).
pub const TRIGRAM_SIMILARITY_THRESHOLD: f64 = 0.3;
/// Shortest term that enters the trigram branch (the SQL `length(term) >= 3` guard).
pub const MIN_TRIGRAM_TERM_LEN: usize = 3;

/// Distinct trigrams of `text`.
///
/// Every lowercase alphanumeric word of `n` characters is padded with two leading
/// and one trailing space and yields `n + 2` trigrams: `"cat"` gives
/// `"  c"`, `" ca"`, `"cat"`, `"at "`, `"t  "`.
pub fn trigrams(text: &str) -> BTreeSet<[char; 3]> {
    let mut result = BTreeSet::new();
    let mut word = Vec::new();
    for character in text.to_lowercase().chars().chain(std::iter::once(' ')) {
        if character.is_alphanumeric() {
            word.push(character);
            continue;
        }
        push_word_trigrams(&word, &mut result);
        word.clear();
    }
    result
}

/// Adds the padded trigrams of one alphanumeric word.
fn push_word_trigrams(word: &[char], out: &mut BTreeSet<[char; 3]>) {
    let Some(&first) = word.first() else {
        return;
    };
    let last = word[word.len() - 1];
    out.insert([' ', ' ', first]);
    if word.len() >= 2 {
        out.insert([' ', first, word[1]]);
        out.insert([word[word.len() - 2], last, ' ']);
    }
    for window in word.windows(3) {
        out.insert([window[0], window[1], window[2]]);
    }
    out.insert([last, ' ', ' ']);
}

/// Jaccard similarity of the trigram sets: shared trigrams over the union, `0.0`
/// when either side has no trigram.
pub fn similarity(left: &str, right: &str) -> f64 {
    let left_trigrams = trigrams(left);
    let right_trigrams = trigrams(right);
    if left_trigrams.is_empty() || right_trigrams.is_empty() {
        return 0.0;
    }
    let shared = left_trigrams.intersection(&right_trigrams).count();
    let union = left_trigrams.len() + right_trigrams.len() - shared;
    shared as f64 / union as f64
}

/// The SQL `%` operator: true when the similarity exceeds the `pg_trgm` threshold.
pub fn is_similar(left: &str, right: &str) -> bool {
    similarity(left, right) > TRIGRAM_SIMILARITY_THRESHOLD
}
