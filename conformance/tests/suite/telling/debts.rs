//! What the auction owes to somebody who is at the menu. The C++ server does the same with a disk that refuses
//! each step of a save, in `auction::what_a_save_cannot_take_waits`. Here is the rest: what the file has when the
//! save has failed, and who is owed something when their save or their name is gone.

use conformance::arrivals::alone;
use conformance::disk::Fault;
use conformance::mail::save_of;
use conformance::playable::item;
use conformance::save::{Affect, Save};
use game::player::away;
use game::save::FileName;
use game::session::NotRenamed;
use rules::auction::ROUNDS;
use serde_json::{Value, json};
use spock_trace::Trace;

use super::*;

const WEAPON: i64 = 5;
const ANN: usize = 0;
const BOB: usize = 1;

/// Ann sells a sword, and Bob has 1,000 coins, bids 600 of them and is at the menu.
fn a_sale() -> Scene {
    // The short description used by somebody() is separate from the login.
    let player = |name: &str, gold| Character {
        words: name.into(),
        own: Some(Own {
            gold: [gold, 0],
            ..Own::default()
        }),
        ..somebody(name)
    };
    let mut scene = scene(vec![player("ann", 0), player("bob", 1_000)]);
    // Whoever leaves reads nothing more.
    scene.connections = vec![Some(ANN)];
    let sword = &mut scene.land.items[0];
    (sword.kind, sword.of_a_kind, sword.place) = (WEAPON, true, Place::Carried(ANN));
    scene
}

fn begins(ours: &mut Ours<'_>) {
    ours.auctions(ANN, "sword 100");
    ours.auctions(BOB, "bid 600");
    assert_eq!(ours.purses(), [[0, 0], [400, 0]]);
    ours.goes_to_the_menu(BOB);
}

/// The coins and the number of things in the file of Bob.
fn saved(ours: &Ours<'_>) -> (i32, usize) {
    let save = Save::decode(&ours.mail.files.all[&save_of("bob")]).unwrap();
    (save.points.gold + save.points.bank, save.objects.len())
}

fn swords(ours: &Ours<'_>) -> usize {
    let is_one = |words: &Text| words.as_bytes().starts_with(b"sword");
    ours.land
        .world
        .items()
        .filter(|(_, item)| is_one(&item.name))
        .count()
}

/// Count only what was bought in addition to what was already there.
fn amounts(ours: &Ours<'_>, had: usize) -> Value {
    let (buyer, in_save) = if ours.mail.files.all.contains_key(&save_of("bob")) {
        let (gold, all) = saved(ours);
        (gold, all - had)
    } else {
        (0, 0)
    };
    json!({
        "seller": ours.purses()[ANN][0],
        "buyer": buyer,
        "in_save": in_save,
        "waiting": swords(ours),
    })
}

