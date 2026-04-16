//! Text chunking for RAG indexing.
//!
//! Two kinds of chunks: one-scene chunks (each scene by itself) and
//! two-scene chunks (adjacent pairs with overlap). The overlap matters
//! because a lot of continuity information lives in the transition
//! between scenes, not inside a single one.

use crate::models::ParsedScene;

/// A chunk of screenplay text ready for embedding. Tracks which scene
/// numbers it covers so we can attribute search results back to scenes.
pub struct TextChunk {
    pub scene_numbers: Vec<usize>,
    pub text: String,
}

/// Create all chunks for a screenplay's scenes. For N scenes, produces
/// N single-scene chunks and N-1 overlapping pair chunks (2N-1 total).
pub fn create_chunks(scenes: &[ParsedScene]) -> Vec<TextChunk> {
    let singles = scenes.iter().map(|s| TextChunk {
        scene_numbers: vec![s.scene_number],
        text: format!("{}\n{}", s.heading, s.body),
    });

    let pairs = scenes.windows(2).map(|pair| TextChunk {
        scene_numbers: vec![pair[0].scene_number, pair[1].scene_number],
        text: format!(
            "{}\n{}\n\n{}\n{}",
            pair[0].heading, pair[0].body, pair[1].heading, pair[1].body
        ),
    });

    singles.chain(pairs).collect()
}
