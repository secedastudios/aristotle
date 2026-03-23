use crate::config::{Config, LlmProvider};
use crate::models::{
    OllamaChatRequest, OllamaEmbedRequest, OllamaEmbedResponse, OllamaMessage, OllamaOptions,
};
use reqwest::Response;
use serde::{Deserialize, Serialize};
use tracing::info;

#[derive(Clone)]
pub struct LlmClient {
    http: reqwest::Client,
    provider: LlmProvider,
    // Ollama
    ollama_url: String,
    ollama_model: String,
    embed_model: String,
    num_ctx: usize,
    // Anthropic
    anthropic_key: Option<String>,
    anthropic_model: String,
    anthropic_max_tokens: usize,
}

// ── Ollama streaming types ──

#[derive(Debug, Deserialize)]
struct OllamaStreamChunk {
    message: Option<OllamaStreamMessage>,
    done: bool,
}

#[derive(Debug, Deserialize)]
struct OllamaStreamMessage {
    content: String,
}

// ── Anthropic API types ──

#[derive(Debug, Serialize)]
struct AnthropicRequest {
    model: String,
    max_tokens: usize,
    system: String,
    messages: Vec<AnthropicMessage>,
    stream: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct AnthropicMessage {
    role: String,
    content: String,
}

#[derive(Debug, Deserialize)]
struct AnthropicStreamEvent {
    #[serde(rename = "type")]
    event_type: String,
    delta: Option<AnthropicDelta>,
}

#[derive(Debug, Deserialize)]
struct AnthropicDelta {
    text: Option<String>,
}

impl LlmClient {
    pub fn new(cfg: &Config) -> Self {
        Self {
            http: reqwest::Client::new(),
            provider: cfg.llm_provider.clone(),
            ollama_url: cfg.ollama_url.clone(),
            ollama_model: cfg.ollama_model.clone(),
            embed_model: cfg.ollama_embed_model.clone(),
            num_ctx: cfg.ollama_num_ctx,
            anthropic_key: cfg.anthropic_api_key.clone(),
            anthropic_model: cfg.anthropic_model.clone(),
            anthropic_max_tokens: cfg.anthropic_max_tokens,
        }
    }

    /// Send a chat completion request, routing to the configured provider.
    pub async fn chat(
        &self,
        system_prompt: &str,
        user_prompt: &str,
    ) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
        match self.provider {
            LlmProvider::Ollama => self.chat_ollama(system_prompt, user_prompt).await,
            LlmProvider::Anthropic => self.chat_anthropic(system_prompt, user_prompt).await,
        }
    }

    /// Generate embeddings via Ollama (used for RAG regardless of chat provider).
    pub async fn embed(&self, text: &str) -> Result<Vec<f32>, reqwest::Error> {
        let req = OllamaEmbedRequest {
            model: self.embed_model.clone(),
            input: text.into(),
        };

        let resp = self
            .http
            .post(format!("{}/api/embed", self.ollama_url))
            .json(&req)
            .send()
            .await?
            .json::<OllamaEmbedResponse>()
            .await?;

        Ok(resp.embeddings.into_iter().next().unwrap_or_default())
    }

    // ── Ollama backend ──

    fn estimate_ctx(&self, system_prompt: &str, user_prompt: &str) -> usize {
        let input_chars = system_prompt.len() + user_prompt.len();
        let input_tokens = input_chars / 4;
        let needed = ((input_tokens as f64 * 1.3) as usize).next_multiple_of(4096);
        needed.clamp(8192, self.num_ctx)
    }

    async fn chat_ollama(
        &self,
        system_prompt: &str,
        user_prompt: &str,
    ) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
        let num_ctx = self.estimate_ctx(system_prompt, user_prompt);

        let req = OllamaChatRequest {
            model: self.ollama_model.clone(),
            messages: vec![
                OllamaMessage {
                    role: "system".into(),
                    content: system_prompt.into(),
                },
                OllamaMessage {
                    role: "user".into(),
                    content: user_prompt.into(),
                },
            ],
            stream: true,
            options: OllamaOptions { num_ctx },
        };

        info!(provider = "ollama", model = %self.ollama_model, num_ctx, "streaming LLM response");

        let resp: Response = self
            .http
            .post(format!("{}/api/chat", self.ollama_url))
            .json(&req)
            .send()
            .await?;

        let mut full_response = String::new();
        let mut bytes_stream = resp.bytes_stream();

        use futures::StreamExt;
        while let Some(chunk_result) = bytes_stream.next().await {
            let bytes = chunk_result?;
            let text = String::from_utf8_lossy(&bytes);
            for line in text.lines() {
                if line.is_empty() {
                    continue;
                }
                if let Ok(chunk) = serde_json::from_str::<OllamaStreamChunk>(line) {
                    if let Some(msg) = &chunk.message {
                        use std::io::Write;
                        print!("{}", msg.content);
                        std::io::stdout().flush().ok();
                        full_response.push_str(&msg.content);
                    }
                    if chunk.done {
                        println!();
                    }
                }
            }
        }

        Ok(full_response)
    }

    // ── Anthropic backend ──

    async fn chat_anthropic(
        &self,
        system_prompt: &str,
        user_prompt: &str,
    ) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
        let api_key = self
            .anthropic_key
            .as_deref()
            .ok_or("ANTHROPIC_API_KEY not set")?;

        let req = AnthropicRequest {
            model: self.anthropic_model.clone(),
            max_tokens: self.anthropic_max_tokens,
            system: system_prompt.to_string(),
            messages: vec![AnthropicMessage {
                role: "user".into(),
                content: user_prompt.into(),
            }],
            stream: true,
        };

        info!(provider = "anthropic", model = %self.anthropic_model, "streaming LLM response");

        let resp = self
            .http
            .post("https://api.anthropic.com/v1/messages")
            .header("x-api-key", api_key)
            .header("anthropic-version", "2023-06-01")
            .header("content-type", "application/json")
            .json(&req)
            .send()
            .await?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("Anthropic API error {status}: {body}").into());
        }

        let mut full_response = String::new();
        let mut bytes_stream = resp.bytes_stream();

        use futures::StreamExt;
        while let Some(chunk_result) = bytes_stream.next().await {
            let bytes = chunk_result?;
            let text = String::from_utf8_lossy(&bytes);
            for line in text.lines() {
                // Anthropic SSE format: "data: {json}"
                let line = line.trim();
                if !line.starts_with("data: ") {
                    continue;
                }
                let json = &line[6..];
                if json == "[DONE]" {
                    break;
                }
                if let Ok(event) = serde_json::from_str::<AnthropicStreamEvent>(json) {
                    if event.event_type == "content_block_delta" {
                        if let Some(delta) = &event.delta {
                            if let Some(text) = &delta.text {
                                use std::io::Write;
                                print!("{}", text);
                                std::io::stdout().flush().ok();
                                full_response.push_str(text);
                            }
                        }
                    }
                }
            }
        }

        println!();
        Ok(full_response)
    }
}