/// They get what they have paid for, once, whatever their file has after a save that failed.
#[test]
fn a_debt_is_paid_once() {
    for (fails, is_there, last) in [
        (None, true, false),
        (Some(InFile::This), true, false),
        (Some(InFile::Last), false, false),
        (Some(InFile::Unknown), true, false),
        (Some(InFile::Unknown), false, false),
        (Some(InFile::Unknown), false, true),
    ] {
        let scene = a_sale();
        let mut ours = Ours::new(&scene);
        begins(&mut ours);
        // The name on the file is the one that counts, even before the next save after a rename.
        let mut old = Save::decode(&ours.mail.files.all[&save_of("bob")]).unwrap();
        old.name = "rob".into();
        // The small world knows #1, whose kind makes no sound. It does not know #3001.
        // On this first pulse the latter gets its interval from the saved item itself.
        let mut known = item(1, -1);
        known.vnum = 1;
        known.type_flag = 23;
        known.value[0] = 13;
        let mut unheard = item(2, -1);
        unheard.type_flag = 23;
        unheard.value[0] = 17;
        old.objects = vec![known, unheard];
        // The temporary reader also puts the last saved spell first.
        old.affects = [1, 3]
            .map(|kind| Affect {
                kind,
                duration: 7,
                location: 0,
                modifier: 0,
                bitvector: 0,
            })
            .to_vec();
        ours.random = ours.random.keeping_all();
        ours.mail.files.all.insert(save_of("bob"), old.encode());
        let trace = Trace::new();
        let state = |ours: &Ours<'_>| amounts(ours, 2);
        trace.init(state(&ours));
        let bob = save_of("bob");
        if fails == Some(InFile::Unknown) {
            ours.mail.files.fault = Some(Fault::SwapUnchecked(bob.clone(), is_there));
        } else {
            ours.mail.cannot_save = fails;
        }
        for _ in 0..ROUNDS {
            ours.has_a_round();
        }
        trace.step(
            "sold",
            [is_there, fails != Some(InFile::Unknown)],
            state(&ours),
        );
        if fails == Some(InFile::Unknown) {
            // One more retry cannot find out either. The next good read, as at login, settles it.
            ours.has_a_round();
            assert!(ours.mail.files.unreadable.remove(&bob));
            trace.step("unreadable", (), state(&ours));
            ours.mail.files.fault = None;
            let name = game::session::Name::saved(b"Bob".to_vec());
            let file = &ours.mail.files.all[&bob];
            let _ = away::read(&mut ours.land.world, &name, file).unwrap();
            trace.step("read", (), state(&ours));
        }
        // One beat for #1 and one interval for #3001. A read to settle the debt makes neither.
        let draws = |ours: &Ours<'_>| {
            ours.random
                .asked()
                .iter()
                .map(|one| one.between)
                .collect::<Vec<_>>()
        };
        let first = [(0, 199), (0, 17)];
        assert_eq!(draws(&ours), first, "{fails:?}");
        // It is in the file or in the auction, and not in both.
        let there = usize::from(is_there);
        assert_eq!(
            (saved(&ours), swords(&ours)),
            ((400, 2 + there), 1 - there),
            "{fails:?}"
        );
        ours.mail.cannot_save = None;
        if last {
            // This forces the next attempt even though it has just been put off.
            game::auction::game_ends(&mut ours);
        } else {
            for _ in 0..4 {
                ours.has_a_round();
            }
        }
        trace.step("retry", (), state(&ours));
        crate::auction::paid_once(&trace);
        assert_eq!((saved(&ours), swords(&ours)), ((400, 3), 0), "{fails:?}");
        let attempts = if is_there { 1 } else { 2 };
        assert_eq!(draws(&ours), first.repeat(attempts), "{fails:?}");
        assert!(!ours.mail.files.all.contains_key(&save_of("rob")));
        let file = Save::decode(&ours.mail.files.all[&save_of("bob")]).unwrap();
        assert!(file.name.eq_ignore_ascii_case(b"bob"));
        let in_order: Vec<_> = file
            .objects
            .iter()
            .map(|one| one.short.as_slice())
            .collect();
        assert_eq!(in_order, [&b"a long sword"[..], b"thing 2", b"thing 1"]);
        let spells: Vec<_> = file.affects.iter().map(|one| one.kind).collect();
        assert_eq!(spells, [3, 1]);
        assert_eq!(ours.purses()[ANN], [600, 0], "{fails:?}");
        assert_eq!(ours.land.world.check(), [""; 0], "{fails:?}");
    }
}

/// A real timer expires with the sword on sale. Bob has filled his purse in the meantime.
#[test]
fn the_bid_comes_back_even_to_a_full_purse() {
    use conformance::world::NOW;
    use game::decay::{self, How};
    use game::pulse::{Event as Beat, Heart, PULSES_IN_AN_HOUR, Phase};
    use game::world::live::Timer;

    let scene = a_sale();
    let mut ours = Ours::new(&scene);
    let mut heart = Heart::start(NOW);
    let sword = ours.land.items[0];
    assert!(decay::begin(sword, How::Fades, 2, &mut ours.land.world));
    let bob = save_of("bob");
    for tick in 0..PULSES_IN_AN_HOUR {
        if tick == PULSES_IN_AN_HOUR - 20 {
            begins(&mut ours);
            let mut save = Save::decode(&ours.mail.files.all[&bob]).unwrap();
            save.points.gold = i32::MAX - 100;
            ours.mail.files.all.insert(bob.clone(), save.encode());
        }
        heart.begin(NOW);
        while let Some(event) = heart.next(&mut ours.land.world) {
            match event {
                Beat::Timer {
                    what: Timer::Decay(what),
                    ..
                } => decay::due(what, &mut ours),
                Beat::Phase(Phase::Auction) => ours.has_a_round(),
                _ => {}
            }
        }
    }
    let paid = Save::decode(&ours.mail.files.all[&bob]).unwrap();
    assert_eq!((paid.points.gold, paid.objects.len()), (i32::MAX, 1));
    assert_eq!(paid.objects[0].short, b"gold coins");
    assert_eq!(paid.objects[0].value[0], 500);
    assert_eq!((swords(&ours), ours.purses()[ANN]), (0, [0, 0]));
    assert!(ours.land.world.for_sale().is_none());
    assert_eq!(ours.land.world.check(), [""; 0]);
}

