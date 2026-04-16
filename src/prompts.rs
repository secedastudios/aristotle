//! System prompts loaded at compile time from text files.
//!
//! Using `include_str!` bakes these into the binary so there are no runtime
//! file reads to worry about. Edit the files in `prompts/` and rebuild.

/// Tells the LLM how to analyze a single scene and what JSON to return.
/// See `prompts/breakdown-system-prompt.txt`.
pub const BREAKDOWN_SYSTEM_PROMPT: &str = include_str!("../prompts/breakdown-system-prompt.txt");

/// Tells the LLM how to extract title-page metadata (title, writers, draft
/// date, etc.) from the first couple pages. See `prompts/metadata-system-prompt.txt`.
pub const METADATA_SYSTEM_PROMPT: &str = include_str!("../prompts/metadata-system-prompt.txt");
