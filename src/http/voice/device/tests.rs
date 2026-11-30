//! Unit tests for the device voice text rules.

use crate::voice::RadioQuery;

use super::query::{device_search_query, strip_wake_word};

#[test]
fn wake_word_prefix_is_stripped_including_glued_forms() {
    assert_eq!(strip_wake_word("Роксерверрок"), "рок");
    assert_eq!(strip_wake_word("Роксервер стоп"), "стоп");
    assert_eq!(strip_wake_word("рок сервер джаз"), "джаз");
    assert_eq!(strip_wake_word("  Рок-сервер  громче  "), "громче");
}

#[test]
fn transcripts_without_the_wake_word_pass_through() {
    assert_eq!(strip_wake_word("включи рок"), "включи рок");
    assert_eq!(strip_wake_word("стоп"), "стоп");
}

#[test]
fn russian_provider_genres_translate_to_canonical_tags() {
    let filters = RadioQuery {
        genres: vec!["рок".to_owned(), "металл".to_owned()],
        ..RadioQuery::default()
    };
    let query = device_search_query("включи рок", "ru-RU", &filters);
    assert_eq!(query.tags, vec!["metal".to_owned(), "rock".to_owned()]);
}

#[test]
fn untranslatable_provider_genres_keep_the_transcript_tags() {
    // An inflected provider genre ("классическую") survives no canonical
    // mapping: the transcript parser's own tags must remain instead of an
    // empty tag set that turns the search into "nothing found".
    let filters = RadioQuery {
        genres: vec!["классическую".to_owned()],
        ..RadioQuery::default()
    };
    let query = device_search_query("включи рок", "ru-RU", &filters);
    assert_eq!(query.tags, vec!["rock".to_owned()]);
}