/// Nobody else ever gets it, not even a new player of that name.
#[test]
fn a_debt_goes_with_the_save() {
    let scene = a_sale();
    let mut ours = Ours::new(&scene);
    begins(&mut ours);
    ours.mail.cannot_save = Some(InFile::Last);
    let trace = Trace::new();
    trace.init(amounts(&ours, 0));
    for _ in 0..ROUNDS {
        ours.has_a_round();
    }
    assert_eq!(swords(&ours), 1);
    trace.step("sold", [false, true], amounts(&ours, 0));
    let bob = FileName::of(b"bob").unwrap();
    away::delete(&mut ours.land.world, &bob, &mut ours.mail.files).unwrap();
    assert_eq!(swords(&ours), 0);
    trace.step("delete", (), amounts(&ours, 0));
    crate::auction::paid_once(&trace);
    assert_eq!(ours.land.world.check(), [""; 0]);
}

/// Whoever sells is owed the gold under the name that they have by then.
#[test]
fn a_sale_follows_a_new_name() {
    use game::player::renaming::Request;

    for waits in [false, true] {
        let scene = a_sale();
        let mut ours = Ours::new(&scene);
        begins(&mut ours);
        let ann = ours.land.characters[ANN];
        let (mut sessions, _) = alone(b"ann");
        let free = |_: &FileName| Ok::<_, ()>(false);
        let moves = |_: &FileName, _: &FileName| Ok::<_, NotRenamed<()>>(());
        Request::check(&ours.land.world, &sessions, ann, b"zoe", free)
            .unwrap()
            .pay(&mut ours)
            .change(&mut ours.land.world, &mut sessions, moves)
            .unwrap();
        if waits {
            ours.mail.cannot_save = Some(InFile::Last);
        }
        for _ in 0..ROUNDS {
            assert!(ours.land.world.for_sale().is_some());
            ours.has_a_round();
        }
        assert_eq!(ours.purses()[ANN], [600, 0]);
        if !waits {
            assert_eq!(saved(&ours), (400, 1));
            continue;
        }

        // A second refusal has made Bob wait for two more tries.
        ours.has_a_round();
        ours.mail.cannot_save = None;
        let taken = |_: &FileName| Ok::<_, ()>(true);
        let ask = Request::check(&ours.land.world, &sessions, ann, b"bob", taken);
        assert!(matches!(ask, Err(NotRenamed::Taken)));
        Request::check(&ours.land.world, &sessions, ann, b"ZOE", taken)
            .unwrap()
            .pay(&mut ours)
            .change(&mut ours.land.world, &mut sessions, moves)
            .unwrap();
        // Neither the occupied name nor a change of capitals paid anybody.
        // The first real attempt counts once, even though its file cannot move.
        for (next, count) in [(b"pia", 0), (b"liz", 1)] {
            let after = Request::check(&ours.land.world, &sessions, ann, next, free)
                .unwrap()
                .pay(&mut ours);
            assert_eq!(saved(&ours), (400, count));
            let fail = |_: &FileName, _: &FileName| Err(NotRenamed::Files(()));
            let result = after.change(&mut ours.land.world, &mut sessions, fail);
            assert_eq!(result, Err(NotRenamed::Files(())));
            assert_eq!(ours.land.world.name_of(ann), Some(&b"ZOE"[..]));
        }
        assert_eq!((swords(&ours), ours.purses()[ANN]), (0, [600, 0]));
        assert_eq!(ours.land.world.check(), [""; 0]);
    }
}
