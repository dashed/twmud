
fn planted_seat(sessions: &mut game::session::Sessions, old: &game::session::Name) {
    let _ = sessions.rename_seat(old, b"Ann", |_, _| Ok::<_, game::session::NotRenamed<()>>(())); //~ one-name-change
    let _ = sessions.may_load(old);
}
