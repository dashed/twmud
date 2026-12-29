fn planted_reader(bytes: &[u8]) -> serde_json::Value { serde_json::from_reader(bytes).unwrap() } //~ json-evidence
