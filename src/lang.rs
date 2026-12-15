use serde_json::{json, Map, Value};
use std::path::Path;

pub const LANGUAGES: [(&str, &str, &str); 8] = [
    ("en", "English", "English"), ("da", "Danish", "Dansk"), ("de", "German", "Deutsch"), ("is", "Icelandic", "Íslenska"),
    ("ja", "Japanese", "日本語"), ("ko", "Korean", "한국어"), ("ru", "Russian", "Русский"), ("sv", "Swedish", "Svenska"),
];

pub const TEMPLATE: &str = include_str!("../web/lang/template.json");

fn built_in(code: &str) -> &'static str {
    match code {
        "da" => include_str!("../web/lang/da.json"), "de" => include_str!("../web/lang/de.json"), "is" => include_str!("../web/lang/is.json"),
        "ja" => include_str!("../web/lang/ja.json"), "ko" => include_str!("../web/lang/ko.json"), "ru" => include_str!("../web/lang/ru.json"),
        "sv" => include_str!("../web/lang/sv.json"), _ => "{}",
    }
}

fn clean(code: &str) -> Option<&'static str> { LANGUAGES.iter().find(|l| l.0 == code).map(|l| l.0) }

pub fn strings(code: &str, data_dir: &Path) -> Map<String, Value> {
    let Some(code) = clean(code) else { return Map::new() };
    let mut out: Map<String, Value> = serde_json::from_str(built_in(code)).unwrap_or_default();
    if let Ok(text) = std::fs::read_to_string(data_dir.join("lang").join(format!("{code}.json"))) {
        if let Ok(Value::Object(extra)) = serde_json::from_str::<Value>(&text) { for (k, v) in extra { out.insert(k, v); } }
    }
    out.retain(|k, v| v.as_str().is_some_and(|s| !s.trim().is_empty()) && !k.is_empty());
    out
}

pub fn list(data_dir: &Path) -> Value {
    let total = serde_json::from_str::<Map<String, Value>>(TEMPLATE).map_or(0, |m| m.len());
    json!({"total": total, "folder": data_dir.join("lang").display().to_string(), "languages": LANGUAGES.iter().map(|(c, n, native)| json!({"code": c, "name": n, "native": native,
        "done": if *c == "en" { total } else { strings(c, data_dir).len() }})).collect::<Vec<_>>()})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn files_beside_the_database_add_to_the_built_in_strings() {
        let dir = std::env::temp_dir().join(format!("tessera-lang-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("lang")).unwrap();
        std::fs::write(dir.join("lang/de.json"), r#"{"Home":"Start","Empty":"","Bad":3}"#).unwrap();
        let s = strings("de", &dir);
        assert_eq!(s.get("Home").and_then(Value::as_str), Some("Start"));
        assert_eq!(s.get("Empty"), None);
        assert_eq!(s.get("Bad"), None);
        assert!(s.len() > 1000, "the bundled German strings are included");
        assert!(strings("../etc/passwd", &dir).is_empty());
        assert!(list(&dir)["languages"][2]["done"].as_u64().unwrap() > 1000);
        let _ = std::fs::remove_dir_all(dir);
    }
}
