//! Background job processing. This is where the actual work happens.
//!
//! When a screenplay is uploaded, the handler creates a job record and calls
//! `JobQueue::submit`, which spawns a tokio task. A semaphore limits how many
//! jobs run at once (default 2) to avoid overloading the LLM.
//!
//! The pipeline inside `process()`:
//!
//! 1. Store the uploaded file as base64
//! 2. Parse the screenplay (auto-detect format)
//! 3. RAG indexing: chunk scenes, embed them, build an entity graph
//! 4. Extract metadata from the title page (small LLM call, with parser fallback)
//! 5. Break down each scene one at a time:
//!    - Gather RAG context: last 3 breakdowns, top 3 similar chunks, entity graph
//!    - Ask the LLM to analyze just this one scene
//!    - Store the breakdown in SurrealDB
//!    - If the LLM call fails, store a skeleton and move on
//! 6. Assemble the final JSON from all stored breakdowns (plain Rust, no LLM)
//!
//! The incremental approach means each LLM call is small (a single scene
//! plus context), and one bad scene can't ruin the whole job.

use crate::db::{self, Db};
use crate::llm::LlmClient;
use crate::models::{
    JobStatus, LlmMetadataResponse, LlmSceneBreakdown, ParsedScene, SceneBreakdown, ScriptMetadata,
    ScriptMetadataRecord,
};
use crate::parser;
use crate::prompts::{BREAKDOWN_SYSTEM_PROMPT, METADATA_SYSTEM_PROMPT};
use crate::rag;
use std::sync::Arc;
use tokio::sync::Semaphore;
use tracing::{error, info, warn};

