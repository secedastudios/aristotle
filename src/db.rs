//! SurrealDB connection and all database operations.
//!
//! The schema is created inline on startup (`init_schema`), so there's no
//! separate migration step needed. Just point the app at a running SurrealDB
//! instance and it handles the rest.
//!
//! Tables: `jobs`, `script_metadata`, `scene_breakdowns`, `chunks`, `entities`,
//! `scene_entity`. All are SCHEMAFULL. See `schema.surql` for the canonical
//! reference; `init_schema` mirrors it with the embedding dimension injected
//! from config.

use crate::config::Config;
use crate::models::{Chunk, Job, JobStatus, SceneBreakdown, ScriptMetadataRecord};
use surrealdb::engine::remote::ws::{Client, Ws};
use surrealdb::opt::auth::Root;
use surrealdb::Surreal;

/// Alias for the SurrealDB WebSocket client. Passed around as shared state.
pub type Db = Surreal<Client>;

/// Connect to SurrealDB, authenticate, select the namespace/database,
/// and create all tables and indexes if they don't exist.
pub async fn connect(cfg: &Config) -> Result<Db, surrealdb::Error> {
    let db = Surreal::new::<Ws>(&cfg.surreal_url).await?;
    db.signin(Root {
        username: cfg.surreal_user.clone(),
        password: cfg.surreal_pass.clone(),
    })
    .await?;
    db.use_ns(&cfg.surreal_ns).use_db(&cfg.surreal_db).await?;
    init_schema(&db, cfg).await?;
    Ok(db)
}

