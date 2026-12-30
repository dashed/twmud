//! An ordinary live save after a pickup. Compare the actual images of
//! both players and the corpse before and after each installation and
//! after two launcher recoveries. A name in a trace denotes every byte.

use conformance::corpse::Ours;
use conformance::disk;
use conformance::playable::plain_character;
use conformance::world::{NOW, parts};
use game::last_corpse::{self, Corpses};
use game::player::{ToWrite, away, enter, save};
use game::random::generators::Generators;
use game::save::{FileName, InFile, Why};
use game::world::live::{CharacterId, ItemId, Place};
use rules::install::Step;
use serde_json::{Value, json};
use spock_trace::{Spec, Trace};
use std::fs;

const ANN: &str = "propann";
const BEN: &str = "propben";
const BAG: &str = "a spare bag";
const RING: &str = "a blue ring";
const MODEL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../spec/prepared.spock");

fn name(who: &str) -> FileName {
    FileName::of(who.as_bytes()).unwrap()
}

fn restore(ours: &mut Ours, who: &str, bytes: &[u8]) -> CharacterId {
    let save = game::save::read(bytes).unwrap().exact().unwrap();
    let mut random = Generators::at(NOW);
    enter(
        &mut parts(&mut ours.world, &mut random),
        conformance::arrivals::arrival(who.as_bytes()),
        save,
    )
    .who
}

fn prepare(ours: &mut Ours, who: CharacterId, time: i64) -> ToWrite {
    save(&mut ours.world, who, -2, NOW.0 + time).unwrap().save
}

