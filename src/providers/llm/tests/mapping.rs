//! Station language and country hint validation tests for LLM output mapping.

use crate::grpc::llm::v1::{CountryHint, CountryHintKind, LanguageHint, LanguageHintKind};
use crate::providers::llm::mapping::{validate_station_country, validate_station_language};

/// Builds a language hint fixture with one explicit evidence quote.
fn language_hint(code: &str, evidence: &str) -> Option<LanguageHint> {
    Some(LanguageHint {
        code: Some(code.into()),
        kind: LanguageHintKind::LanguageExplicitLanguage as i32,
        evidence: Some(evidence.into()),
    })
}

/// Builds a country hint fixture with the requested kind and evidence quote.
fn country_hint(code: &str, kind: CountryHintKind, evidence: &str) -> Option<CountryHint> {
    Some(CountryHint {
        code: Some(code.into()),
        kind: kind as i32,
        evidence: Some(evidence.into()),
    })
}

#[test]
fn negative_tests_for_station_language_and_country_rules() {
    let registry = crate::languages::bundled_registry();

    // 1. Negation: "рок не на немецком"
    let hint_lang = language_hint("de", "немецком");
    assert_eq!(
        validate_station_language(&hint_lang, "рок не на немецком", registry),
        None
    );

    // Negation country: "рок не из германии"
    let hint_country = country_hint("DE", CountryHintKind::CountryCountryName, "германии");
    assert_eq!(
        validate_station_country(&hint_country, "рок не из германии", registry),
        None
    );

    // 2. Multiple countries: "рок из Германии и Франции"
    assert_eq!(
        validate_station_country(&hint_country, "рок из Германии и Франции", registry),
        None
    );

    // 3. Arbitrary word: evidence "абракадабра"
    let hint_arb = country_hint("DE", CountryHintKind::CountryCountryName, "абракадабра");
    assert_eq!(
        validate_station_country(&hint_arb, "рок из абракадабра", registry),
        None
    );

    // 4. Wrong code with right quote: quote "германии" but code "GB"
    let hint_wrong_code = country_hint("GB", CountryHintKind::CountryCountryName, "германии");
    assert_eq!(
        validate_station_country(&hint_wrong_code, "рок из германии", registry),
        None
    );

    // 5. Whole command as quote: "включи рок из германии"
    let hint_whole = country_hint(
        "DE",
        CountryHintKind::CountryCountryName,
        "включи рок из германии",
    );
    assert_eq!(
        validate_station_country(&hint_whole, "включи рок из германии", registry),
        None
    );

    // 6. Adjective veto: CountryNationalityAdjective ("немецкий рок")
    let hint_adj = country_hint(
        "DE",
        CountryHintKind::CountryNationalityAdjective,
        "немецкий",
    );
    assert_eq!(
        validate_station_country(&hint_adj, "включи немецкий рок", registry),
        None
    );

    // 7. Positive case: "рок из германии" -> Some("DE")
    assert_eq!(
        validate_station_country(&hint_country, "рок из германии", registry),
        Some("DE".into())
    );

    // Positive language case: "рок на немецком" -> Some("de")
    assert_eq!(
        validate_station_language(&hint_lang, "рок на немецком", registry),
        Some("de".into())
    );
}
