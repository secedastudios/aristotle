//! Data types shared across the application.
//!
//! Roughly three categories here:
//!
//! - **DB records** (`Job`, `SceneBreakdown`, `ScriptMetadataRecord`, `Chunk`) -
//!   map directly to SurrealDB tables. They derive `SurrealValue` so the SDK
//!   can serialize them without manual conversion.
//! - **Parser output** (`ParsedScript`, `ParsedScene`, `ScriptMetadata`) -
//!   the intermediate representation between file parsing and LLM analysis.
//!   Format-agnostic; every parser (PDF, Fountain, FDX, Fade In) produces these.
//! - **LLM response types** (`LlmSceneBreakdown`, `LlmMetadataResponse`) -
//!   what we expect back from the LLM. Fields are `Option` or `#[serde(default)]`
//!   because LLMs sometimes skip fields or return partial JSON.

use serde::{Deserialize, Serialize};
use surrealdb::types::{Kind, RecordId, SurrealValue, Value};

// ── Job ──

/// A breakdown job. Created when a user uploads a screenplay, updated as the
/// pipeline progresses through parsing, embedding, and scene-by-scene analysis.
///
/// The `result_json` field is only populated at the very end, when all
/// scene breakdowns have been assembled into the final output by plain Rust
/// code (not by the LLM).
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
pub struct Job {
    pub id: Option<RecordId>,
    pub status: JobStatus,
    pub filename: String,
    pub model: String,
    pub error: Option<String>,
    pub result_json: Option<String>,
    pub result_markdown: Option<String>,
    pub scenes_total: Option<i64>,
    pub scenes_completed: Option<i64>,
    pub created_at: String,
    pub updated_at: String,
}

/// Lifecycle of a breakdown job. Progresses left to right:
/// `Queued -> Parsing -> Embedding -> BreakingDown -> Done`
///
/// Any state can transition to `Failed` if something goes wrong.
/// Note: `as_str()` returns a human-friendly label ("breaking down"),
/// while `db_str()` returns the SurrealDB storage value ("breakingdown").
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum JobStatus {
    Queued,
    Parsing,
    Embedding,
    BreakingDown,
    Done,
    Failed,
}

impl JobStatus {
    /// Human-readable label for the UI (e.g. "breaking down").
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Parsing => "parsing",
            Self::Embedding => "embedding",
            Self::BreakingDown => "breaking down",
            Self::Done => "done",
            Self::Failed => "failed",
        }
    }

    /// True for `Done` and `Failed`. The UI stops polling when this returns true.
    pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Done | Self::Failed)
    }

    fn db_str(&self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Parsing => "parsing",
            Self::Embedding => "embedding",
            Self::BreakingDown => "breakingdown",
            Self::Done => "done",
            Self::Failed => "failed",
        }
    }
}

impl SurrealValue for JobStatus {
    fn kind_of() -> Kind {
        Kind::String
    }

    fn into_value(self) -> Value {
        Value::String(self.db_str().to_string())
    }

    fn from_value(value: Value) -> Result<Self, surrealdb::types::Error> {
        match value {
            Value::String(s) => match s.as_str() {
                "queued" => Ok(Self::Queued),
                "parsing" => Ok(Self::Parsing),
                "embedding" => Ok(Self::Embedding),
                "breakingdown" => Ok(Self::BreakingDown),
                "done" => Ok(Self::Done),
                "failed" => Ok(Self::Failed),
                other => Err(surrealdb::types::Error::internal(format!(
                    "unknown status: {other}"
                ))),
            },
            _ => Err(surrealdb::types::Error::internal(
                "expected string for JobStatus".to_string(),
            )),
        }
    }
}

impl Job {
    /// Returns something like "Scene 14 of 82" during the `BreakingDown` phase,
    /// or `None` if progress counters haven't been set yet.
    pub fn progress_str(&self) -> Option<String> {
        match (self.scenes_total, self.scenes_completed) {
            (Some(total), Some(completed)) if total > 0 => {
                Some(format!("Scene {completed} of {total}"))
            }
            _ => None,
        }
    }
}

// ── Parsed screenplay structures ──

/// The result of parsing any screenplay file. Every format parser
/// (PDF, Fountain, FDX, Fade In) produces one of these.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedScript {
    pub metadata: ScriptMetadata,
    pub scenes: Vec<ParsedScene>,
    pub raw_text: String,
}

/// Title-page info pulled from the script. The parser takes a first pass
/// with regex heuristics; the LLM gets a second pass on the first 2 pages
/// and usually does a better job.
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

/// One scene from a parsed screenplay. The `heading` is the slug line
/// ("INT. KITCHEN - NIGHT") and `body` is everything until the next heading.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedScene {
    pub scene_number: usize,
    pub heading: String,
    pub body: String,
    pub page_hint: Option<String>,
}

