use crate::models::ParsedScript;
use crate::parser::{extract_metadata, split_into_scenes, ParseError};

pub fn parse(data: &[u8]) -> Result<ParsedScript, ParseError> {
    let text = pdf_extract::extract_text_from_mem(data)
        .map_err(|e| ParseError::Parse(format!("PDF extraction failed: {e}")))?;

    let metadata = extract_metadata(&text);
    let scenes = split_into_scenes(&text);

    Ok(ParsedScript {
        metadata,
        scenes,
        raw_text: text,
    })
}
