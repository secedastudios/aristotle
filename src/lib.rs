//! Aristotle — screenplay breakdown library.
//!
//! Parse screenplays (PDF, Fountain, FDX, Fade In), run each scene through
//! an LLM for production breakdown, and get structured JSON + markdown output.
//!
//! This library contains the full processing pipeline without any web server
//! dependencies. Use it to embed screenplay breakdowns into your own application.
//!
//! # Quick start
//!
//! ```rust,no_run
//! use aristotle::{Config, Db, LlmClient, JobQueue};
//!
//! # async fn run() -> Result<(), Box<dyn std::error::Error>> {
//! let cfg = Config::from_env();
//! let db = aristotle::db::connect(&cfg).await?;
//! let llm = LlmClient::new(&cfg);
//! let queue = JobQueue::new(db.clone(), llm, cfg.max_concurrent);
//!
//! // Create a job and submit it for processing
//! let job = aristotle::models::Job {
//!     id: None,
//!     status: aristotle::models::JobStatus::Queued,
//!     filename: "script.fountain".into(),
//!     model: String::new(),
//!     error: None,
//!     result_json: None,
//!     result_markdown: None,
//!     scenes_total: None,
//!     scenes_completed: None,
//!     created_at: chrono::Utc::now().to_rfc3339(),
//!     updated_at: chrono::Utc::now().to_rfc3339(),
//! };
//! let job_id = aristotle::db::create_job(&db, job).await?;
//! queue.submit(job_id, "script.fountain".into(), file_bytes);
//! # Ok(())
//! # }
//! ```
//!
//! Or parse a screenplay directly without the job queue:
//!
//! ```rust,no_run
//! let parsed = aristotle::parser::parse_screenplay("script.fountain", &bytes)?;
//! println!("Found {} scenes", parsed.scenes.len());
//! ```

pub mod config;
pub mod db;
pub mod llm;
pub mod models;
pub mod parser;
pub mod prompts;
pub mod queue;
pub mod rag;

pub use config::{Config, LlmProvider};
pub use db::Db;
pub use llm::LlmClient;
pub use queue::JobQueue;
