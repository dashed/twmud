fn planted_asked() -> Option<std::ffi::OsString> { std::env::var_os("PLANTED") } //~ asked-in-one-place
// Something else of the surroundings.
fn planted_folder() -> std::path::PathBuf { std::env::temp_dir() }
