pub fn planted_line() -> bool { OpenOptions::new().append(true).open("x").is_ok() } //~ files-that-grow
pub fn planted_options() -> bool { File::options().append(true).open("x").is_ok() } //~ files-that-grow
pub fn planted_reader() -> bool { File::open("x").is_ok() }
