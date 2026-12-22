//! FIXES.md lists every patch, and only patches that exist.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

#[test]
fn every_patch_is_in_the_list_of_fixes() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let patches: BTreeSet<String> = fs::read_dir(root.join("compat"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".patch"))
        .collect();
    let list = fs::read_to_string(root.join("FIXES.md")).unwrap();
    let listed: BTreeSet<String> = list
        .split("(compat/")
        .skip(1)
        .filter_map(|rest| rest.split(')').next())
        .filter(|name| name.ends_with(".patch"))
        .map(str::to_owned)
        .collect();
    let missing: Vec<_> = patches.difference(&listed).collect();
    let unknown: Vec<_> = listed.difference(&patches).collect();
    assert!(missing.is_empty(), "add these to FIXES.md: {missing:?}");
    assert!(
        unknown.is_empty(),
        "FIXES.md links to no such patch: {unknown:?}"
    );
}
