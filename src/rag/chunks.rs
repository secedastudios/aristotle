use crate::models::ParsedScene;

pub struct TextChunk {
    pub scene_numbers: Vec<usize>,
    pub text: String,
}

/// Create overlapping chunks from parsed scenes.
/// Each chunk covers 1–2 scenes with a 1-scene overlap.
pub fn create_chunks(scenes: &[ParsedScene]) -> Vec<TextChunk> {
    let mut chunks = Vec::new();

    if scenes.is_empty() {
        return chunks;
    }

    // Single-scene chunks
    for scene in scenes {
        chunks.push(TextChunk {
            scene_numbers: vec![scene.scene_number],
            text: format!("{}\n{}", scene.heading, scene.body),
        });
    }

    // Overlapping 2-scene chunks
    for pair in scenes.windows(2) {
        let text = format!(
            "{}\n{}\n\n{}\n{}",
            pair[0].heading, pair[0].body, pair[1].heading, pair[1].body
        );
        chunks.push(TextChunk {
            scene_numbers: vec![pair[0].scene_number, pair[1].scene_number],
            text,
        });
    }

    chunks
}
