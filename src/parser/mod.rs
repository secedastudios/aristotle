//! Screenplay file parsers. Supports PDF, Fountain, Final Draft (FDX),
//! and Fade In (.fadein/.fdr via the `osf` crate).
//!
//! Each format has its own submodule, but they all produce the same
//! [`ParsedScript`] struct. The public entry point is [`parse_screenplay`],
//! which auto-detects the format from the file extension.
//!
//! Shared helpers here:
//! - [`extract_metadata`] - regex heuristics for title-page info (used by
//!   formats that don't have structured metadata, like PDF)
//! - [`split_into_scenes`] - splits raw text at scene headings (INT./EXT.)

mod fadein;
mod fdx;
mod fountain;
mod pdf;

use crate::models::{ParsedScene, ParsedScript, ScriptMetadata};
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ParseError {
    #[error("unsupported file format: {0}")]
    UnsupportedFormat(String),
    #[error("parse error: {0}")]
    Parse(String),
}

/// Detect the screenplay format from the filename extension and parse.
/// Returns an error for unknown extensions. The detection is case-insensitive.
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

/// Best-effort metadata extraction from the first 40 lines of text.
/// Looks for title (first non-empty line), credit lines ("Written by"),
/// draft dates, contact info (email/phone patterns), quotes, and WGA numbers.
/// The LLM does a better job on a second pass, but this works as a fallback.
pub fn extract_metadata(text: &str) -> ScriptMetadata {
    let lines: Vec<&str> = text.lines().take(40).collect();
    let top_block = lines.join("\n");

    let title = lines
        .iter()
        .map(|l| l.trim())
        .find(|l| l.len() > 1)
        .map(|l| l.to_string());

    let mut meta = ScriptMetadata {
        title,
        ..Default::default()
    };

    let re_written_by =
        regex::Regex::new(r"(?i)(written by|screenplay by|story by|teleplay by)\s*").unwrap();
    let re_draft = regex::Regex::new(r"(?i)(draft|revision|rev\.?)").unwrap();
    let re_phone = regex::Regex::new(r"\d{3}[.\-]\d{3}").unwrap();

    for (i, line) in lines.iter().enumerate() {
        let trimmed = line.trim();

        if let Some(caps) = re_written_by.find(trimmed) {
            meta.credit_line = Some(caps.as_str().trim().to_string());
            if let Some(next) = lines.get(i + 1).map(|l| l.trim()) {
                if !next.is_empty() {
                    meta.writers.push(next.to_string());
                }
            }
        }

        if re_draft.is_match(trimmed) {
            meta.draft_date = Some(trimmed.to_string());
        }

        if meta.contact_info.is_none() && (trimmed.contains('@') || re_phone.is_match(trimmed)) {
            meta.contact_info = Some(trimmed.to_string());
        }
    }

    meta.subtitle_or_quote = lines
        .iter()
        .skip(1)
        .take(3)
        .map(|l| l.trim())
        .find(|l| l.starts_with('"') || l.starts_with('\u{201C}'))
        .map(|l| l.to_string());

    if let Some(pos) = top_block.to_lowercase().find("wga") {
        let snippet = &top_block[pos..];
        meta.other_notes = Some(
            snippet
                .find('\n')
                .map_or(snippet, |end| &snippet[..end])
                .trim()
                .to_string(),
        );
    }

    meta
}

/// Split raw screenplay text at scene headings (lines starting with
/// INT., EXT., INT/EXT., or I/E.). Everything between two headings
/// becomes one scene's body. Scene numbers are assigned sequentially.
pub fn split_into_scenes(text: &str) -> Vec<ParsedScene> {
    let heading_re = regex::Regex::new(r"(?m)^[ \t]*(INT\.|EXT\.|INT/EXT\.|I/E\.)[^\n]+").unwrap();

    let matches: Vec<_> = heading_re.find_iter(text).collect();

    matches
        .iter()
        .enumerate()
        .map(|(i, m)| ParsedScene {
            scene_number: i + 1,
            heading: m.as_str().trim().to_string(),
            body: {
                let end = matches.get(i + 1).map_or(text.len(), |n| n.start());
                text[m.end()..end].trim().to_string()
            },
            page_hint: None,
        })
        .collect()
}
