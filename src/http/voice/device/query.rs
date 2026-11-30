//! Text rules of a device voice session: the spoken wake word and ranking terms.

use crate::{
    search::{SearchAction, SearchQuery, normalize_query, taxonomy::canonical_tags},
    voice::RadioQuery,
};

// Reuse deterministic text normalization for ranking terms while keeping the
// already interpreted voice filters authoritative.
pub(super) fn device_search_query(
    transcript: &str,
    locale: &str,
    filters: &RadioQuery,
) -> SearchQuery {
    let mut query = normalize_query(transcript.to_owned(), locale.to_owned());
    query.action = SearchAction::Play;
    // Preserve canonical provider tags and translate common Russian aliases.
    // If neither survives, retain the transcript parser's tags.
    let interpreted = canonical_tags(
        filters
            .genres
            .iter()
            .chain(&filters.moods)
            .map(|value| genre_alias(value).unwrap_or(value).to_owned()),
    );
    if !interpreted.is_empty() {
        query.tags = interpreted;
    }
    query.language = filters.language.clone();
    query.country_code = filters.country_code.clone();
    query
}

/// Maps base Russian genre words the voice provider commonly returns onto
/// their canonical catalog tags. Inflected forms are handled by falling back
/// to the transcript parser's tag extraction.
fn genre_alias(value: &str) -> Option<&'static str> {
    match value.trim().to_lowercase().as_str() {
        "рок" => Some("rock"),
        "джаз" => Some("jazz"),
        "метал" | "металл" => Some("metal"),
        "блюз" => Some("blues"),
        "классика" => Some("classical"),
        "электроника" => Some("electronic"),
        "поп" | "попса" => Some("pop"),
        "рэп" => Some("hip hop"),
        "кантри" => Some("country"),
        "фолк" => Some("folk"),
        "фанк" => Some("funk"),
        "регги" => Some("reggae"),
        "панк" => Some("punk"),
        "соул" => Some("soul"),
        "танцевальная" => Some("dance"),
        _ => None,
    }
}

/// Removes the spoken device wake word from the start of a transcript,
/// including recognizer forms where the word is glued to the command
/// ("Роксерверрок"). Transcripts without the wake word are returned unchanged.
pub(super) fn strip_wake_word(transcript: &str) -> String {
    let lowered = transcript.trim().to_lowercase();
    for prefix in ["роксервер", "рок сервер", "рок-сервер"] {
        if let Some(rest) = lowered.strip_prefix(prefix) {
            return rest.trim_start().to_owned();
        }
    }
    transcript.trim().to_owned()
}
