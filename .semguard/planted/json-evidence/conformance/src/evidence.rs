fn planted_raw(bytes: &[u8]) -> serde_json::Value { serde_json::from_slice(bytes).unwrap() } //~ json-evidence
fn planted_array(text: &str) -> Vec<serde_json::Value> { crate::reported::array(text).unwrap() }
