//! Embedded player wiki pages served as `/wiki-data.js`.

use std::sync::OnceLock;

struct Page {
    id: &'static str,
    file: &'static str,
    title: &'static str,
    category: &'static str,
    markdown: &'static str,
}

macro_rules! page {
    ($id:literal, $file:literal, $title:literal, $category:literal) => {
        Page {
            id: $id,
            file: $file,
            title: $title,
            category: $category,
            markdown: include_str!(concat!("../../../docs/wiki/", $file)),
        }
    };
}

const WIKI_PAGES: &[Page] = &[
    page!("Home", "Home.md", "Home", "Start"),
    page!(
        "Getting-Started",
        "Getting-Started.md",
        "Getting Started",
        "Start"
    ),
    page!(
        "Web-Client-Manual",
        "Web-Client-Manual.md",
        "Web Client Manual",
        "Start"
    ),
    page!(
        "Command-Reference",
        "Command-Reference.md",
        "Command Reference",
        "Playing"
    ),
    page!(
        "Combat-and-Equipment",
        "Combat-and-Equipment.md",
        "Combat & Equipment",
        "Playing"
    ),
    page!(
        "Classes-and-Races",
        "Classes-and-Races.md",
        "Classes & Races",
        "Character"
    ),
    page!(
        "Spells-and-Skills",
        "Spells-and-Skills.md",
        "Spells & Skills",
        "Character"
    ),
    page!(
        "Guilds-and-Clans",
        "Guilds-and-Clans.md",
        "Guilds & Clans",
        "Character"
    ),
    page!(
        "World-and-Zones",
        "World-and-Zones.md",
        "World & Zones",
        "World"
    ),
    page!("Glossary", "Glossary.md", "Glossary", "Reference"),
    page!(
        "Builder-and-Gods-Manual",
        "Builder-and-Gods-Manual.md",
        "Builder & Gods Manual",
        "Reference"
    ),
];

/// `/wiki-data.js`: ES module exporting `WIKI_PAGES` with all embedded wiki articles.
pub(super) fn module_js() -> &'static str {
    static MODULE: OnceLock<String> = OnceLock::new();
    MODULE.get_or_init(|| {
        let pages: Vec<serde_json::Value> = WIKI_PAGES
            .iter()
            .map(|page| {
                serde_json::json!({
                    "id": page.id,
                    "file": page.file,
                    "title": page.title,
                    "category": page.category,
                    "markdown": page.markdown,
                })
            })
            .collect();
        match serde_json::to_string(&pages) {
            Ok(json) => {
                let safe = json
                    .replace("</", r"<\/")
                    .replace('\u{2028}', r"\u2028")
                    .replace('\u{2029}', r"\u2029");
                format!("export const WIKI_PAGES = {safe};\n")
            }
            Err(_) => "export const WIKI_PAGES = [];\n".to_owned(),
        }
    })
}
