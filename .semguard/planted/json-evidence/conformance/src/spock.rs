fn planted_silent(text: &str) -> serde_json::Value { serde_json::from_str(text).unwrap() } //~ json-evidence
fn planted_checked(text: &str) -> serde_json::Value { crate::reported::value(text).unwrap() }