async fn init_schema(db: &Db, cfg: &Config) -> Result<(), surrealdb::Error> {
    let dim = cfg.embed_dimension;
    let schema = format!(
        r#"
        DEFINE TABLE IF NOT EXISTS jobs SCHEMAFULL;
        DEFINE FIELD IF NOT EXISTS status           ON jobs TYPE string;
        DEFINE FIELD IF NOT EXISTS filename         ON jobs TYPE string;
        DEFINE FIELD IF NOT EXISTS model            ON jobs TYPE string;
        DEFINE FIELD IF NOT EXISTS error            ON jobs TYPE option<string>;
        DEFINE FIELD IF NOT EXISTS result_json      ON jobs TYPE option<string>;
        DEFINE FIELD IF NOT EXISTS result_markdown  ON jobs TYPE option<string>;
        DEFINE FIELD IF NOT EXISTS file_data        ON jobs TYPE option<string>;
        DEFINE FIELD IF NOT EXISTS scenes_total     ON jobs TYPE option<int>;
        DEFINE FIELD IF NOT EXISTS scenes_completed ON jobs TYPE option<int>;
        DEFINE FIELD IF NOT EXISTS created_at       ON jobs TYPE string;
        DEFINE FIELD IF NOT EXISTS updated_at       ON jobs TYPE string;

        DEFINE TABLE IF NOT EXISTS script_metadata SCHEMAFULL;
        DEFINE FIELD IF NOT EXISTS job_id            ON script_metadata TYPE string;
        DEFINE FIELD IF NOT EXISTS title             ON script_metadata TYPE option<string>;
        DEFINE FIELD IF NOT EXISTS subtitle_or_quote ON script_metadata TYPE option<string>;
        DEFINE FIELD IF NOT EXISTS writers           ON script_metadata TYPE array<string>;
        DEFINE FIELD IF NOT EXISTS credit_line       ON script_metadata TYPE option<string>;
        DEFINE FIELD IF NOT EXISTS draft_date        ON script_metadata TYPE option<string>;
        DEFINE FIELD IF NOT EXISTS contact_info      ON script_metadata TYPE option<string>;
        DEFINE FIELD IF NOT EXISTS other_notes       ON script_metadata TYPE option<string>;
        DEFINE FIELD IF NOT EXISTS created_at        ON script_metadata TYPE string;
        DEFINE INDEX IF NOT EXISTS idx_script_metadata_job ON script_metadata FIELDS job_id UNIQUE;

        DEFINE TABLE IF NOT EXISTS scene_breakdowns SCHEMAFULL;
        DEFINE FIELD IF NOT EXISTS job_id            ON scene_breakdowns TYPE string;
        DEFINE FIELD IF NOT EXISTS scene_number      ON scene_breakdowns TYPE int;
        DEFINE FIELD IF NOT EXISTS scene_heading     ON scene_breakdowns TYPE string;
        DEFINE FIELD IF NOT EXISTS int_ext           ON scene_breakdowns TYPE option<string>;
        DEFINE FIELD IF NOT EXISTS location          ON scene_breakdowns TYPE string;
        DEFINE FIELD IF NOT EXISTS time_of_day       ON scene_breakdowns TYPE string;
        DEFINE FIELD IF NOT EXISTS page_length       ON scene_breakdowns TYPE string;
        DEFINE FIELD IF NOT EXISTS cast              ON scene_breakdowns TYPE array<string>;
        DEFINE FIELD IF NOT EXISTS extras_background ON scene_breakdowns TYPE array<string>;
        DEFINE FIELD IF NOT EXISTS speaking_cast     ON scene_breakdowns TYPE array<string>;
        DEFINE FIELD IF NOT EXISTS props             ON scene_breakdowns TYPE array<string>;
        DEFINE FIELD IF NOT EXISTS wardrobe          ON scene_breakdowns TYPE array<string>;
        DEFINE FIELD IF NOT EXISTS makeup_hair       ON scene_breakdowns TYPE array<string>;
        DEFINE FIELD IF NOT EXISTS special_effects   ON scene_breakdowns TYPE array<string>;
        DEFINE FIELD IF NOT EXISTS stunts            ON scene_breakdowns TYPE array<string>;
        DEFINE FIELD IF NOT EXISTS animals           ON scene_breakdowns TYPE array<string>;
        DEFINE FIELD IF NOT EXISTS sound_effects     ON scene_breakdowns TYPE array<string>;
        DEFINE FIELD IF NOT EXISTS music             ON scene_breakdowns TYPE array<string>;
        DEFINE FIELD IF NOT EXISTS visual_effects    ON scene_breakdowns TYPE array<string>;
        DEFINE FIELD IF NOT EXISTS created_at        ON scene_breakdowns TYPE string;
        DEFINE INDEX IF NOT EXISTS idx_scene_breakdowns_job ON scene_breakdowns FIELDS job_id;
        DEFINE INDEX IF NOT EXISTS idx_scene_breakdowns_unique ON scene_breakdowns FIELDS job_id, scene_number UNIQUE;

        DEFINE TABLE IF NOT EXISTS chunks SCHEMAFULL;
        DEFINE FIELD IF NOT EXISTS job_id        ON chunks TYPE string;
        DEFINE FIELD IF NOT EXISTS scene_numbers ON chunks TYPE array<int>;
        DEFINE FIELD IF NOT EXISTS text          ON chunks TYPE string;
        DEFINE FIELD IF NOT EXISTS embedding     ON chunks TYPE array<float>;
        DEFINE INDEX IF NOT EXISTS idx_chunks_embedding ON chunks
            FIELDS embedding HNSW DIMENSION {dim} DIST COSINE;
        DEFINE INDEX IF NOT EXISTS idx_chunks_job ON chunks FIELDS job_id;

        DEFINE TABLE IF NOT EXISTS entities SCHEMAFULL;
        DEFINE FIELD IF NOT EXISTS job_id ON entities TYPE string;
        DEFINE FIELD IF NOT EXISTS kind   ON entities TYPE string;
        DEFINE FIELD IF NOT EXISTS name   ON entities TYPE string;
        DEFINE INDEX IF NOT EXISTS idx_entities_job ON entities FIELDS job_id;

        DEFINE TABLE IF NOT EXISTS scene_entity SCHEMAFULL;
        DEFINE FIELD IF NOT EXISTS in   ON scene_entity TYPE record;
        DEFINE FIELD IF NOT EXISTS out  ON scene_entity TYPE record;
        "#
    );

    db.query(schema).await?;
    Ok(())
}