/// Async job processor. Cloned cheaply (the semaphore is behind an Arc).
/// Call `submit()` to kick off background processing; it returns immediately.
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

    pub fn submit(&self, job_id: String, filename: String, file_data: Vec<u8>) {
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

    async fn process(&self, job_id: &str, filename: &str, file_data: &[u8]) -> Result<(), String> {
        // Store original file
        let b64 = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, file_data);
        db::store_file_data(&self.db, job_id, &b64)
            .await
            .map_err(|e| format!("file store error: {e}"))?;

        // Parse
        self.set_status(job_id, JobStatus::Parsing).await?;
        let parsed = parser::parse_screenplay(filename, file_data)
            .map_err(|e| format!("parse error: {e}"))?;
        let scene_count = parsed.scenes.len() as i64;
        info!(job_id = %job_id, scenes = scene_count, "parsed screenplay");

        // Embed & index
        self.set_status(job_id, JobStatus::Embedding).await?;
        rag::index_scenes(&self.db, &self.llm, job_id, &parsed.scenes).await?;

        // Incremental breakdown
        self.set_status(job_id, JobStatus::BreakingDown).await?;
        db::update_job_progress(&self.db, job_id, scene_count, 0)
            .await
            .map_err(|e| format!("progress update error: {e}"))?;

        self.extract_metadata(job_id, &parsed.raw_text, &parsed.metadata)
            .await?;

        for (i, scene) in parsed.scenes.iter().enumerate() {
            let scene_num = (i + 1) as i64;
            info!(job_id = %job_id, scene = scene_num, total = scene_count, "breaking down scene");

            let context = rag::retrieve_context(&self.db, &self.llm, job_id, scene)
                .await
                .unwrap_or_default();

            match self
                .breakdown_scene(job_id, scene, scene_num, &context)
                .await
            {
                Ok(()) => {}
                Err(e) => {
                    warn!(job_id = %job_id, scene = scene_num, error = %e, "scene failed, storing skeleton");
                    store_skeleton(scene, job_id).store(&self.db).await?;
                }
            }

            db::update_job_progress(&self.db, job_id, scene_count, scene_num)
                .await
                .map_err(|e| format!("progress update error: {e}"))?;
        }

        // Assemble final outputs from DB (pure Rust, no LLM)
        let (final_json, final_markdown) = assemble_outputs(&self.db, job_id).await?;
        db::update_job_result(&self.db, job_id, &final_json, &final_markdown)
            .await
            .map_err(|e| format!("result store error: {e}"))?;

        info!(job_id = %job_id, "job completed");
        Ok(())
    }

    async fn set_status(&self, job_id: &str, status: JobStatus) -> Result<(), String> {
        db::update_job_status(&self.db, job_id, status)
            .await
            .map_err(|e| format!("status update error: {e}"))
    }

    async fn breakdown_scene(
        &self,
        job_id: &str,
        scene: &ParsedScene,
        scene_num: i64,
        context: &str,
    ) -> Result<(), String> {
        let user_prompt = build_scene_prompt(scene, context);
        let response = self
            .llm
            .chat(BREAKDOWN_SYSTEM_PROMPT, &user_prompt)
            .await
            .map_err(|e| format!("LLM error: {e}"))?;

        let llm_bd = parse_scene_response(&response)?;
        let breakdown = SceneBreakdown {
            id: None,
            job_id: job_id.to_string(),
            scene_number: scene_num,
            scene_heading: scene.heading.clone(),
            int_ext: llm_bd.int_ext,
            location: llm_bd.location.unwrap_or_default(),
            time_of_day: llm_bd.time_of_day.unwrap_or_default(),
            page_length: llm_bd.page_length.unwrap_or_else(|| "1/8".into()),
            cast: llm_bd.cast,
            extras_background: llm_bd.extras_background,
            speaking_cast: llm_bd.speaking_cast,
            props: llm_bd.props,
            wardrobe: llm_bd.wardrobe,
            makeup_hair: llm_bd.makeup_hair,
            special_effects: llm_bd.special_effects,
            stunts: llm_bd.stunts,
            animals: llm_bd.animals,
            sound_effects: llm_bd.sound_effects,
            music: llm_bd.music,
            visual_effects: llm_bd.visual_effects,
            created_at: chrono::Utc::now().to_rfc3339(),
        };

        db::store_scene_breakdown(&self.db, breakdown)
            .await
            .map_err(|e| format!("breakdown store error: {e}"))
    }

    async fn extract_metadata(
        &self,
        job_id: &str,
        raw_text: &str,
        parser_metadata: &ScriptMetadata,
    ) -> Result<(), String> {
        let first_pages: String = raw_text.chars().take(4000).collect();
        let user_prompt =
            format!("Extract metadata from this screenplay's title page:\n\n{first_pages}");

        let record = self
            .llm
            .chat(METADATA_SYSTEM_PROMPT, &user_prompt)
            .await
            .ok()
            .and_then(|response| {
                let json_str = extract_json(&response);
                serde_json::from_str::<LlmMetadataResponse>(&json_str).ok()
            })
            .map(|llm_meta| ScriptMetadataRecord {
                id: None,
                job_id: job_id.to_string(),
                title: llm_meta.title,
                subtitle_or_quote: llm_meta.subtitle_or_quote,
                writers: llm_meta.writers,
                credit_line: llm_meta.credit_line,
                draft_date: llm_meta.draft_date,
                contact_info: llm_meta
                    .contact_info
                    .and_then(|v| serde_json::to_string(&v).ok()),
                other_notes: llm_meta.other_notes,
                created_at: chrono::Utc::now().to_rfc3339(),
            })
            .unwrap_or_else(|| {
                warn!(job_id = %job_id, "LLM metadata extraction failed, using parser fallback");
                metadata_from_parser(job_id, parser_metadata)
            });

        db::store_script_metadata(&self.db, record)
            .await
            .map_err(|e| format!("metadata store error: {e}"))
    }
}

// ── Helpers ──

fn metadata_from_parser(job_id: &str, meta: &ScriptMetadata) -> ScriptMetadataRecord {
    ScriptMetadataRecord {
        id: None,
        job_id: job_id.to_string(),
        title: meta.title.clone(),
        subtitle_or_quote: meta.subtitle_or_quote.clone(),
        writers: meta.writers.clone(),
        credit_line: meta.credit_line.clone(),
        draft_date: meta.draft_date.clone(),
        contact_info: meta.contact_info.clone(),
        other_notes: meta.other_notes.clone(),
        created_at: chrono::Utc::now().to_rfc3339(),
    }
}

