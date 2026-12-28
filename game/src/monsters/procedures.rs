//! The assignments from `mob_specials` in spec_assign.c and what they give a new monster.
//! Repeated assignments count once. Only a kind with the special flag can have one.
//! Shops supply the keeper procedure separately.

use crate::class::Class;
use crate::commands::Whose;
use crate::random::Random;
use crate::spells::working::Magic;
use crate::world::flags::MonsterFlags;
use crate::world::live::{CharacterId, Gone, Here, Kind, World};
use crate::world::number::MonsterNumber;
use crate::{shapes, shops};

use super::abilities::{self, Start, begins, table};
use super::{Procedure, guards, habits, labyrinth, scavengers, thieves, wraiths};
use Compiled::*;

const GATE: i32 = MonsterNumber::GATE.0;

macro_rules! procedures {
    ($($name:ident { $($kind:pat_param),+ })*) => {
        /// They have the names of the server, but for how these are written.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Compiled {
            /// Of everybody who keeps a shop, whatever else the list says of their kind.
            ShopKeeper,
            $($name,)*
        }

        impl Compiled {
            pub const ALL: &[Compiled] = &[ShopKeeper, $($name),*];

            // Adding a procedure without giving it a turn fails at compile time.
            fn turn(self) -> Turn {
                match self {
                    ShopKeeper => {
                        const KEEPER: Turn = turn_of(ShopKeeper).expect("a turn for the keeper");
                        KEEPER
                    }
                    $($name => {
                        const THIS: Turn = turn_of($name).expect(concat!("a turn for ", stringify!($name)));
                        THIS
                    })*
                }
            }
        }

        /// What the list says of this kind, also for one that keeps a shop. Of a kind that is in two lines
        /// the first one counts, and the compiler warns of the other.
        pub const fn listed(MonsterNumber(kind): MonsterNumber) -> Option<Compiled> {
            Some(match kind {
                $($($kind)|+ => $name,)*
                _ => return None,
            })
        }
    };
}

/// Whether the game should try this monster's procedure. A monster can
/// still have the flag when assignment was suppressed. Keep the flag then.
pub fn asked(world: &World, who: CharacterId) -> bool {
    world.has_specials()
        && world
            .character(who)
            .is_some_and(|one| one.traits().flags.has(MonsterFlags::SPEC))
}

/// What this monster has, or a player in the shape of one. The server asks for it only while its flags say
/// that it has one.
pub fn of(world: &World, who: CharacterId) -> Option<Compiled> {
    Some(assigned(world, who)?.1)
}

/// The kind and what it does belong to the same entry.
pub(super) fn assigned(world: &World, who: CharacterId) -> Option<(MonsterNumber, Compiled)> {
    let Kind::Monster(kind) = world.character(who)?.kind() else {
        return None;
    };
    Some((kind, of_kind(world, who, kind)?))
}

fn of_kind(world: &World, who: CharacterId, kind: MonsterNumber) -> Option<Compiled> {
    if !world.has_specials() || world.numbered_monster(who) != Some(kind) {
        return None;
    }
    // parse_mobile clears the assignment if the kind lacks ACT_SPEC. The
    // flags on an individual monster can change after it enters the world.
    let entry = world.character(who)?.monster_entry()?;
    let flags = world.monster_kinds().find(entry)?.flags;
    if !flags.has(MonsterFlags::SPEC) {
        return None;
    }
    match shops::kept_by(world, who) {
        Some(_) => Some(ShopKeeper),
        None => listed(kind),
    }
}

/// The number that `stat` reports as `act_ptr`. A keeper begins with 1. For a search
/// the old field holds the address of a record instead. No address goes on the sheet.
pub fn action_number(world: &World, who: CharacterId) -> Option<i32> {
    world.duty_number(who, of(world, who) == Some(ShopKeeper))
}

/// A new monster gets what its procedure gives it: `SPEC_INIT`. What a keeper sells is not here but in
/// [`opens`](crate::newcomers::opens).
pub fn start(world: &mut World, who: CharacterId) {
    if let Some((kind, procedure)) = assigned(world, who)
        && let Some(start) = start_of(procedure, kind)
    {
        begins(world, who, start);
    }
}

