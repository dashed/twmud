
fn out_of_turn(
    files: &mut Files, who: CharacterId, old: &FileName, new: &FileName, now: UnixTime,
    world: &mut game::world::live::World, sessions: &mut game::session::Sessions,
) {
    let _ = machine::install::rename::change(&files.lib, old, new); //~ one-name-change
    let _ = machine::install::rename::move_copy(&files.lib, &files.lib); //~ one-name-change
    let _ = machine::install::rename::resume(&files.lib); //~ one-name-change
    let _ = files.move_name(who, old, new, false, now); //~ one-name-change
    files.name_result(&Ok(())); //~ one-name-change
    let _ = world.rename_player(who, b"Ann", sessions, |_, _| Ok::<_, NotRenamed<()>>(())); //~ one-name-change
    let _ = files.changing.hold(who, old, new); //~ one-name-change
    files.changing.answered(&Ok::<_, NotRenamed<String>>(())); //~ one-name-change
    HeldNames::answered(&mut files.changing, &Ok::<_, NotRenamed<String>>(())); //~ one-name-change
    let _ = files.changing.available(new);
    let _ = files.has_player_file(old);
}
