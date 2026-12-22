//! Locating the twmud checkout, which holds the server source and the pristine game data.

use std::env;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

/// Whether `dir` is the top of a twmud checkout.
pub fn is_checkout(dir: &Path) -> bool {
    dir.join("src/Makefile").is_file() && dir.join("lib").is_dir()
}

/// The checkout containing the current directory, else the one this binary was built from.
pub fn root() -> Result<PathBuf> {
    if let Ok(cwd) = env::current_dir()
        && let Some(dir) = cwd.ancestors().find(|d| is_checkout(d))
    {
        return Ok(dir.to_path_buf());
    }
    match Path::new(env!("CARGO_MANIFEST_DIR")).parent() {
        Some(dir) if is_checkout(dir) => Ok(dir.to_path_buf()),
        _ => Err(Error::msg(
            "can't find the twmud checkout (a directory with src/Makefile and lib/); run tw from inside it",
        )),
    }
}

/// The default runtime directory: `run/` at the top of the checkout.
pub fn default_runtime_dir() -> Result<PathBuf> {
    Ok(root()?.join("run"))
}
