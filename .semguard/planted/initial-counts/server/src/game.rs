fn planted_count<P>(play: &mut Play<'_, P>, name: &Name, file: &FileName, bytes: &[u8]) {
    game::player::readings::count_at_start(play, name, file, bytes); //~ initial-counts
}
