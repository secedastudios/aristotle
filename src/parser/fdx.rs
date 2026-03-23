use crate::models::{ParsedScript, ScriptMetadata};
use crate::parser::{split_into_scenes, ParseError};
use quick_xml::events::Event;
use quick_xml::reader::Reader;

pub fn parse(data: &[u8]) -> Result<ParsedScript, ParseError> {
    let xml_str = String::from_utf8_lossy(data);
    let mut reader = Reader::from_str(&xml_str);

    let mut metadata = ScriptMetadata::default();
    let mut full_text = String::new();
    let mut current_type = String::new();
    let mut in_text = false;
    let mut title_page_values: Vec<(String, String)> = Vec::new();
    let mut in_title_page = false;
    let mut current_tp_key = String::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                match name.as_str() {
                    "Paragraph" => {
                        for attr in e.attributes().flatten() {
                            if attr.key.as_ref() == b"Type" {
                                current_type =
                                    String::from_utf8_lossy(&attr.value).to_string();
                            }
                        }
                    }
                    "Text" => in_text = true,
                    "TitlePage" => in_title_page = true,
                    "Content" if in_title_page => {
                        for attr in e.attributes().flatten() {
                            if attr.key.as_ref() == b"Type" {
                                current_tp_key =
                                    String::from_utf8_lossy(&attr.value).to_string();
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(e)) => {
                if in_text {
                    let txt = e.unescape().unwrap_or_default().to_string();
                    if in_title_page && !current_tp_key.is_empty() {
                        title_page_values.push((current_tp_key.clone(), txt.clone()));
                    }

                    // Format based on paragraph type
                    match current_type.as_str() {
                        "Scene Heading" => {
                            full_text.push('\n');
                            full_text.push_str(&txt);
                            full_text.push('\n');
                        }
                        "Character" => {
                            full_text.push('\n');
                            full_text.push_str("                    ");
                            full_text.push_str(&txt);
                            full_text.push('\n');
                        }
                        "Parenthetical" => {
                            full_text.push_str("               ");
                            full_text.push_str(&txt);
                            full_text.push('\n');
                        }
                        "Dialogue" => {
                            full_text.push_str("          ");
                            full_text.push_str(&txt);
                            full_text.push('\n');
                        }
                        _ => {
                            full_text.push_str(&txt);
                            full_text.push('\n');
                        }
                    }
                }
            }
            Ok(Event::End(e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                match name.as_str() {
                    "Text" => in_text = false,
                    "TitlePage" => in_title_page = false,
                    "Content" => current_tp_key.clear(),
                    "Paragraph" => current_type.clear(),
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(ParseError::Parse(format!("XML parse error: {e}"))),
            _ => {}
        }
    }

    // Process title page values
    for (key, value) in &title_page_values {
        match key.to_lowercase().as_str() {
            "title" => metadata.title = Some(value.clone()),
            "written by" | "screenplay by" | "author" => {
                metadata.credit_line = Some(key.clone());
                metadata.writers.push(value.clone());
            }
            "draft date" => metadata.draft_date = Some(value.clone()),
            "contact" => metadata.contact_info = Some(value.clone()),
            _ => {}
        }
    }

    let scenes = split_into_scenes(&full_text);

    Ok(ParsedScript {
        metadata,
        scenes,
        raw_text: full_text,
    })
}
