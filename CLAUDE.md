# Aristotle

Screenplay breakdown service powered by local AI (Ollama + Qwen) with GraphRAG via SurrealDB.

## Skills

Always apply the `rust-saas` and `html-purist` skills when writing or reviewing code.

## Stack

- **Language:** Rust (Axum + Tokio)
- **Database:** SurrealDB v2 (WebSocket, SCHEMAFULL tables)
- **Templates:** Askama (SSR)
- **Reactivity:** Datastar (SSE fragments, zero custom JS)
- **LLM:** Ollama (Qwen 3.5 for analysis, nomic-embed-text for embeddings)
- **CSS:** Semantic, CSS custom properties, no frameworks

## Conventions

- All HTML rendering via Askama templates in `templates/`
- External CSS only — no inline styles (`static/css/main.css`)
- Datastar `data-*` attributes for interactivity, no custom JavaScript files
- Parameterized SurrealQL queries only — never string interpolation
- `thiserror` for error types, `?` propagation, no `.unwrap()` in production