// ── DB records for incremental breakdown ──

/// SurrealDB row in `script_metadata`. One per job.
/// Created during the metadata-extraction step, before scene analysis begins.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
pub struct ScriptMetadataRecord {
    pub id: Option<RecordId>,
    pub job_id: String,
    pub title: Option<String>,
    pub subtitle_or_quote: Option<String>,
    pub writers: Vec<String>,
    pub credit_line: Option<String>,
    pub draft_date: Option<String>,
    pub contact_info: Option<String>,
    pub other_notes: Option<String>,
    pub created_at: String,
}

/// SurrealDB row in `scene_breakdowns`. One per scene per job.
/// Written as each scene is analyzed; read back at the end to assemble
/// the final JSON output. Also read during RAG context retrieval so
/// later scenes can see what the LLM found in earlier ones.
#[derive(Debug, Clone, Serialize, Deserialize, SurrealValue)]
pub struct SceneBreakdown {
    pub id: Option<RecordId>,
    pub job_id: String,
    pub scene_number: i64,
    pub scene_heading: String,
    pub int_ext: Option<String>,
    pub location: String,
    pub time_of_day: String,
    pub page_length: String,
    pub cast: Vec<String>,
    pub extras_background: Vec<String>,
    pub speaking_cast: Vec<String>,
    pub props: Vec<String>,
    pub wardrobe: Vec<String>,
    pub makeup_hair: Vec<String>,
    pub special_effects: Vec<String>,
    pub stunts: Vec<String>,
    pub animals: Vec<String>,
    pub sound_effects: Vec<String>,
    pub music: Vec<String>,
    pub visual_effects: Vec<String>,
    pub created_at: String,
}

// ── LLM response types ──

/// What we ask the LLM to return for a single scene. Every field uses
/// `Option` or `#[serde(default)]` because LLM output is never guaranteed
/// to be complete. The queue converts this into a [`SceneBreakdown`] for storage.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmSceneBreakdown {
    pub scene_number: Option<String>,
    pub page_length: Option<String>,
    pub int_ext: Option<String>,
    pub location: Option<String>,
    pub time_of_day: Option<String>,
    #[serde(default)]
    pub cast: Vec<String>,
    #[serde(default)]
    pub extras_background: Vec<String>,
    #[serde(default)]
    pub speaking_cast: Vec<String>,
    #[serde(default)]
    pub props: Vec<String>,
    #[serde(default)]
    pub wardrobe: Vec<String>,
    #[serde(default)]
    pub makeup_hair: Vec<String>,
    #[serde(default)]
    pub special_effects: Vec<String>,
    #[serde(default)]
    pub stunts: Vec<String>,
    #[serde(default)]
    pub animals: Vec<String>,
    #[serde(default)]
    pub sound_effects: Vec<String>,
    #[serde(default)]
    pub music: Vec<String>,
    #[serde(default)]
    pub visual_effects: Vec<String>,
}

/// LLM response for the title-page metadata extraction call.
/// `contact_info` comes back as freeform JSON because scripts put all
/// sorts of things there (agent details, addresses, phone numbers).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmMetadataResponse {
    pub title: Option<String>,
    pub subtitle_or_quote: Option<String>,
    #[serde(default)]
    pub writers: Vec<String>,
    pub credit_line: Option<String>,
    pub draft_date: Option<String>,
    pub contact_info: Option<serde_json::Value>,
    pub other_notes: Option<String>,
}

// ── RAG chunk ──

/// A text chunk stored in SurrealDB with its embedding vector.
/// Chunks are either a single scene or a pair of adjacent scenes
/// (for overlap). The HNSW index on `embedding` lets us do fast
/// cosine-similarity searches during RAG context retrieval.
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

/// Returned from `POST /api/v1/jobs` after a screenplay is uploaded.
#[derive(Debug, Serialize)]
pub struct JobCreated {
    pub job_id: String,
}

/// Returned from `GET /api/v1/jobs/:id`. The `result_json` is parsed from
/// the stored string into a proper JSON value so the API response is nested
/// JSON rather than an escaped string.
#[derive(Debug, Serialize)]
pub struct JobStatusResponse {
    pub job_id: String,
    pub status: JobStatus,
    pub error: Option<String>,
    pub result_json: Option<serde_json::Value>,
    pub result_markdown: Option<String>,
    pub scenes_total: Option<i64>,
    pub scenes_completed: Option<i64>,
}

impl JobStatusResponse {
    pub fn from_job(job_id: String, job: Job) -> Self {
        Self {
            job_id,
            status: job.status,
            error: job.error,
            result_json: job.result_json.and_then(|s| serde_json::from_str(&s).ok()),
            result_markdown: job.result_markdown,
            scenes_total: job.scenes_total,
            scenes_completed: job.scenes_completed,
        }
    }
}
