pub fn planted_file() -> bool { std::fs::write("x", "y").is_ok() } //~ files-in-one-place
