//! Entity extraction from screenplay text.
//!
//! Scans scene headings and body text with regex to pull out characters,
//! locations, and props. These get stored in SurrealDB's `entities` table
//! and show up in RAG context so the LLM knows who/what has appeared before.
//!
//! Character detection: all-caps words indented 10+ spaces (screenplay
//! convention for dialogue headers). We filter out common false positives
//! like "CUT TO", "FADE IN", etc.
//!
//! Location detection: the part of a scene heading between INT./EXT. and
//! the first dash.
//!
//! Prop detection: capitalized nouns after action verbs like "picks up",
//! "grabs", "holds". This is imperfect but catches the obvious ones.

use crate::db::{self, Db};
use crate::models::ParsedScene;
use regex::Regex;
use std::collections::HashSet;

/// All-caps words that look like character names but aren't. Screenplay
/// directions, transitions, and technical slugs that appear in the same
/// indentation zone as character names.
const NON_CHARACTERS: &[&str] = &[
    "CONTINUED",
    "CUT TO",
    "FADE IN",
    "FADE OUT",
    "DISSOLVE",
    "SMASH CUT",
    "MATCH CUT",
    "INTERCUT",
    "FLASHBACK",
    "END",
    "THE END",
    "TITLE",
    "SUPER",
    "CHYRON",
    "MONTAGE",
    "SERIES OF SHOTS",
    "BACK TO",
    "ANGLE ON",
    "CLOSE ON",
    "WIDE ON",
    "POV",
    "INSERT",
    "PRELAP",
    "MORE",
    "CONT",
    "CONT'D",
    "V.O.",
    "O.S.",
    "O.C.",
];

/// Walk through all scenes, extract entities, and write them to SurrealDB.
/// Uses HashSets to deduplicate so each character/location is stored once.
pub async fn build_graph(
    db_conn: &Db,
    job_id: &str,
    scenes: &[ParsedScene],
) -> Result<(), surrealdb::Error> {
    let mut known_characters = HashSet::new();
    let mut known_locations = HashSet::new();

    let char_re = Regex::new(r"(?m)^[ \t]{10,}([A-Z][A-Z .'-]{1,30})[ \t]*(?:\(.*\))?$").unwrap();
    let loc_re = Regex::new(r"(?:INT\.|EXT\.|INT/EXT\.|I/E\.)\s*(.+?)\s*[-–—]").unwrap();
    let prop_re = Regex::new(r"(?i)\b(picks up|grabs|holds|carries|puts down|pulls out|hands over|sets down)\s+(?:a |an |the )?([A-Z][a-z]+(?:\s[A-Z][a-z]+)*)").unwrap();

    for scene in scenes {
        if let Some(caps) = loc_re.captures(&scene.heading) {
            let loc = caps[1].trim().to_string();
            if known_locations.insert(loc.clone()) {
                db::store_entity(db_conn, job_id, "location", &loc).await?;
            }
        }

        let new_chars: Vec<String> = char_re
            .captures_iter(&scene.body)
            .map(|caps| caps[1].trim().to_string())
            .filter(|name| is_likely_character(name))
            .filter(|name| known_characters.insert(name.clone()))
            .collect();

        for name in &new_chars {
            db::store_entity(db_conn, job_id, "character", name).await?;
        }

        for caps in prop_re.captures_iter(&scene.body) {
            db::store_entity(db_conn, job_id, "prop", &caps[2]).await?;
        }
    }

    Ok(())
}

/// Filter out non-character all-caps words. A name must be at least 2
/// characters, contain only letters/spaces/apostrophes/hyphens/periods,
/// and not appear in the `NON_CHARACTERS` list.
fn is_likely_character(name: &str) -> bool {
    name.len() >= 2
        && !NON_CHARACTERS.iter().any(|s| name.eq_ignore_ascii_case(s))
        && name
            .chars()
            .all(|c| c.is_alphabetic() || matches!(c, ' ' | '\'' | '-' | '.'))
}
