fn planted_edits(game: &mut impl Drawings, file: &Leaf) {
    let _ = file.bytes();
    let _ = game.writes_rooms(file, b"#1"); //~ builder-files
    let _ = game.writes_zone(file, b"#1"); //~ builder-files
}
