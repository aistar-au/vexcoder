use anyhow::{Context, Result, anyhow, bail};
use serde::Deserialize;

const DEFAULT_EMBED_BATCH_SIZE: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmbeddingProvider {
    Compat,
    Native,
}

impl EmbeddingProvider {
    fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "compat" => Some(Self::Compat),
            "native" => Some(Self::Native),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Compat => "compat",
            Self::Native => "native",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmbeddingConfig {
    pub provider: EmbeddingProvider,
    pub model: String,
    pub url: String,
    pub api_key: Option<String>,
    pub batch_size: usize,
}

impl EmbeddingConfig {
    pub fn from_env() -> Result<Option<Self>> {
        let provider_raw = match std::env::var("VEX_EMBEDDING_PROVIDER") {
            Ok(value) if !value.trim().is_empty() => value,
            _ => return Ok(None),
        };

        let provider = EmbeddingProvider::parse(&provider_raw).ok_or_else(|| {
            anyhow!(
                "unsupported VEX_EMBEDDING_PROVIDER '{}'; expected compat or native",
                provider_raw
            )
        })?;

        let model = required_env("VEX_EMBEDDING_MODEL")?;
        let url = required_env("VEX_EMBEDDING_URL")?;
        let api_key = std::env::var("VEX_EMBEDDING_API_KEY")
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        let batch_size = std::env::var("VEX_EMBEDDING_BATCH_SIZE")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(DEFAULT_EMBED_BATCH_SIZE);

        Ok(Some(Self {
            provider,
            model,
            url: url.trim_end_matches('/').to_string(),
            api_key,
            batch_size,
        }))
    }
}

pub async fn embed_texts(config: &EmbeddingConfig, texts: &[String]) -> Result<Vec<Vec<f32>>> {
    if texts.is_empty() {
        return Ok(Vec::new());
    }

    if config.batch_size == 0 {
        bail!("Embedding batches require at least one input");
    }
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let mut vectors = Vec::with_capacity(texts.len());
    match config.provider {
        EmbeddingProvider::Compat => {
            let endpoint = format!("{}/embeddings", config.url);
            for chunk in texts.chunks(config.batch_size) {
                let mut request = client.post(&endpoint).json(&serde_json::json!({
                    "model": config.model,"input":chunk
                }));
                if let Some(api_key) = &config.api_key {
                    request = request.bearer_auth(api_key);
                }
                let mut payload: CompatEmbeddingResponse = embedding_response(request).await?;
                payload.data.sort_by_key(|row| row.index);
                if payload.data.len() != chunk.len()
                    || payload
                        .data
                        .iter()
                        .enumerate()
                        .any(|(i, row)| row.index != i)
                {
                    bail!("Embedding positions must match the input batch");
                }
                vectors.extend(payload.data.into_iter().map(|row| row.embedding));
            }
        }
        EmbeddingProvider::Native => {
            let endpoint = format!("{}/api/embeddings", config.url);
            for text in texts {
                let request = client.post(&endpoint).json(&serde_json::json!({
                    "model": config.model, "prompt":text
                }));
                let payload: NativeEmbeddingResponse = embedding_response(request).await?;
                vectors.push(payload.embedding);
            }
        }
    }
    Ok(vectors)
}

async fn embedding_response<T: serde::de::DeserializeOwned>(
    request: reqwest::RequestBuilder,
) -> Result<T> {
    let response = request
        .send()
        .await
        .map_err(|_| anyhow!("Embedding request failed"))?;
    if !response.status().is_success() {
        bail!(
            "Embedding endpoint returned status {}",
            response.status().as_u16()
        );
    }
    response
        .json()
        .await
        .map_err(|_| anyhow!("Invalid embedding response"))
}

fn required_env(name: &str) -> Result<String> {
    let value = std::env::var(name)
        .with_context(|| format!("{name} must be set when embeddings are enabled"))?;
    let trimmed = value.trim();
    if trimmed.is_empty() {
        bail!("{name} must not be empty when embeddings are enabled");
    }
    Ok(trimmed.to_string())
}

#[derive(Debug, Deserialize)]
struct CompatEmbeddingResponse {
    data: Vec<CompatEmbeddingItem>,
}

#[derive(Debug, Deserialize)]
struct CompatEmbeddingItem {
    embedding: Vec<f32>,
    index: usize,
}

#[derive(Debug, Deserialize)]
struct NativeEmbeddingResponse {
    embedding: Vec<f32>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_embedding_config_absent_without_provider() {
        let _env_lock = crate::test_support::ENV_LOCK.blocking_lock();
        crate::test_support::test_remove_var(&_env_lock, "VEX_EMBEDDING_PROVIDER");
        crate::test_support::test_remove_var(&_env_lock, "VEX_EMBEDDING_MODEL");
        crate::test_support::test_remove_var(&_env_lock, "VEX_EMBEDDING_URL");
        crate::test_support::test_remove_var(&_env_lock, "VEX_EMBEDDING_API_KEY");

        let config = EmbeddingConfig::from_env().unwrap();
        assert!(config.is_none());
    }

    #[test]
    fn test_embedding_config_parses_compat_provider() {
        let _env_lock = crate::test_support::ENV_LOCK.blocking_lock();
        crate::test_support::test_set_var(&_env_lock, "VEX_EMBEDDING_PROVIDER", "compat");
        crate::test_support::test_set_var(
            &_env_lock,
            "VEX_EMBEDDING_MODEL",
            "text-embedding-3-small",
        );
        crate::test_support::test_set_var(
            &_env_lock,
            "VEX_EMBEDDING_URL",
            "https://example.invalid/v1/",
        );
        crate::test_support::test_set_var(&_env_lock, "VEX_EMBEDDING_API_KEY", "secret");

        let config = EmbeddingConfig::from_env()
            .unwrap()
            .expect("embedding config should parse");

        assert_eq!(config.provider, EmbeddingProvider::Compat);
        assert_eq!(config.model, "text-embedding-3-small");
        assert_eq!(config.url, "https://example.invalid/v1");
        assert_eq!(config.api_key.as_deref(), Some("secret"));

        crate::test_support::test_remove_var(&_env_lock, "VEX_EMBEDDING_PROVIDER");
        crate::test_support::test_remove_var(&_env_lock, "VEX_EMBEDDING_MODEL");
        crate::test_support::test_remove_var(&_env_lock, "VEX_EMBEDDING_URL");
        crate::test_support::test_remove_var(&_env_lock, "VEX_EMBEDDING_API_KEY");
    }
}
