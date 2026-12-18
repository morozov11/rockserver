//! Unit tests for mobile-export configuration, normalization, and SQLite artifacts.

use sqlx::Connection;

use super::export::{PostgresMobileStation, validate_config};
use super::report::file_sha256;
use super::sqlite::{
    normalize_name, normalize_tags, verify_sqlite_database, write_sqlite_database,
};
use super::{
    DEFAULT_MIN_STATION_COUNT, MOBILE_SCHEMA_VERSION, MobileExportConfig, MobileExportError,
};

#[test]
fn normalizers_are_stable_for_mobile_search_keys() {
    assert_eq!("radio rock", normalize_name(" Radio   Rock "));
    assert_eq!(
        vec!["heavy metal", "rock"],
        normalize_tags(&[
            " Rock ".to_owned(),
            "heavy metal".to_owned(),
            "rock".to_owned()
        ])
    );
}

#[test]
fn release_identifier_and_full_catalog_gate_are_strict() {
    let temp = std::env::temp_dir().join("rockserver-mobile-export-test");
    let config = MobileExportConfig {
        catalog_version: "2026.08.2-mobile.1".to_owned(),
        output_dir: temp,
        minimum_station_count: DEFAULT_MIN_STATION_COUNT,
    };
    assert!(validate_config(&config).is_ok());
    let invalid = MobileExportConfig {
        catalog_version: "../../unsafe".to_owned(),
        ..config
    };
    assert!(matches!(
        validate_config(&invalid),
        Err(MobileExportError::InvalidConfig(_))
    ));
    let invalid_gate = MobileExportConfig {
        catalog_version: "2026.08.2-mobile.1".to_owned(),
        output_dir: std::env::temp_dir().join("rockserver-mobile-export-test"),
        minimum_station_count: 1,
    };
    assert!(matches!(
        validate_config(&invalid_gate),
        Err(MobileExportError::InvalidConfig(_))
    ));
}

#[tokio::test]
async fn sqlite_fixture_has_integrity_metadata_and_search_indexes() {
    let directory =
        std::env::temp_dir().join(format!("rockserver-mobile-export-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("fixture.sqlite");
    let stations = vec![PostgresMobileStation {
        station_id: "fixture-rock".to_owned(),
        source: "fixture".to_owned(),
        source_station_id: "fixture-rock".to_owned(),
        name: "Fixture Rock".to_owned(),
        tags: vec!["hard rock".to_owned(), "rock".to_owned()],
        country_code: Some("US".to_owned()),
        language: Some("en".to_owned()),
        homepage_url: None,
        stream_url: "https://example.com/fixture.mp3".to_owned(),
        codec: Some("mp3".to_owned()),
        bitrate_kbps: Some(128),
    }];
    write_sqlite_database(&path, "fixture.1", &stations)
        .await
        .unwrap();
    verify_sqlite_database(&path, 1, "fixture.1").await.unwrap();
    assert_eq!(64, file_sha256(&path).unwrap().len());
    let options = sqlx::sqlite::SqliteConnectOptions::new()
        .filename(&path)
        .read_only(true);
    let mut connection = sqlx::SqliteConnection::connect_with(&options)
        .await
        .unwrap();
    let index_count = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND name IN ('stations_normalized_name_idx', 'stations_normalized_tags_idx')",
    )
    .fetch_one(&mut connection).await.unwrap();
    let version = sqlx::query_scalar::<_, i64>("PRAGMA user_version")
        .fetch_one(&mut connection)
        .await
        .unwrap();
    assert_eq!(2, index_count);
    assert_eq!(MOBILE_SCHEMA_VERSION as i64, version);
    connection.close().await.unwrap();
    std::fs::remove_file(&path).unwrap();
    std::fs::remove_dir(&directory).unwrap();
}