fn publish(ours: &mut Ours, store: &mut impl Corpses, who: CharacterId, time: i64) -> Vec<u8> {
    let draft = prepare(ours, who, time);
    let bytes = draft.to_bytes().unwrap();
    let done = draft.install(&mut ours.world, store).unwrap();
    assert_eq!(
        away::open_player(&mut ours.world, store, done.of())
            .unwrap()
            .unwrap(),
        bytes
    );
    bytes
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Change {
    None,
    Transfer,
    Newer,
    Identical,
    Partial,
    Unrelated,
    Order,
    Proposal,
    AnotherWorld,
    Holder,
    Field,
    Shape,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum When {
    Original,
    RefuseFirst,
    RefreshFirst,
    RefreshAfter,
}

#[derive(Clone, Copy, Debug)]
struct Plan {
    change: Change,
    when: When,
}

#[derive(Default)]
struct Images(Vec<(&'static str, Vec<u8>)>);

impl Images {
    fn record(&mut self, label: &'static str, bytes: Vec<u8>) {
        assert!(
            self.0
                .iter()
                .all(|(old, data)| *old != label && data != &bytes)
        );
        self.0.push((label, bytes));
    }

    fn label(&self, bytes: &[u8]) -> &'static str {
        self.0
            .iter()
            .find_map(|(mark, data)| (bytes == data).then_some(*mark))
            .expect("an unexpected player image")
    }
}

#[derive(Default)]
struct Recording {
    ann: Images,
    ben: Images,
    corpse: Option<Vec<u8>>,
    rows: Vec<Value>,
}

impl Recording {
    fn observe(&mut self, store: &mut impl Corpses, action: &str, mut state: Value) {
        let mut reader = Ours::default();
        let a = away::open_player(&mut reader.world, store, &name(ANN))
            .unwrap()
            .unwrap();
        let b = away::open_player(&mut reader.world, store, &name(BEN))
            .unwrap()
            .unwrap();
        assert_eq!(store.corpse().unwrap(), self.corpse);
        state["ann"] = json!(self.ann.label(&a));
        state["ben"] = json!(self.ben.label(&b));
        state["corpse"] = json!("base");
        if matches!(action, "Reopen" | "Again") {
            let mut world = Ours::default();
            let mut random = Generators::at(NOW);
            let restored = last_corpse::comes_back(
                store,
                &mut parts(&mut world.world, &mut random),
                &mut Vec::new(),
            )
            .unwrap();
            assert_eq!(restored.is_some(), self.corpse.is_some());
            restore(&mut world, ANN, &a);
            restore(&mut world, BEN, &b);
            assert!(world.world.check().is_empty());
            // The ring might have been left on the floor, which has no save.
            let rings = world
                .world
                .items()
                .filter(|(_, item)| item.short_description.as_bytes() == RING.as_bytes());
            assert!(rings.count() <= 1);
            let _ = world.one(BAG);
        }
        let mut row = json!({"state": state});
        if !action.is_empty() {
            row["action"] = json!(action);
        }
        self.rows.push(row);
    }

    fn check(&self, plan: Plan) {
        let run =
            |trace: &[Value]| crate::not_in_the_model("saving/Saving", &["-hidden", "0"], trace);
        let rows = &self.rows;
        assert_eq!(rows.last().unwrap()["action"], "Again");
        assert_eq!(run(rows), None, "{plan:?} {rows:?}");
        // Even when the bytes match, accepting the old draft is wrong.
        // A refusal accompanied by a write must fail independently.
        if matches!(plan.change, Change::Newer | Change::Identical) && plan.when == When::Original {
            let i = rows
                .iter()
                .position(|row| row["action"] == "Offer")
                .unwrap();
            assert_eq!(rows[i]["state"]["result"], "stale");
            for (field, wrong) in [("result", "saved"), ("ann", "base")] {
                let mut bad = rows.to_vec();
                bad[i]["state"][field] = json!(wrong);
                assert_eq!(run(&bad), Some(i + 1));
            }
        }
    }
}

struct Start {
    ours: Ours,
    ann: CharacterId,
    ben: CharacterId,
    bag: ItemId,
    ring: ItemId,
    record: Recording,
}

// Another world must reject the old save even with the same numeric
// handles and no corpse generation in either world.
fn start(store: &mut impl Corpses, change: Change) -> Start {
    let mut ours = Ours::default();
    let ann = restore(&mut ours, ANN, &plain_character(ANN).encode());
    let ben = restore(&mut ours, BEN, &plain_character(BEN).encode());
    let mut record = Recording::default();
    let _ = publish(&mut ours, store, ann, 0);
    record.ben.record("base", publish(&mut ours, store, ben, 0));
    let body = ours.new_corpse(1, "Dan", RING);
    let _ = ours.new_corpse(1, "Other", BAG);
    let (ring, bag) = (ours.one(RING), ours.one(BAG));
    if change != Change::AnotherWorld {
        let Some(Place::Room(room)) = ours.world.place(body) else {
            unreachable!()
        };
        last_corpse::keep(&mut ours.world, store, None, body, Some(room)).unwrap();
        assert!(store.corpse().unwrap().is_some());
    }
    ours.world.put(bag, Place::Carried(ann)).unwrap();
    ours.world.put(ring, Place::Carried(ann)).unwrap();
    last_corpse::settle_soon(&mut ours.world, store);
    record.ann.record("base", publish(&mut ours, store, ann, 1));
    assert!(store.corpse().unwrap().is_none());
    if matches!(change, Change::Newer | Change::Partial) {
        // Check preservation of a real, unrelated image as well as absence.
        let other = ours.new_corpse(1, "Bea", "a white stone");
        let Some(Place::Room(room)) = ours.world.place(other) else {
            unreachable!()
        };
        last_corpse::keep(&mut ours.world, store, None, other, Some(room)).unwrap();
        record.corpse = store.corpse().unwrap();
        assert!(record.corpse.is_some());
    }
    record.observe(store, "", json!({"phase": "start"}));
    Start {
        ours,
        ann,
        ben,
        bag,
        ring,
        record,
    }
}

fn offer(
    ours: &mut Ours,
    store: &mut impl Corpses,
    save: ToWrite,
    trace: &Trace,
    record: &mut Recording,
) {
    let (result, observed) = match save.install(&mut ours.world, store) {
        Ok(done) => {
            assert_eq!(done.of(), &name(ANN));
            ("saved", "Written")
        }
        Err(failure) => {
            assert!(matches!(failure.why, Why::Pending));
            assert_eq!(failure.file, InFile::Last);
            ("stale", "Rejected")
        }
    };
    trace.step("offer", [true], json!({"result": observed}));
    record.observe(store, "Offer", json!({"result": result}));
}

// Memory and disk drive the same public save API. Only the mechanism
// for causing a definite create failure differs.
fn attempt<S: Corpses>(store: &mut S, plan: Plan, block: impl Fn(&mut S, bool)) -> Recording {
    let Start {
        mut ours,
        ann,
        ben,
        ring,
        bag,
        mut record,
    } = start(store, plan.change);
    let mut old = prepare(&mut ours, ann, 2);
    assert_eq!(old.save().items.len(), 2);
    record.ann.record("old", old.to_bytes().unwrap());
    record.observe(store, "Prepare", json!({"phase": "ready"}));
    let trace = Trace::new();
    trace.init(json!({"result":"Waiting"}));
    if plan.when == When::RefuseFirst {
        block(store, true);
        let failure = old.install(&mut ours.world, store).unwrap_err();
        block(store, false);
        assert!(matches!(failure.why, Why::Disk(err) if err.step == Step::Create));
        assert_eq!(failure.file, InFile::Last);
        trace.step("offer", [false], json!({"result":"Refused"}));
        record.observe(store, "Refuse", json!({"result":"refused"}));
        old = *failure.save;
    }
    let event = match plan.change {
        Change::None => "",
        Change::Transfer | Change::Partial => {
            let floor = ours.room(0);
            ours.world.put(ring, floor).unwrap();
            last_corpse::settle_soon(&mut ours.world, store);
            assert_eq!(ours.world.place(ring), Some(floor));
            assert_eq!(ours.world.holder(bag), Some(ann));
            if plan.change == Change::Partial {
                trace.step("drop", ["ring"], json!({}));
                "partial"
            } else {
                ours.world.put(ring, Place::Carried(ben)).unwrap();
                last_corpse::settle_soon(&mut ours.world, store);
                assert_eq!(ours.world.holder(ring), Some(ben));
                record
                    .ann
                    .record("newer", publish(&mut ours, store, ann, 3));
                record
                    .ben
                    .record("newer", publish(&mut ours, store, ben, 4));
                trace.step("transfer", ["ring"], json!({}));
                "transfer"
            }
        }
        Change::Newer | Change::Identical => {
            let time = if plan.change == Change::Identical {
                2
            } else {
                3
            };
            let next = prepare(&mut ours, ann, time);
            assert_eq!(old.save().items, next.save().items);
            let bytes = next.to_bytes().unwrap();
            let _ = next.install(&mut ours.world, store).unwrap();
            if plan.change == Change::Identical {
                assert_eq!(bytes, old.to_bytes().unwrap());
                trace.step("replace", ["Published"], json!({}));
                "same"
            } else {
                record.ann.record("newer", bytes);
                trace.step("newer", (), json!({}));
                "newer"
            }
        }
        Change::Unrelated => {
            record
                .ben
                .record("newer", publish(&mut ours, store, ben, 3));
            trace.step("somebody_else", (), json!({}));
            "unrelated"
        }
        Change::Order | Change::Proposal => {
            if plan.change == Change::Order {
                ours.world.put(bag, Place::Carried(ann)).unwrap();
            }
            trace.step("still_current", (), json!({}));
            let proposal = prepare(&mut ours, ann, 3);
            assert_ne!(proposal.to_bytes().unwrap(), old.to_bytes().unwrap());
            if plan.change == Change::Order {
                assert_ne!(proposal.save().items, old.save().items);
                "order"
            } else {
                "proposal"
            }
        }
        Change::Holder => {
            ours.world.put(ring, Place::Inside(bag)).unwrap();
            assert_eq!(ours.world.holder(ring), Some(ann));
            trace.step("replace", ["Different"], json!({}));
            "holder"
        }
        Change::Field => {
            ours.world.item_mut(ring).unwrap().short_description = "a red ring".into();
            trace.step("replace", ["Different"], json!({}));
            "changed"
        }
        Change::Shape => {
            let kind = ours.world.monster_kinds().iter().next().unwrap().number;
            let shape = ours
                .world
                .new_monster(kind, NOW, &mut conformance::places::Lowest)
                .unwrap();
            let _ = ours.world.take_shape(ann, shape, NOW).unwrap();
            assert_eq!(ours.world.holder(ring), Some(shape));
            trace.step("still_current", (), json!({}));
            "shape"
        }
        Change::AnotherWorld => {
            let replacement = start(&mut disk::Files::default(), Change::AnotherWorld);
            assert_eq!((ann, ben), (replacement.ann, replacement.ben));
            assert_eq!((bag, ring), (replacement.bag, replacement.ring));
            ours = replacement.ours;
            trace.step("replace", ["AnotherWorld"], json!({}));
            "world"
        }
    };
    assert!(ours.world.check().is_empty());
    if !event.is_empty() {
        record.observe(store, "Intervene", json!({"event":event}));
    }
    let proposed = if matches!(plan.when, When::RefreshFirst | When::RefreshAfter) {
        if plan.when == When::RefreshAfter {
            offer(&mut ours, store, old, &trace, &mut record);
        }
        let fresh = prepare(&mut ours, ann, 5);
        record.ann.record("fresh", fresh.to_bytes().unwrap());
        trace.step("prepare", (), json!({"result":"Waiting"}));
        record.observe(store, "Refresh", json!({"draft":"fresh"}));
        fresh
    } else {
        old
    };
    offer(&mut ours, store, proposed, &trace, &mut record);
    assert!(ours.world.check().is_empty());
    Spec::new(MODEL, Some("two_items"))
        .check(&trace)
        .unwrap_or_else(|why| panic!("{plan:?} {why}\n{}", trace.text()));
    record
}

fn memory(plan: Plan) -> Recording {
    let mut files = disk::Files::default();
    let mut record = attempt(&mut files, plan, |files, failed| files.is_full = failed);
    for step in ["Reopen", "Again"] {
        record.observe(&mut files, step, json!({}));
    }
    record
}

fn on_disk(plan: Plan) -> Recording {
    let root = conformance::scratch("prepared-save")
        .canonicalize()
        .unwrap();
    let lib = root.join("lib");
    let place = |who| machine::install::Place::of_player(&lib, who);
    for who in [ANN, BEN] {
        fs::create_dir_all(place(who).name.parent().unwrap()).unwrap();
    }
    let mut record = {
        let _lock = tw::runtime::DirLock::acquire(&root).unwrap();
        let files = server::files::Files::of(&lib);
        attempt(&mut files.of_players(NOW), plan, |_, failed| {
            let path = place(ANN).new;
            if failed {
                fs::create_dir(path).unwrap();
            } else {
                fs::remove_dir(path).unwrap();
            }
        })
    };
    for step in ["Reopen", "Again"] {
        super::custody::restart(&root);
        let files = server::files::Files::of(&lib);
        record.observe(&mut files.of_players(NOW), step, json!({}));
    }
    fs::remove_dir_all(&root).unwrap();
    record
}

// The disk and memory recordings must agree on every observed transition.
fn compare(plan: Plan) {
    let observed = on_disk(plan);
    assert_eq!(observed.rows, memory(plan).rows, "{plan:?}");
    observed.check(plan);
}

#[test]
fn a_delayed_save_keeps_the_right_owner() {
    use Change::*;
    use When::*;
    for (change, when) in [
        (None, Original),
        (Transfer, Original),
        (Transfer, RefreshFirst),
        (Newer, Original),
        (Identical, Original),
        (Partial, Original),
        (Partial, RefreshAfter),
        (Unrelated, Original),
        (Order, Original),
        (Proposal, Original),
        (Holder, Original),
        (Field, Original),
        (Shape, Original),
        (AnotherWorld, Original),
        (None, RefuseFirst),
        (Newer, RefuseFirst),
    ] {
        compare(Plan { change, when });
    }
}
