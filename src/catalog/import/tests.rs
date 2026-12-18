//! Unit tests for bounded catalog import pagination, counts, and failure recording.

use std::sync::Mutex;

use async_trait::async_trait;

use super::{
    CatalogImportError, CatalogImportProvider, CatalogImportStore, CatalogImporter, ImportCounts,
    ImportLimits, ImportPage, ImportedStation, ImportedStream,
};

struct ScriptedProvider {
    offsets: Mutex<Vec<usize>>,
    pages: Mutex<Vec<ImportPage>>,
    failure_after_pages: Option<usize>,
}

#[async_trait]
impl CatalogImportProvider for ScriptedProvider {
    fn source(&self) -> &'static str {
        "test"
    }

    async fn fetch_page(
        &self,
        offset: usize,
        _limit: usize,
    ) -> Result<ImportPage, CatalogImportError> {
        let mut offsets = self.offsets.lock().unwrap();
        if self.failure_after_pages == Some(offsets.len()) {
            return Err(CatalogImportError::safe("sanitized provider failure"));
        }
        offsets.push(offset);
        Ok(self.pages.lock().unwrap().remove(0))
    }
}

#[derive(Default)]
struct RecordingStore {
    batches: Mutex<Vec<Vec<ImportedStation>>>,
    completed: Mutex<Option<ImportCounts>>,
    failed: Mutex<Option<(ImportCounts, String)>>,
}

#[async_trait]
impl CatalogImportStore for RecordingStore {
    async fn start_run(&self, _source: &str) -> Result<String, CatalogImportError> {
        Ok("run-test".to_owned())
    }

    async fn upsert_batch(
        &self,
        _run_id: &str,
        _source: &str,
        stations: &[ImportedStation],
    ) -> Result<usize, CatalogImportError> {
        self.batches.lock().unwrap().push(stations.to_vec());
        Ok(stations.len())
    }

    async fn complete_run(
        &self,
        _run_id: &str,
        counts: ImportCounts,
    ) -> Result<(), CatalogImportError> {
        *self.completed.lock().unwrap() = Some(counts);
        Ok(())
    }

    async fn fail_run(
        &self,
        _run_id: &str,
        counts: ImportCounts,
        error_summary: &str,
    ) -> Result<(), CatalogImportError> {
        *self.failed.lock().unwrap() = Some((counts, error_summary.to_owned()));
        Ok(())
    }
}

#[tokio::test]
async fn importer_stops_after_a_short_page_and_aggregates_counts() {
    let provider = ScriptedProvider {
        offsets: Mutex::new(Vec::new()),
        pages: Mutex::new(vec![
            ImportPage {
                fetched: 2,
                stations: vec![station("one")],
                skipped: 1,
            },
            ImportPage {
                fetched: 1,
                stations: vec![station("two")],
                skipped: 0,
            },
        ]),
        failure_after_pages: None,
    };
    let store = RecordingStore::default();
    let importer = CatalogImporter::new(
        provider,
        store,
        ImportLimits {
            page_size: 2,
            max_pages: 5,
        },
    );

    let result = importer.run().await.unwrap();

    assert_eq!(
        result.counts,
        ImportCounts {
            fetched: 3,
            imported: 2,
            skipped: 1,
            failed: 0,
        }
    );
    assert_eq!(*importer.provider.offsets.lock().unwrap(), [0, 2]);
    assert_eq!(
        *importer.store.completed.lock().unwrap(),
        Some(result.counts)
    );
}

#[tokio::test]
async fn importer_never_fetches_more_than_max_pages() {
    let provider = ScriptedProvider {
        offsets: Mutex::new(Vec::new()),
        pages: Mutex::new(vec![
            ImportPage {
                fetched: 2,
                stations: vec![station("one"), station("two")],
                skipped: 0,
            },
            ImportPage {
                fetched: 2,
                stations: vec![station("three"), station("four")],
                skipped: 0,
            },
        ]),
        failure_after_pages: None,
    };
    let importer = CatalogImporter::new(
        provider,
        RecordingStore::default(),
        ImportLimits {
            page_size: 2,
            max_pages: 2,
        },
    );

    let result = importer.run().await.unwrap();

    assert_eq!(result.counts.fetched, 4);
    assert_eq!(*importer.provider.offsets.lock().unwrap(), [0, 2]);
}

#[tokio::test]
async fn provider_failure_is_recorded_with_partial_counts() {
    let provider = ScriptedProvider {
        offsets: Mutex::new(Vec::new()),
        pages: Mutex::new(vec![ImportPage {
            fetched: 2,
            stations: vec![station("one")],
            skipped: 1,
        }]),
        failure_after_pages: Some(1),
    };
    let importer = CatalogImporter::new(
        provider,
        RecordingStore::default(),
        ImportLimits {
            page_size: 2,
            max_pages: 3,
        },
    );

    let error = importer.run().await.unwrap_err();

    assert_eq!(error.safe_summary(), "sanitized provider failure");
    assert_eq!(
        *importer.store.failed.lock().unwrap(),
        Some((
            ImportCounts {
                fetched: 2,
                imported: 1,
                skipped: 1,
                failed: 0,
            },
            "sanitized provider failure".to_owned(),
        ))
    );
}

#[tokio::test]
async fn source_mismatch_fails_before_upsert_and_records_terminal_counts() {
    let mut mismatched = station("foreign");
    mismatched.source = "foreign_source";
    let provider = ScriptedProvider {
        offsets: Mutex::new(Vec::new()),
        pages: Mutex::new(vec![ImportPage {
            fetched: 1,
            stations: vec![mismatched],
            skipped: 0,
        }]),
        failure_after_pages: None,
    };
    let importer = CatalogImporter::new(
        provider,
        RecordingStore::default(),
        ImportLimits {
            page_size: 2,
            max_pages: 1,
        },
    );

    let error = importer.run().await.unwrap_err();

    assert_eq!(
        error.safe_summary(),
        "Catalog provider returned mismatched source ownership"
    );
    assert!(importer.store.batches.lock().unwrap().is_empty());
    assert_eq!(*importer.store.completed.lock().unwrap(), None);
    assert_eq!(
        *importer.store.failed.lock().unwrap(),
        Some((
            ImportCounts {
                fetched: 1,
                imported: 0,
                skipped: 0,
                failed: 1,
            },
            "Catalog provider returned mismatched source ownership".to_owned(),
        ))
    );
}

fn station(id: &str) -> ImportedStation {
    ImportedStation {
        source: "test",
        source_station_id: id.to_owned(),
        id: format!("test-{id}"),
        name: format!("Station {id}"),
        homepage_url: None,
        favicon_source_url: None,
        tags: vec!["rock".to_owned()],
        language: Some("en".to_owned()),
        country_code: Some("US".to_owned()),
        streams: vec![ImportedStream {
            source_stream_id: id.to_owned(),
            stream_url: format!("https://streams.example.com/{id}"),
            codec: Some("MP3".to_owned()),
            bitrate_kbps: Some(128),
            is_primary: true,
        }],
    }
}
