use crate::models::{ParsedScene, ParsedScript, ScriptMetadata};
use crate::parser::ParseError;

/// Parse a Fade In .fadein file using the OSF crate.
/// Falls back to plain text parsing if it's not a valid OSF/ZIP file.
pub fn parse(data: &[u8]) -> Result<ParsedScript, ParseError> {
    match osf::parse(data) {
        Ok(doc) => Ok(osf_to_parsed_script(doc)),
        Err(_) => {
            // Fallback: treat as plain text (exported files)
            let text = String::from_utf8_lossy(data).to_string();
            let metadata = crate::parser::extract_metadata(&text);
            let scenes = crate::parser::split_into_scenes(&text);
            Ok(ParsedScript {
                metadata,
                scenes,
                raw_text: text,
            })
        }
    }
}

/// Convert an OSF document into our internal ParsedScript format.
fn osf_to_parsed_script(doc: osf::OsfDocument) -> ParsedScript {
    let metadata = ScriptMetadata {
        title: doc.title_page.title,
        writers: doc.title_page.authors,
        draft_date: doc.title_page.draft,
        contact_info: doc.title_page.contact,
        credit_line: None,
        subtitle_or_quote: None,
        other_notes: doc.title_page.copyright,
    };

    let scenes = doc
        .scenes
        .into_iter()
        .map(|s| ParsedScene {
            scene_number: s.number,
            heading: s.heading,
            body: s.body,
            page_hint: s.page.map(|p| p.to_string()),
        })
        .collect();

    ParsedScript {
        metadata,
        scenes,
        raw_text: doc.raw_text,
    }
}
