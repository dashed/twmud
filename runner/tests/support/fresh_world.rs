//! Only the files the game reads for its world and texts. Every character is made by the test.

use std::fs;
use std::path::Path;

pub(crate) fn create(lib: &Path) {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("lib");
    fs::create_dir_all(lib.parent().unwrap()).unwrap();
    fs::create_dir(lib).unwrap();
    for name in ::server::files::Files::of(&source).names().unwrap() {
        let from = source.join(&name);
        assert!(fs::symlink_metadata(&from).unwrap().is_file());
        let to = lib.join(name);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::copy(from, to).unwrap();
    }
    fs::create_dir(lib.join("greeting")).unwrap();
    fs::write(lib.join("greeting/1"), b"Welcome.\n").unwrap();
    players(lib);
}

pub(crate) fn players(lib: &Path) {
    // Find lists everyone in this file. Only characters created in the test belong here.
    fs::write(lib.join("trackchar.list"), b"$\n").unwrap();
    for dir in ["players.d", "gods.d"] {
        for letter in 'a'..='z' {
            fs::create_dir_all(lib.join(dir).join(letter.to_string())).unwrap();
        }
    }
}
