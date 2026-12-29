//! One value in an evidence file. The last occurrence of a member must not hide an
//! earlier, different account of the same proof, request, outcome or driver result.

use serde_json::Value;

pub(crate) fn array(text: &str) -> Result<Vec<Value>, String> {
    match value(text)? {
        Value::Array(values) => Ok(values),
        _ => Err("expected a JSON array".into()),
    }
}

pub(crate) fn value(text: &str) -> Result<Value, String> {
    let value = serde_json::from_str(text).map_err(|why| why.to_string())?;
    if fields(text) != kept(&value) {
        return Err("repeated JSON field".into());
    }
    Ok(value)
}

// In a syntactically valid JSON value every colon outside a string introduces
// one member. A repeated key, even escaped or nested, loses a member in the
// decoded map. Only count these after serde_json has validated the input.
fn fields(text: &str) -> usize {
    let mut quoted = false;
    let mut bytes = text.bytes();
    let mut count = 0;
    while let Some(c) = bytes.next() {
        match c {
            b'"' => quoted = !quoted,
            b'\\' => {
                let _ = bytes.next();
            }
            b':' if !quoted => count += 1,
            _ => {}
        }
    }
    count
}

fn kept(value: &Value) -> usize {
    match value {
        Value::Object(map) => map.len() + map.values().map(kept).sum::<usize>(),
        Value::Array(values) => values.iter().map(kept).sum(),
        _ => 0,
    }
}