fn build_scene_prompt(scene: &ParsedScene, context: &str) -> String {
    let mut prompt = String::with_capacity(context.len() + scene.body.len() + 256);

    if !context.is_empty() {
        prompt.push_str(context);
        prompt.push_str("\n\n");
    }

    prompt.push_str("=== SCENE TO ANALYZE ===\n");
    prompt.push_str(&scene.heading);
    prompt.push('\n');
    prompt.push_str(&scene.body);
    prompt.push_str("\n=== END SCENE ===\n\n");
    prompt.push_str(
        "Respond with ONLY a valid JSON object. Start with { and end with }. No code fences.",
    );
    prompt
}

fn parse_scene_response(response: &str) -> Result<LlmSceneBreakdown, String> {
    let json_str = extract_json(response);
    serde_json::from_str::<LlmSceneBreakdown>(&json_str)
        .map_err(|e| format!("JSON parse error: {e}\nRaw: {json_str}"))
}

/// Pull a JSON object out of an LLM response. LLMs sometimes wrap their
/// output in ```json code fences or add commentary before/after the JSON.
/// This finds the first `{`, tracks brace depth, and returns the balanced
/// substring.
fn extract_json(response: &str) -> String {
    let trimmed = response.trim();

    // Strip code fences
    let text = match trimmed.strip_prefix("```") {
        Some(rest) => rest
            .find('\n')
            .map(|i| &rest[i + 1..])
            .unwrap_or(rest)
            .rfind("```")
            .map_or(rest, |i| &rest[..i])
            .trim(),
        None => trimmed,
    };

    // Find balanced braces
    let Some(start) = text.find('{') else {
        return text.to_string();
    };

    let mut depth = 0usize;
    let end = text[start..]
        .char_indices()
        .find_map(|(i, ch)| {
            match ch {
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }
            (depth == 0).then_some(start + i)
        })
        .unwrap_or(text.len() - 1);

    text[start..=end].to_string()
}

/// Wraps a scene breakdown with all-empty fields. Used when the LLM fails
/// for a scene so we still have a record in the DB (better than a gap).
struct SkeletonBuilder(SceneBreakdown);

fn store_skeleton(scene: &ParsedScene, job_id: &str) -> SkeletonBuilder {
    SkeletonBuilder(SceneBreakdown {
        id: None,
        job_id: job_id.to_string(),
        scene_number: scene.scene_number as i64,
        scene_heading: scene.heading.clone(),
        int_ext: None,
        location: String::new(),
        time_of_day: String::new(),
        page_length: "1/8".into(),
        cast: vec![],
        extras_background: vec![],
        speaking_cast: vec![],
        props: vec![],
        wardrobe: vec![],
        makeup_hair: vec![],
        special_effects: vec![],
        stunts: vec![],
        animals: vec![],
        sound_effects: vec![],
        music: vec![],
        visual_effects: vec![],
        created_at: chrono::Utc::now().to_rfc3339(),
    })
}

impl SkeletonBuilder {
    async fn store(self, db: &Db) -> Result<(), String> {
        db::store_scene_breakdown(db, self.0)
            .await
            .map_err(|e| format!("skeleton store error: {e}"))
    }
}

/// Read all scene breakdowns and metadata from SurrealDB and build both
/// the final JSON and a human-readable markdown report. Pure Rust, no LLM.
async fn assemble_outputs(db_conn: &Db, job_id: &str) -> Result<(String, String), String> {
    let metadata = db::get_script_metadata(db_conn, job_id)
        .await
        .map_err(|e| format!("metadata fetch error: {e}"))?;

    let breakdowns = db::get_scene_breakdowns(db_conn, job_id)
        .await
        .map_err(|e| format!("breakdowns fetch error: {e}"))?;

    let json = assemble_json(&metadata, &breakdowns)?;
    let markdown = assemble_markdown(&metadata, &breakdowns);

    Ok((json, markdown))
}

