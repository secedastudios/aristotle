//! Axum request handlers for both the web UI and the JSON API.
//!
//! Web UI (Askama templates + Datastar):
//! - `GET /`                          Upload form
//! - `POST /jobs`                     Create job from form, redirect to status page
//! - `GET /jobs/:id`                  Status page, opens SSE stream for live updates
//! - `GET /partials/job-status/:id`   SSE stream that pushes fragments until terminal
//!
//! JSON API:
//! - `POST /api/v1/jobs`       Create job, returns `{ job_id }` as 202
//! - `GET /api/v1/jobs/:id`    Job status + results
//!
//! Both the web form and the API endpoint share `do_create_job` for the
//! actual multipart parsing and job creation.

use aristotle::db::{self, Db};
use aristotle::models::{Job, JobCreated, JobStatus, JobStatusResponse};
use aristotle::queue::JobQueue;
use askama::Template;
use axum::extract::{Multipart, Path, State};
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Json, Redirect, Response};
use futures::stream::Stream;
use std::convert::Infallible;
use sysinfo::System;

/// Shared state injected into every handler via Axum's `State` extractor.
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
    progress: Option<String>,
    terminal: bool,
    error: Option<String>,
    result_json: Option<String>,
    result_markdown: Option<String>,
}

#[derive(Template)]
#[template(path = "partials/job_status.html")]
struct JobStatusFragment {
    status: String,
    progress: Option<String>,
    terminal: bool,
    error: Option<String>,
    result_json: Option<String>,
    result_markdown: Option<String>,
}

fn render_template(tmpl: &impl Template) -> Result<Html<String>, (StatusCode, String)> {
    tmpl.render().map(Html).map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("template error: {e}"),
        )
    })
}

// ── Page handlers ──

pub async fn index() -> Result<Html<String>, (StatusCode, String)> {
    render_template(&IndexTemplate)
}

pub async fn create_job_form(
    State(state): State<AppState>,
    multipart: Multipart,
) -> Result<Redirect, (StatusCode, String)> {
    let job_id = do_create_job(state, multipart).await?;
    Ok(Redirect::to(&format!("/jobs/{job_id}")))
}

pub async fn show_job(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Html<String>, (StatusCode, String)> {
    let job = fetch_job(&state.db, &id).await?;
    let tmpl = JobTemplate {
        job_id: id,
        filename: job.filename.clone(),
        status: job.status.as_str().into(),
        progress: job.progress_str(),
        terminal: job.status.is_terminal(),
        error: job.error,
        result_json: job.result_json.map(|s| pretty_json(&s)),
        result_markdown: job.result_markdown,
    };
    render_template(&tmpl)
}

/// SSE stream that pushes status fragments to Datastar until the job
/// reaches a terminal state (done or failed). The server holds the
/// connection open and checks the DB every second, only sending a new
/// fragment when something actually changes.
pub async fn job_status_fragment(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Response, (StatusCode, String)> {
    // Verify the job exists before opening the stream
    let _ = fetch_job(&state.db, &id).await?;

    let stream = job_status_stream(state.db, id);

    Ok((
        StatusCode::OK,
        [
            ("content-type", "text/event-stream"),
            ("cache-control", "no-cache"),
        ],
        axum::body::Body::from_stream(stream),
    )
        .into_response())
}

/// Returns an async stream that yields SSE events. Checks the DB every
/// second and sends a fragment when the status or progress changes.
/// Closes the stream once the job is done or failed.
fn job_status_stream(db: Db, job_id: String) -> impl Stream<Item = Result<String, Infallible>> {
    async_stream::stream! {
        let mut last_status = String::new();
        let mut last_progress: Option<String> = None;

        loop {
            let job = match db::get_job(&db, &job_id).await {
                Ok(Some(job)) => job,
                _ => break,
            };

            let current_status = job.status.as_str().to_string();
            let current_progress = job.progress_str();

            // Only send a fragment if something changed
            if current_status != last_status || current_progress != last_progress {
                last_status = current_status;
                last_progress = current_progress;

                let terminal = job.status.is_terminal();
                let fragment = JobStatusFragment {
                    status: job.status.as_str().into(),
                    progress: job.progress_str(),
                    terminal,
                    error: job.error,
                    result_json: job.result_json.map(|s| pretty_json(&s)),
                    result_markdown: job.result_markdown,
                };

                if let Ok(html) = fragment.render() {
                    yield Ok(format_sse_fragment(&html));
                }

                if terminal {
                    break;
                }
            }

            tokio::time::sleep(tokio::time::Duration::from_secs(1)).await;
        }
    }
}

// ── JSON API handlers ──

pub async fn create_job(
    State(state): State<AppState>,
    multipart: Multipart,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let job_id = do_create_job(state, multipart).await?;
    Ok((StatusCode::ACCEPTED, Json(JobCreated { job_id })))
}

pub async fn get_job(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let job = fetch_job(&state.db, &id).await?;
    Ok(Json(JobStatusResponse::from_job(id, job)))
}

pub async fn healthcheck(State(state): State<AppState>) -> Json<serde_json::Value> {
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

async fn fetch_job(db: &Db, id: &str) -> Result<Job, (StatusCode, String)> {
    db::get_job(db, id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("db error: {e}")))?
        .ok_or((StatusCode::NOT_FOUND, "job not found".into()))
}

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
        match field.name().unwrap_or("") {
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
        scenes_total: None,
        scenes_completed: None,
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

/// Format an HTML fragment as a Datastar v0.21 SSE event.
/// Multi-line HTML needs each line prefixed with `data: `.
fn format_sse_fragment(html: &str) -> String {
    let mut sse = String::from("event: datastar-merge-fragments\n");
    for line in html.lines() {
        sse.push_str("data: ");
        sse.push_str(line);
        sse.push('\n');
    }
    sse.push('\n');
    sse
}
