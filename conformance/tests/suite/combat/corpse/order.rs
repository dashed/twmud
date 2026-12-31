//! Ordinary save authority. These calls deliberately pause a public API that the
//! server normally consumes synchronously. All files and bodies here are synthetic.

use conformance::arrivals::alone;
use conformance::corpse::Ours;
use conformance::disk::Fault;
use conformance::mail::save_of;
use conformance::playable::{item, plain_character};
use conformance::save::Save;
use conformance::world::{NOW, parts};
use game::player::saving::IN_THE_GAME;
use game::player::{ToWrite, away, enter, save};
use game::random::generators::Generators;
use game::save::{InFile, Installed, Why, Writable};
use game::session::{Change, Sessions};
use game::world::live::{CharacterId, ItemId, Place};
use game::world::number::MonsterNumber;

const ANN: &str = "propann";
const BEN: &str = "propben";
const SAME: &[u8] = b"a plain ring";

fn start(name: &str, mark: i32) -> Vec<u8> {
    let mut player = plain_character(name);
    player.logon = i32::try_from(NOW.0).unwrap();
    player.played = 17;
    player.points.gold = 10;
    player.points.bank = 0;
    let mut ring = item(1, -1);
    ring.short = SAME.to_vec();
    ring.value[0] = mark;
    player.objects.push(ring);
    player.encode()
}

fn read(bytes: &[u8]) -> Writable {
    game::save::read(bytes).unwrap().exact().unwrap()
}

fn join(g: &mut Ours, name: &str, bytes: &[u8]) -> (Sessions, CharacterId) {
    let (sessions, arrival) = alone(name.as_bytes());
    let mut random = Generators::at(NOW);
    let joined = enter(&mut parts(&mut g.world, &mut random), arrival, read(bytes));
    assert!(g.world.has_a_save(joined.who));
    (sessions, joined.who)
}

fn propose(g: &mut Ours, who: CharacterId) -> ToWrite {
    save(&mut g.world, who, IN_THE_GAME, NOW.0).unwrap().save
}

fn publish(g: &mut Ours, image: ToWrite) -> Installed {
    let expected = image.to_bytes().unwrap();
    let result = image.install(&mut g.world, &mut g.files).unwrap();
    assert_eq!(g.files.all[&save_of(result.of().as_str())], expected);
    result
}

fn current(g: &mut Ours, who: CharacterId) -> Installed {
    let image = propose(g, who);
    publish(g, image)
}

fn ring(g: &Ours, who: CharacterId) -> ItemId {
    let mut all = g.world.items_in(Place::Carried(who));
    let first = all.next().unwrap();
    assert_eq!(all.next(), None);
    first
}

fn marks(g: &Ours, name: &str) -> Vec<i32> {
    // The conformance decoder was written independently of game::save.
    let saved = Save::decode(&g.files.all[&save_of(name)]).unwrap();
    let mut marks = Vec::new();
    for object in saved.objects {
        assert_eq!(object.short, SAME);
        marks.push(object.value[0]);
    }
    marks.sort_unstable();
    marks
}

fn pair(second: i32) -> (Ours, CharacterId, CharacterId) {
    let mut g = Ours::default();
    let (_, a) = join(&mut g, ANN, &start(ANN, 17));
    let (_, b) = join(&mut g, BEN, &start(BEN, second));
    for (name, who) in [(ANN, a), (BEN, b)] {
        g.files.all.insert(format!("list/{name}"), vec![]);
        let _ = current(&mut g, who);
    }
    assert_eq!(marks(&g, ANN), [17]);
    assert_eq!(marks(&g, BEN), [second]);
    assert!(g.world.check().is_empty());
    (g, a, b)
}

fn exchange(g: &mut Ours, a: CharacterId, b: CharacterId) {
    let (one, other) = (ring(g, a), ring(g, b));
    assert_ne!(one, other);
    g.world.put(one, Place::Carried(b)).unwrap();
    g.world.put(other, Place::Carried(a)).unwrap();
    assert_eq!((ring(g, a), ring(g, b)), (other, one));
    assert!(g.world.check().is_empty());
}

fn refused(g: &mut Ours, old: ToWrite) {
    let before = g.files.clone();
    let known = |g: &Ours| {
        g.world
            .known()
            .all()
            .map(|r| (r.name.clone(), r.gold, r.logon))
            .collect::<Vec<_>>()
    };
    let people = known(g);
    // Retrying a refusal does not confer authority either.
    let mut image = old;
    for _ in 0..2 {
        let reply = image.install(&mut g.world, &mut g.files);
        assert!(
            g.files == before,
            "a refused image changed a file or side effect"
        );
        assert_eq!(known(g), people);
        assert!(g.world.check().is_empty());
        let failure = reply.expect_err("the older authority must be refused");
        assert_eq!(failure.file, InFile::Last);
        assert!(matches!(failure.why, Why::Pending));
        image = *failure.save;
    }
}

