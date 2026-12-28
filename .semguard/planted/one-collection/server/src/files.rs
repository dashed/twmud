
fn out_of_turn(files: &mut Files, to: &FileName) {
    let _ = machine::install::collection::settle(&files.lib, to, false); //~ one-collection
    let _ = machine::install::collection::resume(&files.lib); //~ one-collection
    let _ = machine::install::collection::Receipt::for_player(&files.lib, to); //~ one-collection
    let _ = files.has_player_file(to);
}
