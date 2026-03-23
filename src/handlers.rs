use crate::db::{self, Db};
use crate::models::{Job, JobCreated, JobStatus, JobStatusResponse};
use crate::queue::JobQueue;
use askama::Template;
use axum::extract::{Multipart, Path, State};
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Json, Redirect, Response};
use sysinfo::System;

#[derive(Clone)]
pub struct AppState {
    pub db: Db,
    pub queue: JobQueue,
}

// ── Templates ──

#[derive(Template)]
#[template(path = "pages/index.html")]
struct IndexTemplate;

#[derive(Template)]
#[template(path = "pages/job.html")]
struct JobTemplate {
    job_id: String,
    filename: String,
    status: String,
    terminal: bool,
    error: Option<String>,
    result_json: Option<String>,
    result_markdown: Option<String>,
}

#[derive(Template)]
#[template(path = "partials/job_status.html")]
struct JobStatusFragment {
    status: String,
    terminal: bool,
    error: Option<String>,
    result_json: Option<String>,
    result_markdown: Option<String>,
}

fn render_template(tmpl: &impl Template) -> Result<Html<String>, (StatusCode, String)> {
    tmpl.render()
        .map(Html)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("template error: {e}")))
}

// ── Page handlers ──

/// GET / — upload form.
pub async fn index() -> Result<Html<String>, (StatusCode, String)> {
    render_template(&IndexTemplate)
}

/// POST /jobs — web form upload, redirects to job page.
pub async fn create_job_form(
    State(state): State<AppState>,
    multipart: Multipart,
) -> Result<Redirect, (StatusCode, String)> {
    let job_id = do_create_job(state, multipart).await?;
    Ok(Redirect::to(&format!("/jobs/{job_id}")))
}

/// GET /jobs/:id — job status page with Datastar polling.
pub async fn show_job(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Html<String>, (StatusCode, String)> {
    let job = db::get_job(&state.db, &id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}")))?
        .ok_or((StatusCode::NOT_FOUND, "job not found".into()))?;

    let terminal = is_terminal(&job.status);
    let tmpl = JobTemplate {
        job_id: id,
        filename: job.filename,
        status: status_str(&job.status),
        terminal,
        error: job.error,
        result_json: job.result_json.map(|s| pretty_json(&s)),
        result_markdown: job.result_markdown,
    };

    render_template(&tmpl)
}

/// GET /partials/job-status/:id — Datastar SSE fragment for polling.
pub async fn job_status_fragment(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Response, (StatusCode, String)> {
    let job = db::get_job(&state.db, &id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}")))?
        .ok_or((StatusCode::NOT_FOUND, "job not found".into()))?;

    let terminal = is_terminal(&job.status);
    let fragment = JobStatusFragment {
        status: status_str(&job.status),
        terminal,
        error: job.error,
        result_json: job.result_json.map(|s| pretty_json(&s)),
        result_markdown: job.result_markdown,
    };

    let html = fragment.render().unwrap_or_default();
    let sse = format!(
        "event: datastar-merge-fragments\ndata: fragments {html}\n\n"
    );

    Ok((
        StatusCode::OK,
        [
            ("content-type", "text/event-stream"),
            ("cache-control", "no-cache"),
        ],
        sse,
    )
        .into_response())
}

// ── JSON API handlers ──

/// POST /api/v1/jobs — accept multipart with file + optional model param.
pub async fn create_job(
    State(state): State<AppState>,
    multipart: Multipart,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let job_id = do_create_job(state, multipart).await?;
    Ok((StatusCode::ACCEPTED, Json(JobCreated { job_id })))
}

/// GET /api/v1/jobs/:id — job status + results.
pub async fn get_job(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let job = db::get_job(&state.db, &id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}")))?
        .ok_or((StatusCode::NOT_FOUND, "job not found".into()))?;

    Ok(Json(JobStatusResponse::from_job(id, job)))
}

/// GET /healthcheck
pub async fn healthcheck(
    State(state): State<AppState>,
) -> Json<serde_json::Value> {
    let mut sys = System::new();
    sys.refresh_memory();
    sys.refresh_cpu_all();

    let db_ok = db::get_job(&state.db, "__healthcheck__").await.is_ok();

    Json(serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "status": if db_ok { "healthy" } else { "degraded" },
        "system": {
            "total_memory_mb": sys.total_memory() / 1024 / 1024,
            "used_memory_mb": sys.used_memory() / 1024 / 1024,
            "cpu_count": sys.cpus().len(),
        },
        "services": {
            "database": if db_ok { "connected" } else { "unreachable" },
        }
    }))
}

// ── Shared logic ──

async fn do_create_job(
    state: AppState,
    mut multipart: Multipart,
) -> Result<String, (StatusCode, String)> {
    let mut filename = String::new();
    let mut file_data: Vec<u8> = Vec::new();
    let mut model = None;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("multipart error: {e}")))?
    {
        let name = field.name().unwrap_or("").to_string();
        match name.as_str() {
            "file" => {
                filename = field.file_name().unwrap_or("unknown").to_string();
                file_data = field
                    .bytes()
                    .await
                    .map_err(|e| (StatusCode::BAD_REQUEST, format!("read error: {e}")))?
                    .to_vec();
            }
            "model" => {
                model = Some(
                    field
                        .text()
                        .await
                        .map_err(|e| (StatusCode::BAD_REQUEST, format!("read error: {e}")))?,
                );
            }
            _ => {}
        }
    }

    if file_data.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "no file uploaded".into()));
    }

    let now = chrono::Utc::now().to_rfc3339();
    let job = Job {
        id: None,
        status: JobStatus::Queued,
        filename: filename.clone(),
        model: model.unwrap_or_default(),
        error: None,
        result_json: None,
        result_markdown: None,
        created_at: now.clone(),
        updated_at: now,
    };

    let job_id = db::create_job(&state.db, job)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}")))?;

    state.queue.submit(job_id.clone(), filename, file_data);

    Ok(job_id)
}

fn pretty_json(s: &str) -> String {
    serde_json::from_str::<serde_json::Value>(s)
        .and_then(|v| serde_json::to_string_pretty(&v))
        .unwrap_or_else(|_| s.to_string())
}

fn is_terminal(status: &JobStatus) -> bool {
    matches!(status, JobStatus::Done | JobStatus::Failed)
}

fn status_str(status: &JobStatus) -> String {
    match status {
        JobStatus::Queued => "queued",
        JobStatus::Parsing => "parsing",
        JobStatus::Embedding => "embedding",
        JobStatus::Analyzing => "analyzing",
        JobStatus::Done => "done",
        JobStatus::Failed => "failed",
    }
    .to_string()
}
