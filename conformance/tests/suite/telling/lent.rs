//! What the gods lend to whoever begs in a night of chaos: `game::lent` must give the same things for the same
//! time as the server's own `give_reimb_items`. How they fade is compared with `reimb_timer` in `recovery`.

use conformance::bank::Visit;
use conformance::scratch_for_process;
use conformance::shops::Goods;
use conformance::world::NOW;
use game::pulse::Heart;
use game::world::live::Alms;

use super::*;

/// All that they lend, in the numbers of the files.
const KINDS: std::ops::RangeInclusive<i32> = 165..=180;
const WEAPON: i32 = 5;
const ARMOR: i32 = 9;
const BEG: u16 = 178;

#[derive(Clone, Debug)]
struct Night {
    goods: Goods,
    level: u8,
    /// Who begs, and whether it is a night of chaos then.
    begs: Vec<(usize, bool)>,
    seed: u32,
}

/// A god can set a higher level than 60. The C++ server then reads on behind the end of its list.
const LEVELS: [u8; 12] = [0, 3, 3, 5, 6, 14, 15, 24, 25, 39, 40, 60];

fn some_night(g: &mut Source) -> Night {
    let mut items = Goods::default().items;
    let knows_all = g.bool();
    for kind in KINDS {
        if !knows_all && g.bool_with(0.2) {
            continue; // no file describes it
        }
        // A weapon and armor can be special ones, which take more draws.
        let what = *g.pick(&[WEAPON, ARMOR]);
        items += &format!(
            "#{kind}\nthing~\nthing {kind}~\nIt is lent.~\n~\n{what} 0 1\n0 1 1 0\n1 1 0\n0 0 0\n"
        );
    }
    let begs = (0..g.int(1..=3)).map(|_| (g.int(0..=1_usize), g.bool_with(0.8)));
    Night {
        begs: begs.collect(),
        goods: Goods {
            items,
            shops: String::new(),
        },
        level: *g.pick(&LEVELS),
        seed: g.int(1..=1_000_000),
    }
}

#[test]
fn whoever_begs_is_lent_the_same() {
    let mut server = Server::new(program());
    let dir = scratch_for_process("lent");
    let outcomes = [
        "nothing without chaos",
        "all things",
        "some of them",
        "one that no file describes",
        "one is special",
        "somebody begs twice",
    ];
    reaches(&outcomes, 400, some_night, |case| {
        let mut scene = scene(["Ann", "Ben"].map(somebody).to_vec());
        scene.land.items.clear();
        server.lay_out(&scene);
        server.stocks(&case.goods, &dir);
        let mut ours = Ours::with_goods(&scene, &case.goods);
        let mut heart = Heart::start(NOW);
        let alms = Alms {
            level: case.level,
            gold: 0,
        };
        server.set_alms(alms);
        ours.set_alms(alms);
        server.chances(case.seed);
        ours.chances(case.seed);
        for (nth, (who, is_chaos)) in case.begs.iter().enumerate() {
            server.set_chaos(*is_chaos);
            ours.set_chaos(*is_chaos);
            let had = server.lent(*who).len();
            let visit = Visit {
                who: *who,
                command: BEG,
                argument: String::new(),
            };
            let theirs = server.at_a_fountain(&visit);
            assert_eq!(ours.at_a_fountain(&visit), theirs, "{visit:?}");
            let lent = server.lent(*who);
            assert_eq!(ours.lent(*who, &mut heart), lent, "{visit:?}");
            assert_eq!(ours.land.world.check(), Vec::<String>::new());

            let gets = lent.len() - had;
            let begins = 19;
            cover(!is_chaos && gets == 0, "nothing without chaos");
            cover(gets == begins, "all things");
            cover(gets > 0 && gets < begins, "some of them");
            cover(
                *is_chaos && case.level >= 40 && gets < begins,
                "one that no file describes",
            );
            let is_plain = |name: &str| name.len() == 2 * "thing 165".len();
            cover(
                lent.iter().any(|(name, ..)| !is_plain(name)),
                "one is special",
            );
            cover(
                *is_chaos && case.begs[..nth].contains(&(*who, true)),
                "somebody begs twice",
            );
        }
    });
}
