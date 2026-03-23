mod config;
mod db;
mod handlers;
mod llm;
mod models;
mod parser;
mod prompts;
mod queue;
mod rag;

use axum::{routing::get, routing::post, Router};
use handlers::AppState;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;
use tracing::info;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "aristotle=info,tower_http=info".into()),
        )
        .init();

    let cfg = config::Config::from_env();
    info!("connecting to SurrealDB at {}", cfg.surreal_url);
    let db_conn = db::connect(&cfg).await?;

    let llm_client = llm::LlmClient::new(&cfg);
    let job_queue = queue::JobQueue::new(db_conn.clone(), llm_client, cfg.max_concurrent);

    let state = AppState {
        db: db_conn,
        queue: job_queue,
    };

    let app = Router::new()
        // Pages
        .route("/", get(handlers::index))
        .route("/jobs", post(handlers::create_job_form))
        .route("/jobs/{id}", get(handlers::show_job))
        .route("/partials/job-status/{id}", get(handlers::job_status_fragment))
        .route("/healthcheck", get(handlers::healthcheck))
        // JSON API
        .route("/api/v1/jobs", post(handlers::create_job))
        .route("/api/v1/jobs/{id}", get(handlers::get_job))
        // Static files
        .nest_service("/static", tower_http::services::ServeDir::new("static"))
        // Middleware
        .layer(TraceLayer::new_for_http())
        .layer(CorsLayer::permissive())
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(&cfg.listen_addr).await?;
    info!("listening on {}", cfg.listen_addr);
    axum::serve(listener, app).await?;
    Ok(())
}
