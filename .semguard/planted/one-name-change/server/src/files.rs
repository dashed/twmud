
fn out_of_turn(
    files: &Files, old: &FileName, new: &FileName,
    who: game::world::live::CharacterId,
    world: &mut game::world::live::World,
    sessions: &mut game::session::Sessions,
) {
    let _ = world.rename_player(who, b"Ann", sessions, |_, _| Ok::<_, game::session::NotRenamed<()>>(())); //~ one-name-change
    let _ = machine::install::rename::change(&files.lib, old, new); //~ one-name-change
    let _ = machine::install::rename::resume(&files.lib); //~ one-name-change
    let _ = world.name_of(who);
}
