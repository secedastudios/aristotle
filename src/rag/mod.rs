pub mod chunks;
pub mod embeddings;
pub mod graph;

use crate::db::{self, Db};
use crate::llm::LlmClient;
use crate::models::ParsedScene;

/// Run the full RAG pipeline for a job: chunk → embed → store → build graph.
pub async fn index_scenes(
    db_conn: &Db,
    llm: &LlmClient,
    job_id: &str,
    scenes: &[ParsedScene],
) -> Result<(), String> {
    // 1. Create overlapping chunks
    let text_chunks = chunks::create_chunks(scenes);

    // 2. Embed and store each chunk
    for chunk in &text_chunks {
        // Truncate to ~6000 chars to stay within nomic-embed-text's 8192 token limit
        let embed_text: String = chunk.text.chars().take(6000).collect();
        let embedding = llm
            .embed(&embed_text)
            .await
            .map_err(|e| format!("embedding error on scenes {:?}: {e}", chunk.scene_numbers))?;

        let db_chunk = crate::models::Chunk {
            id: None,
            job_id: job_id.to_string(),
            scene_numbers: chunk.scene_numbers.clone(),
            text: chunk.text.clone(),
            embedding,
        };

        db::store_chunk(db_conn, db_chunk)
            .await
            .map_err(|e| format!("chunk store error: {e}"))?;
    }

    // 3. Extract entities and build graph
    graph::build_graph(db_conn, job_id, scenes)
        .await
        .map_err(|e| format!("graph build error: {e}"))?;

    Ok(())
}

/// Retrieve context for a scene: similar chunks + graph entities.
#[allow(dead_code)]
pub async fn retrieve_context(
    db_conn: &Db,
    llm: &LlmClient,
    job_id: &str,
    scene: &ParsedScene,
    prev_scenes: &[ParsedScene],
) -> Result<String, String> {
    // Embed the current scene for similarity search (truncate for embed model limit)
    let scene_text = format!("{}\n{}", scene.heading, scene.body);
    let embed_text: String = scene_text.chars().take(6000).collect();
    let query_vec = llm
        .embed(&embed_text)
        .await
        .map_err(|e| format!("embed error: {e}"))?;

    // Retrieve similar chunks
    let similar = db::vector_search(db_conn, query_vec, job_id.to_string(), 5)
        .await
        .map_err(|e| format!("vector search error: {e}"))?;

    // Get graph entities
    let entities = db::get_entities_for_job(db_conn, job_id.to_string())
        .await
        .map_err(|e| format!("entity fetch error: {e}"))?;

    // Build context string
    let mut context = String::new();

    // Previous scene summaries (last 2)
    if !prev_scenes.is_empty() {
        context.push_str("=== PREVIOUS SCENES ===\n");
        for ps in prev_scenes.iter().rev().take(2).rev() {
            context.push_str(&format!("Scene {}: {}\n", ps.scene_number, ps.heading));
            // Truncate body to first 500 chars
            let body_preview: String = ps.body.chars().take(500).collect();
            context.push_str(&body_preview);
            context.push_str("\n\n");
        }
    }

    // Similar chunks
    if !similar.is_empty() {
        context.push_str("=== SIMILAR/RELATED PASSAGES ===\n");
        for chunk in &similar {
            context.push_str(&chunk.text);
            context.push_str("\n---\n");
        }
    }

    // Entity graph
    if !entities.is_empty() {
        context.push_str("=== KNOWN ENTITIES ===\n");
        for ent in &entities {
            if let (Some(kind), Some(name)) = (ent.get("kind"), ent.get("name")) {
                context.push_str(&format!("- {}: {}\n", kind, name));
            }
        }
    }

    Ok(context)
}
