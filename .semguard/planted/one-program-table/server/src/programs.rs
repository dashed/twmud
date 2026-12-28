
fn planted_programs(table: &game::program::Current, texts: &game::world::template::Programs) {
    let _ = game::program::Current::at_start(texts); //~ one-program-table
    let _ = table.snapshot();
}
