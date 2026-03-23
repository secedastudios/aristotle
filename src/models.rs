use serde::{Deserialize, Serialize};
use surrealdb::types::{Kind, RecordId, SurrealValue, Value};

// ── Job ──

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
pub struct Job {
    pub id: Option<RecordId>,
    pub status: JobStatus,
    pub filename: String,
    pub model: String,
    pub error: Option<String>,
    pub result_json: Option<String>,
    pub result_markdown: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum JobStatus {
    Queued,
    Parsing,
    Embedding,
    Analyzing,
    Done,
    Failed,
}

impl SurrealValue for JobStatus {
    fn kind_of() -> Kind {
        Kind::String
    }

    fn into_value(self) -> Value {
        let s = match self {
            Self::Queued => "queued",
            Self::Parsing => "parsing",
            Self::Embedding => "embedding",
            Self::Analyzing => "analyzing",
            Self::Done => "done",
            Self::Failed => "failed",
        };
        Value::String(s.to_string())
    }

    fn from_value(value: Value) -> Result<Self, surrealdb::types::Error> {
        match value {
            Value::String(s) => match s.as_str() {
                "queued" => Ok(Self::Queued),
                "parsing" => Ok(Self::Parsing),
                "embedding" => Ok(Self::Embedding),
                "analyzing" => Ok(Self::Analyzing),
                "done" => Ok(Self::Done),
                "failed" => Ok(Self::Failed),
                other => Err(surrealdb::types::Error::internal(format!("unknown status: {other}"))),
            },
            _ => Err(surrealdb::types::Error::internal("expected string for JobStatus".to_string())),
        }
    }
}

// ── Parsed screenplay structures ──

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedScript {
    pub metadata: ScriptMetadata,
    pub scenes: Vec<ParsedScene>,
    pub raw_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ScriptMetadata {
    pub title: Option<String>,
    pub writers: Vec<String>,
    pub draft_date: Option<String>,
    pub contact_info: Option<String>,
    pub subtitle_or_quote: Option<String>,
    pub credit_line: Option<String>,
    pub other_notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedScene {
    pub scene_number: usize,
    pub heading: String,
    pub body: String,
    pub page_hint: Option<String>,
}

// ── RAG chunk ──

#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
pub struct Chunk {
    pub id: Option<RecordId>,
    pub job_id: String,
    pub scene_numbers: Vec<usize>,
    pub text: String,
    pub embedding: Vec<f32>,
}

// ── Ollama API types ──

#[derive(Debug, Serialize)]
pub struct OllamaChatRequest {
    pub model: String,
    pub messages: Vec<OllamaMessage>,
    pub stream: bool,
    pub options: OllamaOptions,
}

#[derive(Debug, Serialize)]
pub struct OllamaOptions {
    pub num_ctx: usize,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct OllamaMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Serialize)]
pub struct OllamaEmbedRequest {
    pub model: String,
    pub input: String,
}

#[derive(Debug, Deserialize)]
pub struct OllamaEmbedResponse {
    pub embeddings: Vec<Vec<f32>>,
}

// ── API responses ──

#[derive(Debug, Serialize)]
pub struct JobCreated {
    pub job_id: String,
}

#[derive(Debug, Serialize)]
pub struct JobStatusResponse {
    pub job_id: String,
    pub status: JobStatus,
    pub error: Option<String>,
    pub result_json: Option<serde_json::Value>,
    pub result_markdown: Option<String>,
}

impl JobStatusResponse {
    pub fn from_job(job_id: String, job: Job) -> Self {
        Self {
            job_id,
            status: job.status,
            error: job.error,
            result_json: job.result_json.and_then(|s| serde_json::from_str(&s).ok()),
            result_markdown: job.result_markdown,
        }
    }
}