// ── Job CRUD ──

/// Insert a new job and return its UUID. The job starts in `Queued` status.
pub async fn create_job(db: &Db, job: Job) -> Result<String, surrealdb::Error> {
    let id = uuid::Uuid::new_v4().to_string();
    let _: Option<Job> = db.create(("jobs", id.as_str())).content(job).await?;
    Ok(id)
}

pub async fn get_job(db: &Db, id: &str) -> Result<Option<Job>, surrealdb::Error> {
    let job: Option<Job> = db.select(("jobs", id)).await?;
    Ok(job)
}

pub async fn update_job_status(
    db: &Db,
    id: &str,
    status: JobStatus,
) -> Result<(), surrealdb::Error> {
    let now = chrono::Utc::now().to_rfc3339();
    let _: Option<Job> = db
        .update(("jobs", id))
        .merge(serde_json::json!({
            "status": status,
            "updated_at": now,
        }))
        .await?;
    Ok(())
}

/// Update the scene progress counters. The UI polls these to show
/// "Scene 14 of 82" during the `BreakingDown` phase.
pub async fn update_job_progress(
    db: &Db,
    id: &str,
    scenes_total: i64,
    scenes_completed: i64,
) -> Result<(), surrealdb::Error> {
    let now = chrono::Utc::now().to_rfc3339();
    let _: Option<Job> = db
        .update(("jobs", id))
        .merge(serde_json::json!({
            "scenes_total": scenes_total,
            "scenes_completed": scenes_completed,
            "updated_at": now,
        }))
        .await?;
    Ok(())
}

/// Write the assembled JSON + markdown and mark the job as done. Called
/// once at the end after all scenes have been processed and assembled.
pub async fn update_job_result(
    db: &Db,
    id: &str,
    result_json: &str,
    result_markdown: &str,
) -> Result<(), surrealdb::Error> {
    let now = chrono::Utc::now().to_rfc3339();
    let _: Option<Job> = db
        .update(("jobs", id))
        .merge(serde_json::json!({
            "status": "done",
            "result_json": result_json,
            "result_markdown": result_markdown,
            "updated_at": now,
        }))
        .await?;
    Ok(())
}

pub async fn update_job_error(db: &Db, id: &str, error: &str) -> Result<(), surrealdb::Error> {
    let now = chrono::Utc::now().to_rfc3339();
    let _: Option<Job> = db
        .update(("jobs", id))
        .merge(serde_json::json!({
            "status": "failed",
            "error": error,
            "updated_at": now,
        }))
        .await?;
    Ok(())
}

/// Stash the original uploaded file as base64. Stored on the job record
/// so users can re-download it later without hitting the filesystem.
pub async fn store_file_data(db: &Db, id: &str, file_b64: &str) -> Result<(), surrealdb::Error> {
    let _: Option<Job> = db
        .update(("jobs", id))
        .merge(serde_json::json!({
            "file_data": file_b64,
        }))
        .await?;
    Ok(())
}

// ── Script metadata ──

pub async fn store_script_metadata(
    db: &Db,
    record: ScriptMetadataRecord,
) -> Result<(), surrealdb::Error> {
    let _: Option<ScriptMetadataRecord> = db
        .create(("script_metadata", uuid::Uuid::new_v4().to_string().as_str()))
        .content(record)
        .await?;
    Ok(())
}

