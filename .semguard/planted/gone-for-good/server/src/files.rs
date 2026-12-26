fn planted_removal(file: &Path) -> bool { fs::remove_file(file).is_ok() } //~ gone-for-good
fn planted_right_removal(file: &Path) -> bool { remove(file).is_ok() }
