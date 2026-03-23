mod fadein;
mod fdx;
mod fountain;
mod pdf;

use crate::models::{ParsedScript, ParsedScene, ScriptMetadata};
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ParseError {
    #[error("unsupported file format: {0}")]
    UnsupportedFormat(String),
    #[error("parse error: {0}")]
    Parse(String),
}

/// Auto-detect format by extension and parse.
pub fn parse_screenplay(filename: &str, data: &[u8]) -> Result<ParsedScript, ParseError> {
    let ext = Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    match ext.as_str() {
        "pdf" => pdf::parse(data),
        "fountain" => fountain::parse(data),
        "fdx" => fdx::parse(data),
        "fadein" | "fdr" => fadein::parse(data),
        other => Err(ParseError::UnsupportedFormat(other.to_string())),
    }
}

/// Extract metadata heuristically from the first block of text.
pub fn extract_metadata(text: &str) -> ScriptMetadata {
    let lines: Vec<&str> = text.lines().take(40).collect();
    let top_block = lines.join("\n");

    let mut meta = ScriptMetadata::default();

    // Title is usually the first centered, non-empty, uppercase-ish line
    for line in &lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if meta.title.is_none() && trimmed.len() > 1 {
            meta.title = Some(trimmed.to_string());
            break;
        }
    }

    // Look for common patterns
    let re_written_by =
        regex::Regex::new(r"(?i)(written by|screenplay by|story by|teleplay by)\s*").unwrap();
    let re_draft = regex::Regex::new(r"(?i)(draft|revision|rev\.?)").unwrap();

    for (i, line) in lines.iter().enumerate() {
        let trimmed = line.trim();

        if let Some(caps) = re_written_by.find(trimmed) {
            meta.credit_line = Some(caps.as_str().trim().to_string());
            // Writer name is typically the next non-empty line
            if let Some(next) = lines.get(i + 1) {
                let name = next.trim();
                if !name.is_empty() {
                    meta.writers.push(name.to_string());
                }
            }
        }

        if re_draft.is_match(trimmed) {
            meta.draft_date = Some(trimmed.to_string());
        }

        // Contact info: look for email-like or phone-like patterns
        if trimmed.contains('@') || regex::Regex::new(r"\d{3}[.\-]\d{3}").unwrap().is_match(trimmed)
        {
            if meta.contact_info.is_none() {
                meta.contact_info = Some(trimmed.to_string());
            }
        }
    }

    // Subtitle / quote: if line 2 or 3 looks like a quote (starts with ")
    for line in lines.iter().skip(1).take(3) {
        let trimmed = line.trim();
        if trimmed.starts_with('"') || trimmed.starts_with('\u{201C}') {
            meta.subtitle_or_quote = Some(trimmed.to_string());
            break;
        }
    }

    // Check for WGA or other notes
    if let Some(pos) = top_block.to_lowercase().find("wga") {
        let snippet = &top_block[pos..];
        if let Some(end) = snippet.find('\n') {
            meta.other_notes = Some(snippet[..end].trim().to_string());
        } else {
            meta.other_notes = Some(snippet.trim().to_string());
        }
    }

    meta
}

/// Split raw text into scenes based on scene headings.
pub fn split_into_scenes(text: &str) -> Vec<ParsedScene> {
    let heading_re =
        regex::Regex::new(r"(?m)^[ \t]*(INT\.|EXT\.|INT/EXT\.|I/E\.)[^\n]+").unwrap();

    let mut scenes = Vec::new();
    let matches: Vec<_> = heading_re.find_iter(text).collect();

    for (i, m) in matches.iter().enumerate() {
        let heading = m.as_str().trim().to_string();
        let start = m.end();
        let end = matches.get(i + 1).map(|n| n.start()).unwrap_or(text.len());
        let body = text[start..end].trim().to_string();

        scenes.push(ParsedScene {
            scene_number: i + 1,
            heading,
            body,
            page_hint: None,
        });
    }

    scenes
}