#[test]
fn same_description_different_record_after_two_new_saves() {
    let (mut g, a, b) = pair(23);
    let old = propose(&mut g, a);
    exchange(&mut g, a, b);
    let _ = current(&mut g, a);
    let _ = current(&mut g, b);
    assert_eq!(marks(&g, ANN), [23]);
    assert_eq!(marks(&g, BEN), [17]);
    refused(&mut g, old);
    let _ = current(&mut g, a);
    assert_eq!(marks(&g, ANN), [23]);
}

#[test]
fn different_live_instances_before_either_new_save() {
    let (mut g, a, b) = pair(17);
    let old = propose(&mut g, a);
    exchange(&mut g, a, b);
    // Even the complete persisted records are indistinguishable here.
    refused(&mut g, old);
    let _ = current(&mut g, a);
    let _ = current(&mut g, b);
}

#[test]
fn returning_the_original_instance_does_not_restore_an_old_authority() {
    let (mut g, a, b) = pair(23);
    let original = ring(&g, a);
    let old = propose(&mut g, a);
    for expected in [23, 17] {
        exchange(&mut g, a, b);
        let _ = current(&mut g, a);
        let _ = current(&mut g, b);
        assert_eq!(marks(&g, ANN), [expected]);
    }
    assert_eq!(ring(&g, a), original);
    assert_eq!(old.to_bytes().unwrap(), g.files.all[&save_of(ANN)]);
    refused(&mut g, old);
}

#[test]
fn same_second_same_pack_newer_player_record() {
    let (mut g, a, _) = pair(23);
    let old = propose(&mut g, a);
    let _ = g.world.plays_from(a, b"later").unwrap();
    let _ = current(&mut g, a);
    assert_ne!(old.to_bytes().unwrap(), g.files.all[&save_of(ANN)]);
    refused(&mut g, old);
}

#[test]
fn another_players_save_does_not_block_a_current_linkless_body() {
    let (mut g, a, b) = pair(23);
    let image = propose(&mut g, a);
    let _ = current(&mut g, b);
    let _ = publish(&mut g, image);
    assert_eq!(marks(&g, ANN), [17]);
}

fn interrupted(g: &mut Ours, a: CharacterId, fault: Fault, expected: InFile) -> ToWrite {
    let _ = g.world.plays_from(a, b"attempt").unwrap();
    let image = propose(g, a);
    let bytes = image.to_bytes().unwrap();
    assert_ne!(bytes, g.files.all[&save_of(ANN)]);
    g.files.fault = Some(fault);
    let failure = image.install(&mut g.world, &mut g.files).unwrap_err();
    assert!(matches!(failure.why, Why::Disk(_)));
    assert_eq!(failure.file, expected);
    g.files.fault = None;
    g.files.unreadable.clear();
    *failure.save
}

#[test]
fn retry_a_current_image_after_create_or_folder_failure() {
    for (fault, file) in [
        (Fault::Fails(save_of(ANN)), InFile::Last),
        (Fault::IsNotFlushed(save_of(ANN)), InFile::This),
    ] {
        let (mut g, a, b) = pair(23);
        let retry = interrupted(&mut g, a, fault, file);
        let _ = current(&mut g, b);
        let _ = publish(&mut g, retry);
        assert_eq!(marks(&g, ANN), [17]);
    }
}

#[test]
fn a_failed_image_cannot_replace_the_later_owners() {
    for (fault, file) in [
        (Fault::Fails(save_of(ANN)), InFile::Last),
        (Fault::IsNotFlushed(save_of(ANN)), InFile::This),
        (Fault::SwapUnchecked(save_of(ANN), false), InFile::Unknown),
        (Fault::SwapUnchecked(save_of(ANN), true), InFile::Unknown),
    ] {
        let (mut g, a, b) = pair(23);
        let retry = interrupted(&mut g, a, fault, file);
        exchange(&mut g, a, b);
        let _ = current(&mut g, a);
        let _ = current(&mut g, b);
        refused(&mut g, retry);
    }
}

#[test]
fn an_uncertain_swap_retires_the_draft_and_earlier_proposals() {
    for swapped in [false, true] {
        let (mut g, a, _) = pair(23);
        let earlier = propose(&mut g, a);
        let retry = interrupted(
            &mut g,
            a,
            Fault::SwapUnchecked(save_of(ANN), swapped),
            InFile::Unknown,
        );
        refused(&mut g, retry);
        refused(&mut g, earlier);
        let _ = current(&mut g, a);
        assert_eq!(marks(&g, ANN), [17]);
    }
}

#[test]
fn same_name_new_body_and_same_handles_new_world() {
    let (mut g, a, _) = pair(23);
    let old = propose(&mut g, a);
    let receipt = current(&mut g, a);
    let _ = g.world.extract_saved(a, receipt).unwrap();
    let bytes = g.files.all[&save_of(ANN)].clone();
    let (_, back) = join(&mut g, ANN, &bytes);
    assert_ne!(a, back);
    refused(&mut g, old);
    let _ = current(&mut g, back);
}

