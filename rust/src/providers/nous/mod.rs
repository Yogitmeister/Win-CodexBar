//! Nous provider implementation
//!
//! Fetches usage data from Nous API (Qwen 3.6 Plus models)
//! Requires API key for authentication

use async_trait::async_trait;
use serde::Deserialize;

use crate::core::{
    FetchContext, Provider, ProviderError, ProviderFetchResult, ProviderId, ProviderMetadata,
    RateWindow, SourceMode, UsageSnapshot,
};

/// Nous API base URL
const NOUS_API_BASE: &str = "https://api.nousresearch.com/v1";

/// Windows Credential Manager target for Nous API token
const NOUS_CREDENTIAL_TARGET: &str = "codexbar-nous";

/// Nous model info response
#[derive(Debug, Deserialize)]
struct ModelResponse {
    object: String,
    data: Vec<ModelData>,
}

#[derive(Debug, Deserialize)]
struct ModelData {
    id: String,
}

/// Nous provider
pub struct NousProvider {
    metadata: ProviderMetadata,
}

impl NousProvider {
    pub fn new() -> Self {
        Self {
            metadata: ProviderMetadata {
                id: ProviderId::Nous,
                display_name: "Nous",
                session_label: "Key Status",
                weekly_label: "API Access",
                supports_opus: false,
                supports_credits: false,
                default_enabled: false,
                is_primary: false,
                dashboard_url: Some("https://api.nousresearch.com"),
                status_page_url: None,
            },
        }
    }

    /// Get API token from ctx, Windows Credential Manager, or env
    fn get_api_token(api_key: Option<&str>) -> Result<String, ProviderError> {
        if let Some(key) = api_key
            && !key.is_empty()
        {
            return Ok(key.to_string());
        }

        match keyring::Entry::new(NOUS_CREDENTIAL_TARGET, "api_token") {
            Ok(entry) => match entry.get_password() {
                Ok(token) => Ok(token),
                Err(_) => std::env::var("NOUS_API_KEY").map_err(|_| {
                    ProviderError::NotInstalled(
                        "Nous API key not found. Set in Preferences → Providers or NOUS_API_KEY environment variable.".to_string(),
                    )
                }),
            },
            Err(_) => std::env::var("NOUS_API_KEY").map_err(|_| {
                ProviderError::NotInstalled(
                    "Nous API key not found. Set in Preferences → Providers or NOUS_API_KEY environment variable.".to_string(),
                )
            }),
        }
    }

    /// Verify API key by checking available models
    async fn verify_api_key(&self, ctx: &FetchContext) -> Result<UsageSnapshot, ProviderError> {
        let api_key = Self::get_api_token(ctx.api_key.as_deref())?;

        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .build()
            .map_err(|e| ProviderError::Other(e.to_string()))?;

        // Try to fetch list of models to verify key works
        let models_url = format!("{}/models", NOUS_API_BASE);
        let resp = client
            .get(&models_url)
            .header("Authorization", format!("Bearer {}", api_key))
            .header("Accept", "application/json")
            .send()
            .await?;

        match resp.status() {
            reqwest::StatusCode::UNAUTHORIZED | reqwest::StatusCode::FORBIDDEN => {
                Err(ProviderError::AuthRequired)
            }
            reqwest::StatusCode::OK => {
                // Key is valid, return success status
                let mut primary = RateWindow::new(0.0);
                primary.reset_description = Some("API key valid".to_string());

                let usage = UsageSnapshot::new(primary)
                    .with_login_method("Nous (Qwen 3.6+)");

                Ok(usage)
            }
            status => {
                Err(ProviderError::Other(format!(
                    "Nous API returned status {}",
                    status
                )))
            }
        }
    }
}

impl Default for NousProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Provider for NousProvider {
    fn id(&self) -> ProviderId {
        ProviderId::Nous
    }

    fn metadata(&self) -> &ProviderMetadata {
        &self.metadata
    }

    async fn fetch_usage(&self, ctx: &FetchContext) -> Result<ProviderFetchResult, ProviderError> {
        tracing::debug!("Fetching Nous API status");

        match ctx.source_mode {
            SourceMode::Auto | SourceMode::OAuth => {
                let usage = self.verify_api_key(ctx).await?;
                Ok(ProviderFetchResult::new(usage, "api"))
            }
            SourceMode::Web | SourceMode::Cli => {
                Err(ProviderError::UnsupportedSource(ctx.source_mode))
            }
        }
    }

    fn available_sources(&self) -> Vec<SourceMode> {
        vec![SourceMode::Auto, SourceMode::OAuth]
    }

    fn supports_oauth(&self) -> bool {
        true
    }

    fn supports_web(&self) -> bool {
        false
    }

    fn supports_cli(&self) -> bool {
        false
    }
}