/// What remains after a procedure has had its own chance to act first.
const fn ordinary(procedure: Compiled) -> Compiled {
    match procedure {
        TyrsisMagician => MagicUser2,
        RivendellGuard => PaladinGuildmasters,
        Golgar => MagicUser,
        Shaman => GenericCleric,
        RepairGuy => GenericWarrior,
        BountyHunter => AlkianWarrior,
        _ => procedure,
    }
}

// Most turns come from the three tables. Only the ones with their own
// code below need a name here. The match in turn must cover every name.
macro_rules! turns {
    ($($name:ident)+) => {
        enum Turn {
            Abilities(&'static abilities::Abilities),
            Habit(habits::Habit),
            Guard(guards::Guard),
            Wait(fn(Here) -> Procedure),
            $($name,)+
        }

        const fn turn_of(procedure: Compiled) -> Option<Turn> {
            let procedure = ordinary(procedure);
            if let Some(table) = table::of(procedure) {
                return Some(Turn::Abilities(table));
            }
            if let Some(habit) = habits::of(procedure) {
                return Some(Turn::Habit(habit));
            }
            if let Some(guard) = guards::of(procedure) {
                return Some(Turn::Guard(guard));
            }
            Some(match procedure {
                // These wait for a command. Some take the whole turn even then.
                AstralPool | AvatarMallune | Blocker | LiquidProc | MobHeroRing
                | MonkGuildmasters | PracticeMaster | ShifterGuildmasters | Tormentor => {
                    Turn::Wait(Procedure::GoesOn)
                }
                AllClasses | GenericShifter => Turn::Wait(Procedure::Everything),
                $($name => Turn::$name,)+
                _ => return None,
            })
        }
    };
}

turns! {
    Aggressive BreathWeapon CocoonProc DeliveryBeast DeliveryElf DungeonMaster Fido Flame
    GateProc Ghostsoldier Herohunter Jabberwocky Janitor Jugglernaut Keystone Lattimore
    LoneTroll MagicUser Mayor Mindflayer NudgeNudge Regenerator Replicant Ringwraith
    RustMonster StatTeller TempleLabrynthLiar TempleLabrynthSentry Thief Trapper Trogcook Troguard
}

/// What one turn can ask of the rest of the game.
pub trait Scene:
    abilities::Scene
    + crate::socials::Acting
    + crate::carrying::Scene
    + crate::fight::Cursed
    + crate::fight::WithoutKiller
    + crate::skills::Played
    + crate::following::Obeying
    + crate::hunt::Walks
    + crate::speech::Speaking
    + crate::calendar::Daytime
    + crate::giving::Scene
{
}

/// Every thirty pulses in peace and in each round of a fight. Missing means the
/// monster has the flag but its kind has no assignment in this world.
pub fn turn(scene: &mut impl Scene, kind: MonsterNumber) -> Result<Procedure, Gone> {
    let selected = of_kind(scene.world(), scene.player(), kind);
    perform(scene, kind, selected)
}

/// Only the driver calls a procedure on a body of another kind.
pub trait Driver: Scene {}

/// Like turns in drive/spells.c, choose the procedure directly from mob_specials.
/// The actor keeps its own body, abilities and place in the world.
pub fn as_listed(scene: &mut impl Driver, kind: MonsterNumber) -> Result<Procedure, Gone> {
    perform(scene, kind, listed(kind))
}

fn perform(
    scene: &mut impl Scene,
    kind: MonsterNumber,
    selected: Option<Compiled>,
) -> Result<Procedure, Gone> {
    let who = scene.player();
    let Some(procedure) = selected else {
        return Ok(Procedure::Missing);
    };
    match procedure {
        TyrsisMagician => {
            // Before checking whether it can cast. The ordinary command
            // can still fail, or there can be no ball. Either takes the turn.
            if scene.world().opponent(who).is_some() && scene.random().number(0, 1) != 0 {
                scene.does(who, b"use ball", Whose::HANDED_ON);
                return scene.world().still_there(who).map(Procedure::Everything);
            }
        }
        RivendellGuard => {
            if scene.world().opponent(who).is_none()
                && let Some(result) = guards::attacks_evil(scene, who)
            {
                return result;
            }
        }
        Golgar => {
            if let Some(done) = super::trogs::visits(scene, who) {
                return done;
            }
        }
        Shaman => {
            if super::trogs::calls(scene, who) {
                return scene.world().still_there(who).map(Procedure::Everything);
            }
        }
        BountyHunter => {
            if scene.world().opponent(who).is_none()
                && let Some(result) = guards::bounty(scene, who)
            {
                return result;
            }
        }
        _ => {}
    }
    match at_post(procedure, kind).turn() {
        Turn::Abilities(table) => abilities::turn(scene, who, table),
        Turn::Habit(habit) => habits::turn(scene, who, habit),
        Turn::Guard(guard) => guards::turn(scene, who, &guard),
        Turn::Wait(does) => scene.world().still_there(who).map(does),
        Turn::Aggressive => super::prey::ambush(scene, who),
        Turn::BreathWeapon => breath_weapon(scene, who),
        Turn::Mindflayer => {
            use crate::skills::{Skill, feats};
            use rules::position::Position;
            let world = scene.world();
            if !world.is_awake(who)
                || world.opponent(who).is_none()
                || world
                    .character(who)
                    .ok_or(Gone)?
                    .life()
                    .position()
                    .is_below(Position::Fighting)
            {
                return world.still_there(who).map(Procedure::GoesOn);
            }
            const _: () = assert!(feats::feat(Skill::Blast).is_some());
            let Some(borrowed) = scene.world_mut().for_blast(who) else {
                return scene.world().still_there(who).map(Procedure::GoesOn);
            };
            let tried = if scene
                .world()
                .skill_of(who, Skill::Blast)
                .unwrap_or_default()
                != 0
            {
                feats::uses(scene, Skill::Blast, b"")
            } else {
                Ok(())
            };
            borrowed.gives_back(scene.world_mut());
            debug_assert!(tried.is_ok(), "blast has a feat");
            scene.world().still_there(who).map(Procedure::Everything)
        }
        Turn::Mayor => super::mayor::turn(scene, who),
        Turn::DeliveryElf => super::delivery::elf(scene, who),
        Turn::DeliveryBeast => super::delivery::beast(scene, who),
        Turn::Fido => scavengers::turn(scene, who),
        Turn::GateProc => crate::gateways::gates::turn(scene, who),
        Turn::RustMonster => scavengers::rusts(scene, who),
        Turn::MagicUser => super::mage::turn(scene),
        Turn::Troguard => guards::cave(scene),
        Turn::Ghostsoldier => guards::outpost::soldier(scene),
        Turn::Keystone => guards::outpost::captain(scene),
        Turn::Lattimore => super::lattimore::turn(scene, who),
        Turn::NudgeNudge => super::nudge::turn(scene, who),
        Turn::Trapper => super::trapper::turn(scene, who),
        Turn::Trogcook => super::trogs::cooks(scene, who),
        Turn::Flame | Turn::Jabberwocky => {
            use rules::position::Position;
            if scene.world().opponent(who).is_none() {
                return scene.world().still_there(who).map(Procedure::GoesOn);
            }
            let position = scene.world().character(who).ok_or(Gone)?.life().position();
            if position.is_above(Position::Stunned) && position.is_below(Position::Fighting) {
                crate::fight::gets_up(scene, who);
            } else {
                super::fighter::fights(scene);
            }
            scene.world().still_there(who).map(Procedure::Everything)
        }
        Turn::DungeonMaster => super::dungeon::turn(scene, who, kind),
        Turn::Herohunter => wraiths::turn(scene, who),
        Turn::Jugglernaut => super::juggling::turn(scene, who),
        Turn::Ringwraith => wraiths::one_ring(scene, who),
        Turn::Janitor => scavengers::janitor(scene, who),
        Turn::LoneTroll => scavengers::troll(scene, who),
        Turn::StatTeller => super::palm::turn(scene, who),
        Turn::TempleLabrynthLiar => labyrinth::liar(scene, who),
        Turn::TempleLabrynthSentry => labyrinth::sentry(scene, who),
        Turn::Thief => thieves::turn(scene, who),
        Turn::Regenerator => super::recovering::regenerates(scene, who),
        Turn::Replicant => super::recovering::splits(scene, who),
        Turn::CocoonProc => {
            shapes::regenerates(scene, who);
            scene.world().still_there(who).map(Procedure::Everything)
        }
    }
}

/// BreathWeapon in spec_breath.c. In a fight the turn is taken even if there is
/// no power to breathe or not enough mana to use it.
fn breath_weapon(scene: &mut impl Magic, who: CharacterId) -> Result<Procedure, Gone> {
    if scene.world().opponent(who).is_none() {
        return scene.world().still_there(who).map(Procedure::GoesOn);
    }
    crate::spells::breathe(scene, who, b"");
    scene.world().still_there(who).map(Procedure::Everything)
}

/// A guild guard takes the abilities of the post it guards, both at
/// creation and on its turn. The hound of Hades has no such abilities.
fn at_post(procedure: Compiled, kind: MonsterNumber) -> Compiled {
    match procedure {
        Blocker => super::blockers::fights_as(kind),
        _ => procedure,
    }
}

fn start_of(procedure: Compiled, kind: MonsterNumber) -> Option<Start> {
    use Class::*;
    let begins_as = match procedure {
        // These have something else to do, and besides that they are as those.
        ShopKeeper | Receptionist | Cityguard | SultanGuard | MordGuard | Ringwraith => {
            GenericWarrior
        }
        RivendellGuard => GenericPaladin,
        RepairGuy | BountyHunter => ordinary(procedure),
        _ => at_post(procedure, kind),
    };
    let all = &[
        Mage,
        Cleric,
        Warrior,
        Psionicist,
        Druid,
        Bard,
        Monk,
        Shifter,
        Ranger,
        Class::Thief,
        Paladin,
    ];
    match table::of(begins_as) {
        Some(table) => Some(table.start),
        None if matches!(procedure, GenericShifter) => Some(Start::new(500, 500, &[Shifter])),
        None if matches!(procedure, AllClasses) => Some(Start::new(100, 100, all)),
        None => None,
    }
}

procedures! {
    Acidcaster { 146, 170, 32056, 32121, 32213 }
    Aggressive { 6610, 6644 }
    AirElemental { 13, 3563, 3647, 16690 }
    AlkianDemonspawn { 32229, 32436, 32445..=32446 }
    AlkianFetch { 153, 23066, 32222, 32224, 32228, 32437, 32448, 32578 }
    AlkianHolly { 32227, 32444 }
    AlkianMaster { 32218..=32219, 32234..=32236, 32241, 32440, 32442, 32447, 32451 }
    AlkianUndertaker { 155, 176, 5402, 23065, 32047, 32206, 32452 }
    AlkianWarrior {
        140..=141, 342, 32210, 32220, 32223, 32230..=32231, 32237, 32433..=32434, 32438..=32439,
        32443, 32449..=32450, 32453, 32455
    }
    AllClasses { 5404, 5409..=5411, 5423..=5424, 5430, 5446, 6828 }
    AstralBeholder {
        148, 321, 324, 351, 355, 359, 1180, 3270, 3280, 3505, 4126, 5408, 6624, 7639, 8008, 8516,
        8522, 21019, 23068, 25000, 29713, 30053, 30205, 30300, 30443, 31552, 31558, 31560, 31564,
        32024, 32117
    }
    AstralPool { 7600..=7614 }
    AstralRanger {
        1166, 1175, 1184, 2921, 2934..=2935, 3075, 3078,
        3080, 3082, 3160, 3266, 3275, 3284, 3300..=3301,
        3303, 3308, 3869, 4130, 5406, 5433, 7627, 7637, 8518, 8525, 9105, 10065, 13787,
        21016..=21017, 29523, 29706, 29716, 29733, 30000, 30006, 30030, 30439, 31537, 31554
    }
    AstralSpy { 5412 }
    AvatarMallune { 18652 }
    BardGuildmasters { 29 }
    Blink { 232, 1162, 7629, 7635, 15838, 20007, 20009, 30302 }
    Blocker { 1172, 3024..=3032, 13757, 18206..=18213, 25017, 25139..=25146, 32200 }
    BountyHunter { 12010..=12014 }
    BreathWeapon {
        145, 171, 230, 233, 243, 253, 326, 2020..=2026, 2041, 2502, 3670, 5005, 5405, 6112, 6609,
        6642, 7040, 8509, 8513, 9217, 9418..=9419, 10062..=10063, 13719, 13726, 16620, 20002,
        20016..=20017, 21020..=21021, 23071, 25009, 25504, 29710, 30032..=30035, 30301, 30303,
        30455, 31544, 31730..=31731, 31733, 32032, 32309, 32313
    }
    CarrionCrawler { 251, 6245, 9213 }
    Cityguard { 3060, 3067, 3069, 31700, 31702, 31734 }
    ClericGuildmasters { 31, 35, 3021 }
    CocoonProc { 29902 }
    Coldcaster {
        2919, 6625, 10754, 21146, 30304, 30433, 30438, 31907..=31908, 32026, 32122, 32212, 32312,
        32454
    }
    DeepWarrior { 32574..=32575 }
    DeliveryBeast { 1493 }
    DeliveryElf { 1495 }
    DruidGuildmasters { 38, 42, 48 }
    DungeonMaster { 20..=28 }
    EarthElemental { 12, 325, 10701, 10713, 10752, 16692, 31543 }
    Eleccaster { 5109, 13784, 21132, 25006, 30212, 32214 }
    Energycaster { 32114, 32215 }
    Fido {
        1150, 3066, 3256, 3644, 6623, 7633..=7634, 8030, 8514, 9008, 9525, 10702, 10756, 10759,
        15807, 16106, 18217, 29510..=29511, 29794, 30040, 30420..=30421, 30469, 31009, 31506, 31565,
        32305
    }
    Firecaster {
        2918, 5010, 8519, 10755, 13779, 13789, 23064, 23067, 23075, 25008, 25506, 30211,
        30424..=30425, 30429..=30431, 30467, 31010, 32015, 32111, 32211
    }
    FireElemental { 10, 16694, 23062, 32120 }
    Flame { 1472 }
    GateProc { GATE }
    GenericAlkian {
        159, 164, 166, 5443, 23074, 32202, 32204..=32205, 32225, 32233, 32238, 32432, 32572, 32581
    }
    GenericCleric { 161, 343, 3167, 32057..=32058, 32217, 32240 }
    GenericDruid {
        152, 178, 323, 780, 1155, 2230, 2507..=2508, 2924, 3162, 3264, 3641, 3685, 5215,
        6110..=6111, 8013, 8704..=8706, 16124, 25011, 29707, 31008, 31523..=31524, 31526, 31708,
        31724, 32005, 32311
    }
    GenericMage {
        174, 257, 320, 333, 349..=350, 1000, 1504..=1508, 1510, 1514..=1518, 1520..=1534,
        1536..=1538, 1540..=1541, 1548..=1549, 1552..=1554, 1556..=1557, 1559..=1560, 1562, 1564,
        2003, 2706, 2711, 2723..=2727, 2730, 2928, 3000, 3042, 3161, 3562,
        3600, 3605, 3631, 3640, 3655..=3656, 3679..=3680, 3699, 4100,
        4133..=4134, 4204, 5103, 5200, 5217, 5407, 5417, 5442, 6615, 7041, 7632, 7636, 8025, 8507,
        8523, 9432, 13806, 15805, 15813, 15820..=15821,
        16014, 16108, 16112, 16118, 16201, 16211, 16610,
        18200, 20014, 20111, 21006, 23051, 23063, 25508, 25604, 29504, 29712, 29771, 29787, 30038,
        30305, 30309, 31014, 31508..=31510, 31709, 32003, 32018, 32113
    }
    GenericPaladin {
        160, 179, 2227, 3072..=3074, 3208..=3209, 3262, 3639, 3844, 5213, 7009, 8024, 8530, 16027,
        16110, 29700, 31505, 31516, 31545..=31546, 31549, 31561, 31703, 32045, 32055, 32300
    }
    GenericPsi {
        172, 348, 787, 1179, 2226, 2925, 3258, 4128,
        5216, 5415, 7200..=7202, 7500, 7631, 8005, 8500,
        13775, 16205..=16206, 20012, 29714, 30213, 30437, 31539, 31562, 31706, 31728, 32017, 32048,
        32062, 32118, 32123, 32301, 32573
    }
    GenericRanger {
        142, 147, 149..=150, 162, 165, 169, 175, 346, 353, 358,
        536, 541, 2231, 2500, 3034, 3081, 3169, 3251, 3268,
        4135, 5214, 5400, 6801..=6809, 6812..=6815, 6817, 6821..=6827, 8505..=8506, 10060, 10073,
        13769, 23061, 23069, 29509, 32039, 32043..=32044, 32046, 32049..=32052, 32059,
        32108..=32110, 32115, 32124, 32201, 32208, 32221, 32441, 32571, 32577
    }
    GenericShifter { 5432 }
    GenericThief {
        1, 241, 329, 1164, 2232, 3044, 3603, 3630, 3638,
        3649, 3659, 4127, 4131..=4132, 5000..=5001, 5218,
        6225, 6234, 8019, 9101, 9104, 9405, 9503, 9510..=9512, 9516, 9519..=9521, 9523..=9524,
        13797, 16006..=16008, 16109, 16113, 18224, 19209..=19210, 29503, 30210, 31705,
        32415..=32416, 32418..=32422, 32424..=32425, 32427..=32429, 32580
    }
    GenericWarrior {
        156..=157, 163, 177, 211, 220, 226, 247, 261, 327, 533..=535, 537..=538, 549, 551..=552,
        555, 582, 722, 1157, 1169..=1170, 1173, 1181, 1185, 1404, 1460, 1499, 1713, 2040, 2206,
        2208..=2209, 2211..=2212, 2217..=2221, 2223..=2225, 2233, 2503, 2506, 2705, 2708..=2710,
        2712..=2714, 2716, 2903..=2904, 2908..=2909, 2913, 2916..=2917, 2922..=2923, 2926, 2929,
        2933, 3003..=3004, 3040, 3045, 3063, 3140..=3141, 3163..=3166,
        3168, 3250, 3253..=3254, 3257, 3259, 3263, 3265, 3267,
        3269, 3271..=3274, 3276..=3279, 3283, 3285..=3286, 3553..=3554, 3556..=3558, 3560..=3561,
        3571, 3602, 3632, 3650, 3653, 3658, 3698, 3836..=3837, 3841..=3843, 3847, 3849, 4050..=4051,
        4106, 4201..=4202, 4205..=4207, 5007..=5008, 5102, 5105..=5106, 5211, 5403, 5413, 5416,
        5422, 5425, 5428..=5429, 5437, 5440..=5441, 5444, 5447, 6202, 6205, 6207, 6228..=6231, 6233,
        6238..=6239, 6242, 6500, 6604..=6606, 6619, 8003,
        8009, 8018, 8023, 8029, 8032, 8034, 8501, 8510, 8515,
        8520..=8521, 9206, 9401, 9404, 9408, 9413, 9426, 9429, 9502, 9507, 9513, 9515, 9522, 10055,
        10058, 10080, 10212, 10700, 10705, 10707, 10753, 11001, 11007, 13706, 13711, 13713..=13714,
        13722..=13723, 13762, 13793, 13795, 13813, 13846, 15792, 15819, 15822, 15829, 15846..=15848,
        15852, 16001, 16016, 16022, 16034..=16035, 16100, 16107,
        16111, 16116..=16117, 16214..=16215, 16217, 16631,
        16660, 16670, 16680, 16706, 16910, 18203, 18214, 18218, 18221, 20011, 21110, 21113, 21117,
        21135, 21142, 23050, 23054, 23057..=23058, 23060, 23070, 25001, 25004, 25014, 25501..=25502,
        25603, 25605, 25607, 29500, 29502, 29507, 29516..=29518, 29703..=29705, 29711, 29715, 29717,
        29758, 29772, 29775, 30003..=30004, 30036, 30112, 30208, 30306, 30308, 30412, 30417, 30422,
        30426..=30428, 30436, 30440..=30442, 30446, 30448..=30449, 30451, 30457..=30458, 30461,
        30465..=30466, 31005, 31013, 31513, 31517, 31519..=31520, 31527, 31532, 31534..=31535,
        31540..=31541, 31570, 31704, 31707, 31710, 31713,
        31717..=31723, 31725..=31727, 31901, 31903,
        31905..=31906, 32000..=32002, 32203, 32207, 32302..=32303, 32417, 32423, 32426, 32430,
        32435, 32579
    }
    Ghostsoldier { 21138..=21139 }
    Ghoul {
        223, 236, 1161, 3853..=3856, 3860, 4208, 5303, 9209, 16704, 20105, 20115, 29701..=29702,
        30201..=30202, 30207, 30408..=30411, 30413..=30415, 31001, 31007, 31550..=31551, 31904,
        32308
    }
    GithyankiKnight {
        144, 154, 581, 1159, 1176, 1183, 1563, 3076..=3077, 3079, 3252, 3260, 3288, 3307, 3840,
        6601..=6602, 6620, 6622, 7628, 8524, 10078, 13771, 23072..=23073, 25013, 29524, 29709,
        29723, 30200, 30400, 30450, 30459, 31006, 31525, 31536, 31548, 31557, 31701, 31910, 32112,
        32119, 32306
    }
    GithyankiMage {
        158, 173, 322, 1163, 1174, 1807..=1808, 2728,
        3282, 3304, 4129, 5401, 5414, 5421, 5426..=5427,
        5435..=5436, 5439, 6616, 7625, 8007, 8707, 30402..=30403, 30447, 31555, 31559, 32013, 32310
    }
    Golgar { super::trogs::GOLGAR }
    Herohunter { 3207 }
    Jabberwocky { 1470 }
    Janitor { 3061, 6608, 8027, 18216, 29508 }
    Jugglernaut { 1428 }
    Keystone { 21140 }
    Lattimore { 21141 }
    LiquidProc { 29901 }
    LoneTroll { 753..=755, 6621, 16707, 31521 }
    MageGuildmasters { 30, 34, 3020 }
    MagicUser { 2228, 30052, 30110, 32239 }
    MagicUser2 { 344..=345, 352, 32209, 32232 }
    Mayor { 3143 }
    Mindflayer { 32226 }
    MobHeroRing { 3206 }
    MonkGuildmasters { 180..=182, 8049 }
    MordGuard { 18222..=18223 }
    Nightmare {
        139, 143, 167, 1165, 1178, 3281, 3302, 3305..=3306, 5431, 5445, 10081, 29708, 29797,
        30001..=30002, 30007, 30031, 30206, 30307, 30453, 30471, 31099, 31522, 31556, 31563, 32307
    }
    NudgeNudge { 15102 }
    OldGenericCleric {
        168, 234, 335, 347, 360, 786, 790, 1171, 1177,
        2004, 2210, 2229, 2907, 2999, 3016, 3043, 3255,
        3261, 3400, 3564, 3601, 3629, 3657, 3681, 3838,
        4136, 4203, 5014, 5104, 5107..=5108, 5212, 5560,
        6816, 7042, 7626, 7630, 7638, 8031, 9208, 9403, 9427, 13766, 15815, 15844, 16021, 16114,
        16216, 16640, 16650, 18204, 19206, 20015, 23056, 23059, 25503, 25505, 29505, 29515, 29718,
        30203..=30204, 30214, 30444, 31004, 31542, 31711, 31729, 31732, 32004, 32016, 32304, 32314,
        32576
    }
    PaladinGuildmasters { 39, 44, 47 }
    Poisoncaster { 151, 32031, 32116, 32216 }
    PossessionMob { 666 }
    PracticeMaster { 699 }
    PsiGuildmasters { 40, 45, 49 }
    RangerGuildmasters { 41, 43, 46 }
    Receptionist { 450, 3005, 3604, 6811, 8002, 11016, 16122, 18205, 32582 }
    Regenerator { 8508 }
    RepairGuy { 3070..=3071 }
    Replicant { 8517, 31500, 31511 }
    Ringwraith { 2 }
    RivendellGandalf { 791, 31003 }
    RivendellGuard { 776, 25100..=25101 }
    RustMonster { 5308, 13765, 31547 }
    Shadow { 239, 1500, 31501 }
    Shaman { 21122 }
    ShifterGuildmasters { 29800..=29802 }
    Snake {
        210, 227, 240, 248..=250, 1160, 2910, 2912, 3559, 4000..=4001, 4053, 4102, 5002..=5003,
        6113..=6114, 7006, 8026, 9000..=9001, 9014..=9015, 9021, 9431, 9435, 10072, 13816, 16020,
        19208, 20003, 20006, 20010, 21101, 21136, 25007, 29519, 29521, 30037, 30039, 31002,
        31011..=31012, 31507, 31512, 31538, 31712, 31902, 32006
    }
    StatTeller { 16105 }
    SultanGuard { 3661..=3662, 3682 }
    TempleLabrynthLiar { 10900..=10901 }
    TempleLabrynthSentry { 10902 }
    Thief {
        2703, 3504, 3635, 4103, 6613, 6810, 8001, 8532, 9102, 9500, 9514, 16023, 30401, 30404, 31533
    }
    ThiefGuildmasters { 32, 36, 3022 }
    Tormentor { 3 }
    Trapper { 21112 }
    Trogcook { 21121 }
    Troguard { 21114, 21123, 21144 }
    TyrsisMagician { 2719 }
    Vampire { 25002 }
    WarriorGuildmasters { 33, 37, 3023 }
    WaterElemental { 11, 546, 10075, 16696, 25010, 31567 }
    WebSlinger { 21111 }
}
