use crate::db::{self, Db};
use crate::llm::LlmClient;
use crate::models::{JobStatus, ParsedScene};
use crate::parser;
use crate::prompts::BREAKDOWN_SYSTEM_PROMPT;
use crate::rag;
use std::sync::Arc;
use tokio::sync::Semaphore;
use tracing::{error, info};

#[derive(Clone)]
pub struct JobQueue {
    semaphore: Arc<Semaphore>,
    db: Db,
    llm: LlmClient,
}

impl JobQueue {
    pub fn new(db: Db, llm: LlmClient, max_concurrent: usize) -> Self {
        Self {
            semaphore: Arc::new(Semaphore::new(max_concurrent)),
            db,
            llm,
        }
    }

    /// Spawn a background task to process the job.
    pub fn submit(
        &self,
        job_id: String,
        filename: String,
        file_data: Vec<u8>,
    ) {
        let queue = self.clone();
        tokio::spawn(async move {
            let _permit = queue.semaphore.acquire().await.unwrap();
            info!(job_id = %job_id, "processing started");

            if let Err(e) = queue.process(&job_id, &filename, &file_data).await {
                error!(job_id = %job_id, error = %e, "job failed");
                let _ = db::update_job_error(&queue.db, &job_id, &e).await;
            }
        });
    }

    async fn process(
        &self,
        job_id: &str,
        filename: &str,
        file_data: &[u8],
    ) -> Result<(), String> {
        // Store original file as base64
        let b64 = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, file_data);
        db::store_file_data(&self.db, job_id, &b64)
            .await
            .map_err(|e| format!("file store error: {e}"))?;

        // Parse
        db::update_job_status(&self.db, job_id, JobStatus::Parsing)
            .await
            .map_err(|e| format!("status update error: {e}"))?;

        let parsed = parser::parse_screenplay(filename, file_data)
            .map_err(|e| format!("parse error: {e}"))?;

        info!(job_id = %job_id, scenes = parsed.scenes.len(), "parsed screenplay");

        // Embed & index
        db::update_job_status(&self.db, job_id, JobStatus::Embedding)
            .await
            .map_err(|e| format!("status update error: {e}"))?;

        rag::index_scenes(&self.db, &self.llm, job_id, &parsed.scenes).await?;

        // Analyze with LLM
        db::update_job_status(&self.db, job_id, JobStatus::Analyzing)
            .await
            .map_err(|e| format!("status update error: {e}"))?;

        let user_prompt = build_user_prompt(
            &self.db,
            &self.llm,
            job_id,
            &parsed.raw_text,
            &parsed.scenes,
        )
        .await?;

        let response = self
            .llm
            .chat(BREAKDOWN_SYSTEM_PROMPT, &user_prompt)
            .await
            .map_err(|e| format!("LLM error: {e}"))?;

        // Parse response: extract JSON, markdown is optional
        let (json_part, md_part) = split_json_markdown(&response);

        // Validate it's valid JSON
        let _: serde_json::Value = serde_json::from_str(&json_part)
            .map_err(|e| format!("failed to parse LLM JSON: {e}\nRaw: {json_part}"))?;

        let md_opt = if md_part.is_empty() { None } else { Some(md_part.as_str()) };

        db::update_job_result(&self.db, job_id, &json_part, md_opt)
            .await
            .map_err(|e| format!("result store error: {e}"))?;

        info!(job_id = %job_id, "job completed");
        Ok(())
    }
}

/// Build the user prompt with compact RAG context.
///
/// Instead of per-scene context (which bloats the prompt), we build a single
/// compact summary: the entity graph + a few representative similar chunks.
async fn build_user_prompt(
    db_conn: &Db,
    _llm: &LlmClient,
    job_id: &str,
    raw_text: &str,
    _scenes: &[ParsedScene],
) -> Result<String, String> {
    let mut prompt = String::new();

    // Get entity graph (characters, locations, props) — compact and useful
    let entities = db::get_entities_for_job(db_conn, job_id.to_string())
        .await
        .map_err(|e| format!("entity fetch error: {e}"))?;

    if !entities.is_empty() {
        prompt.push_str("=== KNOWN ENTITIES (for continuity) ===\n");
        for ent in &entities {
            if let (Some(kind), Some(name)) = (ent.get("kind"), ent.get("name")) {
                prompt.push_str(&format!("- {}: {}\n", kind, name));
            }
        }
        prompt.push_str("=== END ENTITIES ===\n\n");
    }

    prompt.push_str("=== SCREENPLAY TEXT ===\n");
    prompt.push_str(raw_text);

    // Reinforce the output format at the end (closer to where the model generates)
    prompt.push_str("\n=== END SCREENPLAY TEXT ===\n\n");
    prompt.push_str("IMPORTANT: Respond with ONLY a valid JSON object following the exact schema from your instructions. Do NOT write an analysis, summary, or commentary. Start your response with { and end with }.\n");

    Ok(prompt)
}

/// Split LLM response into JSON and Markdown parts.
fn split_json_markdown(response: &str) -> (String, String) {
    let trimmed = response.trim();

    // Try to find the JSON object boundaries
    if let Some(json_start) = trimmed.find('{') {
        // Find matching closing brace by counting depth
        let chars: Vec<char> = trimmed.chars().collect();
        let mut depth = 0;
        let mut json_end = json_start;

        for (i, &ch) in chars.iter().enumerate().skip(json_start) {
            match ch {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        json_end = i;
                        break;
                    }
                }
                _ => {}
            }
        }

        let json_part = &trimmed[json_start..=json_end];
        let md_part = trimmed[json_end + 1..].trim();

        (json_part.to_string(), md_part.to_string())
    } else {
        // Fallback: treat entire response as JSON
        (trimmed.to_string(), String::new())
    }
}
