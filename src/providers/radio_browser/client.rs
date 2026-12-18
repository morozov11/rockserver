//! Bounded HTTP client for the Radio Browser station search API.

use async_trait::async_trait;
use reqwest::header::ACCEPT;
use url::Url;

use super::config::RadioBrowserConfig;
use super::mapping::{RadioBrowserStationDto, SOURCE};
use crate::catalog::{CatalogImportError, CatalogImportProvider, ImportPage, ImportedStation};

const MAX_RESPONSE_BYTES: usize = 8 * 1024 * 1024;

/// HTTP implementation of the Radio Browser catalog source boundary.
#[derive(Clone, Debug)]
pub struct RadioBrowserClient {
    client: reqwest::Client,
    endpoint: Url,
    /// Optional tag filter applied to each request.
    tag_filter: Option<String>,
}

impl RadioBrowserClient {
    /// Creates a client with an explicit User-Agent, timeout, and response-size cap.
    pub fn new(config: &RadioBrowserConfig) -> Result<Self, CatalogImportError> {
        Self::with_tag(config, None)
    }

    /// Creates a client that filters by a specific tag.
    pub fn with_tag(
        config: &RadioBrowserConfig,
        tag: Option<String>,
    ) -> Result<Self, CatalogImportError> {
        let client = reqwest::Client::builder()
            .user_agent(&config.user_agent)
            .timeout(config.timeout)
            .build()
            .map_err(|_| {
                CatalogImportError::safe("Radio Browser HTTP client configuration failed")
            })?;
        let endpoint = config
            .base_url
            .join("json/stations/search")
            .map_err(|_| CatalogImportError::safe("Radio Browser endpoint construction failed"))?;
        Ok(Self {
            client,
            endpoint,
            tag_filter: tag,
        })
    }

    // Builds the deterministic search query shared by unfiltered and tag-filtered passes.
    fn search_params(&self, offset: usize, limit: usize) -> Vec<(&'static str, String)> {
        let mut params = vec![
            ("hidebroken", "true".to_owned()),
            ("order", "name".to_owned()),
            ("reverse", "false".to_owned()),
            ("offset", offset.to_string()),
            ("limit", limit.to_string()),
        ];
        if let Some(tag) = &self.tag_filter {
            params.push(("tag", tag.clone()));
            params.push(("tagExact", "true".to_owned()));
        }
        params
    }

    // Fetches and decodes one bounded JSON page, sanitizing transport and status errors.
    async fn fetch_dtos(
        &self,
        offset: usize,
        limit: usize,
    ) -> Result<Vec<RadioBrowserStationDto>, CatalogImportError> {
        let params = self.search_params(offset, limit);
        let response = self
            .client
            .get(self.endpoint.clone())
            .header(ACCEPT, "application/json")
            .query(&params)
            .send()
            .await
            .map_err(|error| {
                if error.is_timeout() {
                    CatalogImportError::safe("Radio Browser request timed out")
                } else {
                    CatalogImportError::safe("Radio Browser request failed")
                }
            })?;

        if !response.status().is_success() {
            return Err(CatalogImportError::safe(format!(
                "Radio Browser returned HTTP {}",
                response.status().as_u16()
            )));
        }
        if response
            .content_length()
            .is_some_and(|length| length > MAX_RESPONSE_BYTES as u64)
        {
            return Err(response_too_large_error());
        }

        let body = Self::read_bounded_body(response).await?;
        serde_json::from_slice::<Vec<RadioBrowserStationDto>>(&body)
            .map_err(|_| CatalogImportError::safe("Radio Browser returned invalid station JSON"))
    }

    // Streams the response body while enforcing the 8 MiB cap on every chunk.
    async fn read_bounded_body(
        mut response: reqwest::Response,
    ) -> Result<Vec<u8>, CatalogImportError> {
        let mut body = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| CatalogImportError::safe("Radio Browser response body failed"))?
        {
            if body.len() + chunk.len() > MAX_RESPONSE_BYTES {
                return Err(response_too_large_error());
            }
            body.extend_from_slice(&chunk);
        }
        Ok(body)
    }
}

// Keeps the response-size failure text in one place for both header and body checks.
fn response_too_large_error() -> CatalogImportError {
    CatalogImportError::safe("Radio Browser response exceeded the 8 MiB safety limit")
}

#[async_trait]
impl CatalogImportProvider for RadioBrowserClient {
    fn source(&self) -> &'static str {
        SOURCE
    }

    async fn fetch_page(
        &self,
        offset: usize,
        limit: usize,
    ) -> Result<ImportPage, CatalogImportError> {
        let dtos = self.fetch_dtos(offset, limit).await?;
        let fetched = dtos.len();
        let mut stations = Vec::with_capacity(fetched);
        let mut skipped = 0;
        for dto in dtos {
            match ImportedStation::try_from(dto) {
                Ok(station) => stations.push(station),
                Err(_) => skipped += 1,
            }
        }
        stations.sort_by(|left, right| left.source_station_id.cmp(&right.source_station_id));

        Ok(ImportPage {
            fetched,
            stations,
            skipped,
        })
    }
}
