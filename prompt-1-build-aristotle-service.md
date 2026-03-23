You are an expert Rust backend engineer specializing in Axum, SurrealDB (latest stable version as of March 2026), local LLM integrations (Ollama), file parsing, async queuing, and production microservices.

Build a complete Rust microservice project named **aristotle**.

Goal: Accept screenplay files in multiple formats, extract text + title-page metadata, perform a professional script breakdown using a local Qwen model via Ollama, enhance accuracy with GraphRAG using SurrealDB, store original files and results in SurrealDB (using experimental file storage), and return breakdowns in structured JSON + readable Markdown.

Required features:

• File formats supported (auto-detect by extension):
  - .pdf (text-based, not scanned)
  - .fountain
  - .fdx (Final Draft XML)
  - .fadein / .fdr (Fade In – treat as Fountain-like or plain text)

• Extract title-page metadata (title, writers, draft date, contact info, subtitle/quote, credit line, etc.) from the first page(s)

• Normalize screenplay to internal scene structure

• Use Ollama[](http://localhost:11434) with configurable Qwen model (default: qwen3:32b or similar)

• Queue / limit concurrent LLM inference (semaphore, default max 2–4)

• Store in SurrealDB:
  - Original file in file bucket (enable experimental files)
  - Extracted text, chunks, embeddings, graph data (scenes ↔ characters ↔ locations ↔ props ↔ continuity)
  - Final breakdown JSON + Markdown

• GraphRAG layer:
  - Scene-level + overlapping chunking
  - Embed with Ollama (nomic-embed-text or qwen embedding model)
  - VECTOR index (HNSW, cosine)
  - Retrieve relevant chunks + graph-connected entities + prior scene context before final LLM call
  - Inject retrieved context into prompt

API (Axum):
• POST /api/v1/jobs          multipart form (file + optional model param) → returns job ID immediately
• GET  /api/v1/jobs/:id      job status + final result (JSON + Markdown)
• GET  /                     simple HTML upload form (minimal CSS), wait for job, output results

Also include:
• Async error handling + tracing
• .env config (OLLAMA_URL, SURREAL_URL, MAX_CONCURRENT, etc.)
• SurrealDB schema (tables, buckets, vector indexes, relations)
• Dockerfile + docker-compose (surrealdb + ollama)
• README with setup, curl example, run instructions

Keep directory structure reasonably flat (src/handlers, src/parser, src/rag, src/queue, src/models, src/prompts, etc.)

Hard-code the LLM system prompt via include_str! from a separate file:

// src/prompts.rs
pub const BREAKDOWN_SYSTEM_PROMPT: &str = include_str!("../prompts/breakdown-system-prompt.txt");

Generate the FULL project:
- Start with Cargo.toml (latest stable crate versions as of March 2026)
- Then every source file in its own code block with path as header/comment
- Then Dockerfile, docker-compose.yml, .env.example, README.md

Make it compile-ready, thoughtful, and easy to extend later for slatehub.com.
