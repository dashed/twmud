fn planted_removal(file: &Path) -> bool { fs::remove_file(file).is_ok() } //~ gone-for-good
fn planted_right_removal(file: &Path) -> bool { remove(file).is_ok() }
fn planted_rename(from: &Path, to: &Path) -> bool { fs::rename(from, to).is_ok() } //~ gone-for-good
fn planted_link(from: &Path, to: &Path) -> bool { fs::hard_link(from, to).is_ok() } //~ gone-for-good
