use crate::models::ParsedScript;
use crate::parser::{extract_metadata, split_into_scenes, ParseError};

pub fn parse(data: &[u8]) -> Result<ParsedScript, ParseError> {
    let text = String::from_utf8_lossy(data).to_string();

    // Fountain title page: key-value pairs at the top before the first blank line pair
    let mut metadata = extract_metadata(&text);

    // Fountain-specific title page parsing: "Key: Value" lines before first double newline
    if let Some(title_block_end) = text.find("\n\n") {
        let title_block = &text[..title_block_end];
        for line in title_block.lines() {
            if let Some((key, value)) = line.split_once(':') {
                let key = key.trim().to_lowercase();
                let value = value.trim().to_string();
                match key.as_str() {
                    "title" => metadata.title = Some(value),
                    "author" | "authors" => {
                        metadata.writers = value
                            .split(|c| c == ',' || c == '&')
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect();
                    }
                    "credit" => metadata.credit_line = Some(value),
                    "draft date" | "draft_date" => metadata.draft_date = Some(value),
                    "contact" => metadata.contact_info = Some(value),
                    "source" | "notes" => metadata.other_notes = Some(value),
                    _ => {}
                }
            }
        }
    }

    let scenes = split_into_scenes(&text);

    Ok(ParsedScript {
        metadata,
        scenes,
        raw_text: text,
    })
}
