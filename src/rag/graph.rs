use crate::db::{self, Db};
use crate::models::ParsedScene;
use regex::Regex;
use std::collections::HashSet;

/// Extract characters, locations, and props from scenes and store as graph entities.
pub async fn build_graph(
    db_conn: &Db,
    job_id: &str,
    scenes: &[ParsedScene],
) -> Result<(), surrealdb::Error> {
    let mut known_characters = HashSet::new();
    let mut known_locations = HashSet::new();

    // Character name regex: all-caps words on their own line (screenplay convention)
    let char_re = Regex::new(r"(?m)^[ \t]{10,}([A-Z][A-Z .'-]{1,30})[ \t]*(?:\(.*\))?$").unwrap();

    // Location from scene heading
    let loc_re = Regex::new(r"(?:INT\.|EXT\.|INT/EXT\.|I/E\.)\s*(.+?)\s*[-–—]").unwrap();

    for scene in scenes {
        // Extract location from heading
        if let Some(caps) = loc_re.captures(&scene.heading) {
            let loc = caps[1].trim().to_string();
            if known_locations.insert(loc.clone()) {
                db::store_entity(db_conn, job_id, "location", &loc).await?;
            }
        }

        // Extract character names from body
        for caps in char_re.captures_iter(&scene.body) {
            let name = caps[1].trim().to_string();
            // Skip common non-character words
            if is_likely_character(&name) && known_characters.insert(name.clone()) {
                db::store_entity(db_conn, job_id, "character", &name).await?;
            }
        }

        // Extract props: look for capitalized words after common prop indicators
        let prop_re = Regex::new(r"(?i)\b(picks up|grabs|holds|carries|puts down|pulls out|hands over|sets down)\s+(?:a |an |the )?([A-Z][a-z]+(?:\s[A-Z][a-z]+)*)").unwrap();
        for caps in prop_re.captures_iter(&scene.body) {
            let prop = caps[2].to_string();
            db::store_entity(db_conn, job_id, "prop", &prop).await?;
        }
    }

    Ok(())
}

fn is_likely_character(name: &str) -> bool {
    let skip = [
        "CONTINUED", "CUT TO", "FADE IN", "FADE OUT", "DISSOLVE", "SMASH CUT",
        "MATCH CUT", "INTERCUT", "FLASHBACK", "END", "THE END", "TITLE",
        "SUPER", "CHYRON", "MONTAGE", "SERIES OF SHOTS", "BACK TO",
        "ANGLE ON", "CLOSE ON", "WIDE ON", "POV", "INSERT", "PRELAP",
        "MORE", "CONT", "CONT'D", "V.O.", "O.S.", "O.C.",
    ];
    let upper = name.to_uppercase();
    !skip.iter().any(|s| upper == *s)
        && name.len() >= 2
        && name.chars().all(|c| c.is_alphabetic() || c == ' ' || c == '\'' || c == '-' || c == '.')
}
