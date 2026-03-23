use crate::config::Config;
use crate::models::{Chunk, Job, JobStatus};
use surrealdb::engine::remote::ws::{Client, Ws};
use surrealdb::opt::auth::Root;
use surrealdb::Surreal;

pub type Db = Surreal<Client>;

/// Connect to SurrealDB and run the schema.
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
        DEFINE FIELD IF NOT EXISTS status      ON jobs TYPE string;
        DEFINE FIELD IF NOT EXISTS filename    ON jobs TYPE string;
        DEFINE FIELD IF NOT EXISTS model       ON jobs TYPE string;
        DEFINE FIELD IF NOT EXISTS error       ON jobs TYPE option<string>;
        DEFINE FIELD IF NOT EXISTS result_json ON jobs TYPE option<string>;
        DEFINE FIELD IF NOT EXISTS result_markdown ON jobs TYPE option<string>;
        DEFINE FIELD IF NOT EXISTS file_data   ON jobs TYPE option<string>;
        DEFINE FIELD IF NOT EXISTS created_at  ON jobs TYPE string;
        DEFINE FIELD IF NOT EXISTS updated_at  ON jobs TYPE string;

        DEFINE TABLE IF NOT EXISTS chunks SCHEMAFULL;
        DEFINE FIELD IF NOT EXISTS job_id        ON chunks TYPE string;
        DEFINE FIELD IF NOT EXISTS scene_numbers ON chunks TYPE array<int>;
        DEFINE FIELD IF NOT EXISTS text          ON chunks TYPE string;
        DEFINE FIELD IF NOT EXISTS embedding     ON chunks TYPE array<float>;
        DEFINE INDEX IF NOT EXISTS idx_chunks_embedding ON chunks
            FIELDS embedding HNSW DIMENSION {dim} DIST COSINE;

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

pub async fn create_job(db: &Db, job: Job) -> Result<String, surrealdb::Error> {
    let id = uuid::Uuid::new_v4().to_string();
    let _: Option<Job> = db
        .create(("jobs", id.as_str()))
        .content(job)
        .await?;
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

pub async fn update_job_result(
    db: &Db,
    id: &str,
    result_json: &str,
    result_markdown: Option<&str>,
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

pub async fn update_job_error(
    db: &Db,
    id: &str,
    error: &str,
) -> Result<(), surrealdb::Error> {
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

pub async fn store_file_data(
    db: &Db,
    id: &str,
    file_b64: &str,
) -> Result<(), surrealdb::Error> {
    let _: Option<Job> = db
        .update(("jobs", id))
        .merge(serde_json::json!({
            "file_data": file_b64,
        }))
        .await?;
    Ok(())
}

// ── Chunks ──

pub async fn store_chunk(db: &Db, chunk: Chunk) -> Result<(), surrealdb::Error> {
    let _: Option<Chunk> = db.create(("chunks", uuid::Uuid::new_v4().to_string().as_str()))
        .content(chunk)
        .await?;
    Ok(())
}

#[allow(dead_code)]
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