pub async fn get_script_metadata(
    db: &Db,
    job_id: &str,
) -> Result<Option<ScriptMetadataRecord>, surrealdb::Error> {
    let mut result = db
        .query("SELECT * FROM script_metadata WHERE job_id = $job_id LIMIT 1")
        .bind(("job_id", job_id.to_string()))
        .await?;
    let records: Vec<ScriptMetadataRecord> = result.take(0)?;
    Ok(records.into_iter().next())
}

// ── Scene breakdowns ──

pub async fn store_scene_breakdown(
    db: &Db,
    breakdown: SceneBreakdown,
) -> Result<(), surrealdb::Error> {
    let _: Option<SceneBreakdown> = db
        .create((
            "scene_breakdowns",
            uuid::Uuid::new_v4().to_string().as_str(),
        ))
        .content(breakdown)
        .await?;
    Ok(())
}

pub async fn get_scene_breakdowns(
    db: &Db,
    job_id: &str,
) -> Result<Vec<SceneBreakdown>, surrealdb::Error> {
    let mut result = db
        .query("SELECT * FROM scene_breakdowns WHERE job_id = $job_id ORDER BY scene_number ASC")
        .bind(("job_id", job_id.to_string()))
        .await?;
    let breakdowns: Vec<SceneBreakdown> = result.take(0)?;
    Ok(breakdowns)
}

/// Fetch the last N completed scene breakdowns for a job, ordered by
/// scene number ascending. Used during RAG context retrieval so each
/// scene can see what the LLM found in the few scenes before it.
pub async fn get_recent_scene_breakdowns(
    db: &Db,
    job_id: &str,
    last_n: usize,
) -> Result<Vec<SceneBreakdown>, surrealdb::Error> {
    let query = format!(
        "SELECT * FROM scene_breakdowns WHERE job_id = $job_id ORDER BY scene_number DESC LIMIT {last_n}"
    );
    let mut result = db.query(query).bind(("job_id", job_id.to_string())).await?;
    let mut breakdowns: Vec<SceneBreakdown> = result.take(0)?;
    breakdowns.reverse(); // return in ascending order
    Ok(breakdowns)
}

// ── Chunks ──

pub async fn store_chunk(db: &Db, chunk: Chunk) -> Result<(), surrealdb::Error> {
    let _: Option<Chunk> = db
        .create(("chunks", uuid::Uuid::new_v4().to_string().as_str()))
        .content(chunk)
        .await?;
    Ok(())
}

/// Find the closest chunks by cosine similarity using the HNSW index.
/// The `limit` is baked into the query string because SurrealDB's vector
/// search operator doesn't accept parameterized limits.
pub async fn vector_search(
    db: &Db,
    query_embedding: Vec<f32>,
    job_id: String,
    limit: usize,
) -> Result<Vec<Chunk>, surrealdb::Error> {
    let query = format!(
        "SELECT * FROM chunks WHERE job_id = $job_id AND embedding <|{limit},COSINE|> $vec"
    );
    let mut result = db
        .query(query)
        .bind(("job_id", job_id))
        .bind(("vec", query_embedding))
        .await?;
    let chunks: Vec<Chunk> = result.take(0)?;
    Ok(chunks)
}

// ── Graph entities ──

pub async fn store_entity(
    db: &Db,
    job_id: &str,
    kind: &str,
    name: &str,
) -> Result<String, surrealdb::Error> {
    let id = uuid::Uuid::new_v4().to_string();
    let _: Option<serde_json::Value> = db
        .create(("entities", id.as_str()))
        .content(serde_json::json!({
            "job_id": job_id,
            "kind": kind,
            "name": name,
        }))
        .await?;
    Ok(id)
}

pub async fn get_entities_for_job(
    db: &Db,
    job_id: String,
) -> Result<Vec<serde_json::Value>, surrealdb::Error> {
    let mut result = db
        .query("SELECT * FROM entities WHERE job_id = $job_id")
        .bind(("job_id", job_id))
        .await?;
    let entities: Vec<serde_json::Value> = result.take(0)?;
    Ok(entities)
}