#[test]
fn matching_player_and_item_numbers_in_another_world() {
    let (mut g, a, _) = pair(23);
    let old = propose(&mut g, a);
    let (mut other, again, _) = pair(23);
    assert_eq!(a, again);
    assert_eq!(ring(&g, a), ring(&other, again));
    refused(&mut other, old);
    let _ = current(&mut other, again);
}

#[test]
fn a_moved_name_must_not_regain_an_old_file() {
    let mut g = Ours::default();
    let (mut sessions, a) = join(&mut g, ANN, &start(ANN, 17));
    let _ = current(&mut g, a);
    let old = propose(&mut g, a);
    g.world
        .rename_player::<()>(a, b"Propcid", &mut sessions, |from, to| {
            let bytes = g.files.all.remove(&save_of(from.as_str())).unwrap();
            assert!(g.files.all.insert(save_of(to.as_str()), bytes).is_none());
            Ok(())
        })
        .unwrap();
    assert!(!g.files.all.contains_key(&save_of(ANN)));
    refused(&mut g, old);
    let _ = current(&mut g, a);
    assert_eq!(marks(&g, "propcid"), [17]);
}

fn monster(g: &mut Ours) -> CharacterId {
    // The tiny synthetic world in conformance::world::with_rooms has this kind.
    g.world
        .new_monster(MonsterNumber(99_998), NOW, &mut Generators::at(NOW))
        .unwrap()
}

#[test]
fn saving_a_shape_accepts_the_return_of_the_waiting_pack() {
    let (mut g, a, b) = pair(23);
    let shape = monster(&mut g);
    let _ = g.world.take_shape(a, shape, NOW).unwrap();
    assert!(!g.world.has_a_save(a));
    assert!(g.world.has_a_save(shape));
    let waiting = ring(&g, b);
    g.world.put(waiting, Place::Carried(a)).unwrap();
    let _ = current(&mut g, b);
    let image = propose(&mut g, shape);
    assert_eq!(g.world.holder(waiting), Some(shape));
    let _ = publish(&mut g, image);
    assert_eq!(marks(&g, ANN), [17, 23]);
    assert!(marks(&g, BEN).is_empty());
    assert!(g.world.check().is_empty());
}

#[test]
fn a_borrowed_monsters_possessions_are_separate() {
    let (mut g, a, b) = pair(23);
    let body = monster(&mut g);
    let theirs = ring(&g, b);
    g.world.put(theirs, Place::Carried(body)).unwrap();
    let _ = current(&mut g, b);
    g.world.borrow(a, body).unwrap();
    let _ = current(&mut g, body);
    assert_eq!(marks(&g, ANN), [17]);
    assert_eq!(g.world.holder(theirs), Some(body));
}

fn offline() -> (Ours, Vec<u8>) {
    let mut g = Ours::default();
    let first = away::create(&g.world, read(&start(ANN, 17))).unwrap();
    let _ = publish(&mut g, first);
    let bytes = g.files.all[&save_of(ANN)].clone();
    (g, bytes)
}

#[test]
fn a_live_player_supersedes_an_edit_prepared_while_away() {
    let (mut g, bytes) = offline();
    let old = away::change(&g.world, read(&bytes), Change::Description(b"old")).unwrap();
    let (_, a) = join(&mut g, ANN, &bytes);
    assert!(away::write(&g.world, read(&bytes)).is_err());
    refused(&mut g, old);
    let _ = current(&mut g, a);
}

#[test]
fn an_empty_world_cannot_issue_authority_for_another_world() {
    let (mut g, a, b) = pair(23);
    let bytes = propose(&mut g, a).to_bytes().unwrap();
    exchange(&mut g, a, b);
    let _ = current(&mut g, a);
    let _ = current(&mut g, b);
    let other = Ours::default();
    let old = away::write(&other.world, read(&bytes)).unwrap();
    refused(&mut g, old);
}

#[test]
fn a_new_offline_edit_needs_a_current_input_file() {
    let (mut g, bytes) = offline();
    let before = read(&bytes);
    let fresh = away::change(&g.world, read(&bytes), Change::Description(b"later")).unwrap();
    let _ = publish(&mut g, fresh);
    let correct = g.files.all[&save_of(ANN)].clone();
    assert_ne!(correct, bytes);
    // No installation of a delayed ToWrite is needed. The input itself is old.
    let old = away::write(&g.world, before).unwrap();
    refused(&mut g, old);
    let edit = away::change(&g.world, read(&correct), Change::Description(b"fresh")).unwrap();
    let _ = publish(&mut g, edit);
    assert_eq!(marks(&g, ANN), [17]);
}