fn assemble_json(
    metadata: &Option<ScriptMetadataRecord>,
    breakdowns: &[SceneBreakdown],
) -> Result<String, String> {
    let meta_json = metadata
        .as_ref()
        .map(|meta| {
            serde_json::json!({
                "title": meta.title,
                "subtitle_or_quote": meta.subtitle_or_quote,
                "writers": meta.writers,
                "credit_line": meta.credit_line,
                "draft_date": meta.draft_date,
                "contact_info": meta.contact_info.as_ref().and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok()),
                "other_notes": meta.other_notes,
            })
        })
        .unwrap_or_else(|| serde_json::json!({
            "title": null, "subtitle_or_quote": null, "writers": [],
            "credit_line": null, "draft_date": null, "contact_info": null, "other_notes": null,
        }));

    let scenes_json: Vec<serde_json::Value> = breakdowns
        .iter()
        .map(|bd| {
            serde_json::json!({
                "scene_number": bd.scene_number.to_string(),
                "scene_heading": bd.scene_heading,
                "page_length": bd.page_length,
                "int_ext": bd.int_ext,
                "location": bd.location,
                "time_of_day": bd.time_of_day,
                "cast": bd.cast,
                "extras_background": bd.extras_background,
                "speaking_cast": bd.speaking_cast,
                "props": bd.props,
                "wardrobe": bd.wardrobe,
                "makeup_hair": bd.makeup_hair,
                "special_effects": bd.special_effects,
                "stunts": bd.stunts,
                "animals": bd.animals,
                "sound_effects": bd.sound_effects,
                "music": bd.music,
                "visual_effects": bd.visual_effects,
            })
        })
        .collect();

    serde_json::to_string_pretty(&serde_json::json!({
        "script_metadata": meta_json,
        "scenes": scenes_json,
    }))
    .map_err(|e| format!("JSON serialization error: {e}"))
}

/// Build a production-ready markdown breakdown report from DB records.
fn assemble_markdown(
    metadata: &Option<ScriptMetadataRecord>,
    breakdowns: &[SceneBreakdown],
) -> String {
    let mut md = String::with_capacity(breakdowns.len() * 512);

    // Title and metadata block
    match metadata {
        Some(meta) => {
            md.push_str(&format!(
                "# {}\n\n",
                meta.title.as_deref().unwrap_or("Untitled")
            ));

            if !meta.writers.is_empty() {
                md.push_str(&format!(
                    "**{}** {}\n\n",
                    meta.credit_line.as_deref().unwrap_or("Written by"),
                    meta.writers.join(", ")
                ));
            }

            if let Some(draft) = &meta.draft_date {
                md.push_str(&format!("**Draft:** {draft}\n\n"));
            }

            if let Some(notes) = &meta.other_notes {
                md.push_str(&format!("{notes}\n\n"));
            }

            md.push_str("---\n\n");
        }
        None => {
            md.push_str("# Script Breakdown\n\n---\n\n");
        }
    }

    // Scene count summary
    md.push_str(&format!("**{} scenes**\n\n", breakdowns.len()));

    // Each scene
    for bd in breakdowns {
        md.push_str(&format!(
            "## Scene {} - {}\n\n",
            bd.scene_number, bd.scene_heading
        ));

        md.push_str(&format!(
            "| | |\n|---|---|\n| **Page length** | {} |\n| **Location** | {} |\n| **Time** | {} |\n",
            bd.page_length, bd.location, bd.time_of_day
        ));

        if let Some(ie) = &bd.int_ext {
            md.push_str(&format!("| **Int/Ext** | {ie} |\n"));
        }

        md.push('\n');

        list_section(&mut md, "Cast", &bd.cast);
        list_section(&mut md, "Speaking cast", &bd.speaking_cast);
        list_section(&mut md, "Extras/background", &bd.extras_background);
        list_section(&mut md, "Props", &bd.props);
        list_section(&mut md, "Wardrobe", &bd.wardrobe);
        list_section(&mut md, "Makeup/hair", &bd.makeup_hair);
        list_section(&mut md, "Special effects", &bd.special_effects);
        list_section(&mut md, "Stunts", &bd.stunts);
        list_section(&mut md, "Animals", &bd.animals);
        list_section(&mut md, "Sound effects", &bd.sound_effects);
        list_section(&mut md, "Music", &bd.music);
        list_section(&mut md, "Visual effects", &bd.visual_effects);

        md.push_str("---\n\n");
    }

    md
}

fn list_section(md: &mut String, label: &str, items: &[String]) {
    if items.is_empty() {
        return;
    }
    md.push_str(&format!("**{label}:** {}\n\n", items.join(", ")));
}
