use std::env;

#[derive(Debug, Clone, PartialEq)]
pub enum LlmProvider {
    Ollama,
    Anthropic,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub llm_provider: LlmProvider,
    // Ollama
    pub ollama_url: String,
    pub ollama_model: String,
    pub ollama_embed_model: String,
    pub ollama_num_ctx: usize,
    // Anthropic
    pub anthropic_api_key: Option<String>,
    pub anthropic_model: String,
    pub anthropic_max_tokens: usize,
    // SurrealDB
    pub surreal_url: String,
    pub surreal_user: String,
    pub surreal_pass: String,
    pub surreal_ns: String,
    pub surreal_db: String,
    // App
    pub max_concurrent: usize,
    pub listen_addr: String,
    pub embed_dimension: usize,
}

impl Config {
    pub fn from_env() -> Self {
        let anthropic_api_key = env::var("ANTHROPIC_API_KEY").ok().filter(|k| !k.is_empty());

        let llm_provider = match env::var("LLM_PROVIDER").unwrap_or_default().to_lowercase().as_str() {
            "anthropic" | "claude" => LlmProvider::Anthropic,
            _ => {
                // Auto-detect: use Anthropic if key is set and no explicit provider
                if anthropic_api_key.is_some() && env::var("LLM_PROVIDER").is_err() {
                    LlmProvider::Ollama // default to Ollama unless explicitly set
                } else {
                    LlmProvider::Ollama
                }
            }
        };

        Self {
            llm_provider,
            ollama_url: env::var("OLLAMA_URL").unwrap_or_else(|_| "http://localhost:11434".into()),
            ollama_model: env::var("OLLAMA_MODEL").unwrap_or_else(|_| "qwen3.5:27b".into()),
            ollama_embed_model: env::var("OLLAMA_EMBED_MODEL")
                .unwrap_or_else(|_| "nomic-embed-text".into()),
            ollama_num_ctx: env::var("OLLAMA_NUM_CTX")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(65536),
            anthropic_api_key,
            anthropic_model: env::var("ANTHROPIC_MODEL")
                .unwrap_or_else(|_| "claude-sonnet-4-6".into()),
            anthropic_max_tokens: env::var("ANTHROPIC_MAX_TOKENS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(8192),
            surreal_url: env::var("SURREAL_URL").unwrap_or_else(|_| "ws://localhost:8000".into()),
            surreal_user: env::var("SURREAL_USER").unwrap_or_else(|_| "root".into()),
            surreal_pass: env::var("SURREAL_PASS").unwrap_or_else(|_| "root".into()),
            surreal_ns: env::var("SURREAL_NS").unwrap_or_else(|_| "aristotle".into()),
            surreal_db: env::var("SURREAL_DB").unwrap_or_else(|_| "aristotle".into()),
            max_concurrent: env::var("MAX_CONCURRENT")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(2),
            listen_addr: env::var("LISTEN_ADDR").unwrap_or_else(|_| "0.0.0.0:3000".into()),
            embed_dimension: env::var("EMBED_DIMENSION")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(768),
        }
    }
}
