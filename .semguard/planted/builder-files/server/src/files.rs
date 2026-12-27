fn planted_builder(files: &Files, leaf: &Leaf) {
    let _ = leaf.bytes();
    let _ = files.write_rooms(leaf, b"#1"); //~ builder-files
    let _ = files.write_zone(leaf, b"#1"); //~ builder-files
}
