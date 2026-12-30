
fn unconfirmed_outside_a_save(
    files: &mut Files,
    [a, b, c, d]: [game::player::NotInstalled<io::Error>; 4],
) {
    files.unconfirmed_save(a); //~ one-collection
    Files::unconfirmed_save(files, b); //~ one-collection
    files.changing.unconfirmed_save(c); //~ one-collection
    HeldNames::unconfirmed_save(&mut files.changing, d); //~ one-collection
}

fn out_of_turn(files: &mut Files, who: CharacterId, to: &FileName, world: &mut World, receipt: mail::Receipt, request: &mail::Collection) {
    let _ = files.starts_collection(who, request); //~ one-collection
    let _ = files.changing.collecting_mail(who, request); //~ one-collection
    let _ = files.changing.collecting_pickup(who, to); //~ one-collection
    let _ = files.changing.has_pickup_receipt(); //~ one-collection
    let _ = machine::install::collection::settle_pickup(&files.lib, to); //~ one-collection
    let _ = Files::ends_collection(files, receipt, world, UnixTime(0)); //~ one-collection
    let _ = files.changing.collecting(who, to); //~ one-collection
    let _ = files.changing.takes_receipt(to); //~ one-collection
    let _ = HeldNames::takes_receipt(&files.changing, to); //~ one-collection
    let _ = files.changing.awaiting_collection(); //~ one-collection
    let _ = files.changing.available(to);
    let owner = rules::install::collection::Owner::Transferred;
    let _ = files.changing.pickup_answer(who, to, owner); //~ one-collection
    let _ = HeldNames::collecting_pickup(&files.changing, who, to); //~ one-collection
    let _ = files.changing.resolve_collection(to, owner, world, |_| {}); //~ one-collection
    let _ = HeldNames::resolve_collection(&mut files.changing, to, owner, world, |_| {}); //~ one-collection
    let _ = machine::install::collection::settle(&files.lib, to, false); //~ one-collection
    let _ = machine::install::collection::resume(&files.lib, |_, _| Ok(()), |_| Ok(())); //~ one-collection
    let _ = machine::install::collection::Receipt::for_player(&files.lib, to); //~ one-collection
    let _ = files.has_player_file(to);
}

fn outside_delivery(
    files: &mut Files, [pair, other, last]: [game::player::saving::handover::Pair; 3], world: &mut World,
    to: &FileName, apart: impl Fn() -> Apart,
) {
    use machine::install::handover::{self, Target};
    let (from, _) = pair.files();
    let _ = files.changing.giving(from.who, &from.name, to, None); //~ one-collection
    let owner = rules::install::collection::Owner::Previous;
    let _ = files.changing.delivery_settled(&from.name, to, owner, |_| {}); //~ one-collection
    let _ = HeldNames::delivery_settled(&mut files.changing, &from.name, to, owner, |_| {}); //~ one-collection
    let _ = files.changing.may_save(to);
    use game::player::renaming::{CopyResult, CopyWrite};
    let _ = files.changing.starts_corpse_transfer(from.who, to, CopyWrite::Death); //~ one-collection
    let _ = files.changing.ends_corpse_transfer(from.who, to, CopyResult::Settled); //~ one-collection
    last.record_delivery(world, apart()); //~ one-collection
    let _ = files.keep_delivery(pair, world, apart(), UnixTime(0), &mut None, &mut Vec::new()); //~ one-collection
    let _ = Files::keep_delivery(files, other, world, apart(), UnixTime(0), &mut None, &mut Vec::new()); //~ one-collection
    let _ = handover::deliver(&files.lib, Target::Player, to, to, b"", b""); //~ one-collection
    let _ = handover::save_with_corpse(&files.lib, to, b"", handover::Body::Death(b"")); //~ one-collection
    let _ = handover::resume_delivery(&files.lib, |_, _, _| Ok(()), |_, _, _, _| Ok(()), |_| Ok(())); //~ one-collection
}

fn outside_cleaning(owed: machine::install::handover::Owed, to: &FileName) {
    let _ = owed.finish_corpse_save(to); //~ one-collection
}

fn outside_corpse(owed: machine::install::handover::Owed, to: &FileName) {
    let _ = owed.continue_corpse_save(to, b""); //~ one-collection
}

fn forge_a_save(saves: &mut game::pulse::recording::SaveOutcomes) {
    saves.record_save_outcome(None); //~ one-collection
    let _ = game::pulse::recording::SaveOutcomes::settled_saves(saves); //~ one-collection
}

fn ordinary_access(files: &Files) {
    let _ = files.place_of(CORPSE); //~ one-collection
}
