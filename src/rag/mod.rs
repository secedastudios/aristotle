//! Retrieval-Augmented Generation (RAG) layer.
//!
//! The idea: before asking the LLM to break down scene 47, give it context
//! about what happened in earlier scenes. Without this, the LLM analyzes
//! each scene in isolation and misses continuity (a character introduced on
//! page 5, a prop that reappears on page 90).
//!
//! Two phases:
//!
//! **Indexing** ([`index_scenes`]): runs once after parsing.
//! - Chunks the script into single scenes + overlapping pairs
//! - Embeds each chunk via Ollama (nomic-embed-text)
//! - Stores chunks + vectors in SurrealDB (HNSW index for fast search)
//! - Scans for characters, locations, and props to build an entity graph
//!
//! **Retrieval** ([`retrieve_context`]): runs before each scene's LLM call.
//! - Embeds the current scene, finds the 3 most similar chunks
//! - Fetches the last 3 completed scene breakdowns
//! - Fetches the full entity graph
//! - Assembles all of this into a text block that goes into the LLM prompt

pub mod chunks;
pub mod embeddings;
pub mod graph;

use crate::db::{self, Db};
use crate::llm::LlmClient;
use crate::models::ParsedScene;

const EMBED_TRUNCATE: usize = 6000;

/// Index all scenes for RAG: create text chunks, embed them, store vectors,
/// and build the entity graph. Call once per job, after parsing.
pub async fn index_scenes(
    db_conn: &Db,
    llm: &LlmClient,
    job_id: &str,
    scenes: &[ParsedScene],
) -> Result<(), String> {
    let text_chunks = chunks::create_chunks(scenes);

    for chunk in &text_chunks {
        let embed_text: String = chunk.text.chars().take(EMBED_TRUNCATE).collect();
        let embedding = llm
            .embed(&embed_text)
            .await
            .map_err(|e| format!("embedding error on scenes {:?}: {e}", chunk.scene_numbers))?;

        db::store_chunk(
            db_conn,
            crate::models::Chunk {
                id: None,
                job_id: job_id.to_string(),
                scene_numbers: chunk.scene_numbers.clone(),
                text: chunk.text.clone(),
                embedding,
            },
        )
        .await
        .map_err(|e| format!("chunk store error: {e}"))?;
    }

    graph::build_graph(db_conn, job_id, scenes)
        .await
        .map_err(|e| format!("graph build error: {e}"))
}

/// Build a context string for a single scene by pulling from three sources:
/// recent breakdowns (structured continuity), similar text chunks (semantic
/// overlap), and the entity graph (all known characters, locations, props).
/// This gets prepended to the scene prompt before calling the LLM.
pub async fn retrieve_context(
    db_conn: &Db,
    llm: &LlmClient,
    job_id: &str,
    scene: &ParsedScene,
) -> Result<String, String> {
    let scene_text = format!("{}\n{}", scene.heading, scene.body);
    let embed_text: String = scene_text.chars().take(EMBED_TRUNCATE).collect();
    let query_vec = llm
        .embed(&embed_text)
        .await
        .map_err(|e| format!("embed error: {e}"))?;

    let (similar, recent_breakdowns, entities) = (
        db::vector_search(db_conn, query_vec, job_id.to_string(), 3)
            .await
            .map_err(|e| format!("vector search error: {e}"))?,
        db::get_recent_scene_breakdowns(db_conn, job_id, 3)
            .await
            .map_err(|e| format!("breakdown fetch error: {e}"))?,
        db::get_entities_for_job(db_conn, job_id.to_string())
            .await
            .map_err(|e| format!("entity fetch error: {e}"))?,
    );

    let mut context = String::new();

    if !recent_breakdowns.is_empty() {
        context.push_str("=== PREVIOUS SCENE BREAKDOWNS ===\n");
        recent_breakdowns.iter().for_each(|bd| {
            context.push_str(&format!(
                "Scene {}: {} | Location: {} | Time: {} | Cast: {}\n",
                bd.scene_number,
                bd.scene_heading,
                bd.location,
                bd.time_of_day,
                bd.cast.join(", ")
            ));
            if !bd.props.is_empty() {
                context.push_str(&format!("  Props: {}\n", bd.props.join(", ")));
            }
        });
        context.push('\n');
    }

    if !similar.is_empty() {
        context.push_str("=== SIMILAR/RELATED PASSAGES ===\n");
        similar.iter().for_each(|chunk| {
            let preview: String = chunk.text.chars().take(500).collect();
            context.push_str(&preview);
            context.push_str("\n---\n");
        });
    }

    if !entities.is_empty() {
        context.push_str("=== KNOWN ENTITIES ===\n");
        entities
            .iter()
            .filter_map(|ent| {
                let kind = ent.get("kind")?;
                let name = ent.get("name")?;
                Some(format!("- {kind}: {name}\n"))
            })
            .for_each(|line| context.push_str(&line));
    }

    Ok(context)
}
