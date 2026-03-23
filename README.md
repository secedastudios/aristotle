# Aristotle

Professional screenplay breakdown service powered by local AI (Ollama + Qwen 3.5) with GraphRAG-enhanced continuity via SurrealDB.

## Features

- **Multi-format parsing**: PDF, Fountain, Final Draft XML (.fdx), Fade In (.fadein/.fdr)
- **GraphRAG**: Scene chunking, vector embeddings, entity graph for continuity-aware analysis
- **Local LLM**: Ollama with Qwen 3.5 (configurable model)
- **Structured output**: JSON breakdown + Markdown report
- **Async job queue**: Semaphore-limited concurrent inference

## Prerequisites

- [Rust](https://rustup.rs/) 1.85+
- [SurrealDB](https://surrealdb.com/)
- [Ollama](https://ollama.ai/)

## Quick Start

```bash
# Pull models, copy .env, and build
make setup

# Start SurrealDB (in a separate terminal)
make db          # file-backed storage
make db-mem      # or in-memory for testing

# Run the server
make dev         # debug logging
make run         # release build
```

Open http://localhost:3000 for the web UI.

## Makefile Commands

### Setup

| Command | Description |
|---------|-------------|
| `make setup` | Pull Ollama models, copy `.env`, build the project |
| `make pull` | Pull required Ollama models (`qwen3.5:27b`, `nomic-embed-text`) |

### Build

| Command | Description |
|---------|-------------|
| `make build` | Build release binary |
| `make check` | Type-check without building |
| `make clean` | Remove build artifacts |

### Run

| Command | Description |
|---------|-------------|
| `make run` | Run release build |
| `make dev` | Run with debug logging (`RUST_LOG=aristotle=debug`) |

### SurrealDB

| Command | Description |
|---------|-------------|
| `make db` | Start SurrealDB with file-backed storage |
| `make db-mem` | Start SurrealDB in-memory |
| `make db-stop` | Stop SurrealDB |
| `make db-schema` | Import schema from `schema.surql` |

### Docker

| Command | Description |
|---------|-------------|
| `make docker` | Start full stack (SurrealDB + Ollama + Aristotle) |
| `make docker-down` | Stop all containers |
| `make docker-logs` | Tail Aristotle container logs |

### Testing

| Command | Description |
|---------|-------------|
| `make test-upload FILE=script.fountain` | Submit a screenplay file |
| `make test-status ID=<job_id>` | Check job status and results |

## API

### Submit a job

```bash
curl -X POST http://localhost:3000/api/v1/jobs \
  -F "file=@screenplay.fountain"
```

Response:
```json
{"job_id": "abc123"}
```

### Check status

```bash
curl http://localhost:3000/api/v1/jobs/abc123
```

Response:
```json
{
  "job_id": "abc123",
  "status": "done",
  "result_json": { ... },
  "result_markdown": "# Breakdown\n..."
}
```

## Configuration

See `.env.example` for all options.

| Variable | Default | Description |
|----------|---------|-------------|
| `OLLAMA_MODEL` | `qwen3.5:27b` | LLM model for breakdown |
| `OLLAMA_EMBED_MODEL` | `nomic-embed-text` | Embedding model |
| `OLLAMA_NUM_CTX` | `65536` | Context window size |
| `MAX_CONCURRENT` | `2` | Max parallel LLM jobs |
| `EMBED_DIMENSION` | `768` | Embedding vector dimension |

## Architecture

```
POST /api/v1/jobs → parse file → chunk scenes → embed (Ollama)
  → store vectors + graph (SurrealDB) → retrieve RAG context
  → LLM breakdown (Qwen via Ollama) → store results → GET /api/v1/jobs/:id
```

Built for [slatehub.com](https://slatehub.com).
