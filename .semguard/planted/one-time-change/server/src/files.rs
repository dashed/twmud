fn planted_exchange(
    files: &mut Files,
    next: &mut Files,
    active: &machine::install::timeline::Folder,
    returning: &machine::install::timeline::Folder,
) {
    let _ = machine::recording::exchange(&files.lib, &next.lib); //~ one-time-change
    let _ = machine::recording::exchange_and_flush(&files.lib, &next.lib); //~ one-time-change
    let _ = Files::exchange(files, next, active, returning, None); //~ one-time-change
    let _ = files.exchange(next, active, returning, None); //~ one-time-change
    let _ = files.reserved_player();
}
