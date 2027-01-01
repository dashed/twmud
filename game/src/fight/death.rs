//! What comes of a death, whatever somebody died of: what the others hear of it, the corpse, and the
//! way out of the game. `die`, `raw_kill`, `arena_die`, `death_cry` and `make_corpse` in fight.c.
//!
//! Who has died is for the [`World`] to say. Each step here costs what the one before gives, so it
//! comes once for each death: see [`life`](crate::world::live::life).

use crate::channels::log::all_gods_read;
use rules::life::Living;
use rules::position::Position;

use super::damage::name_of;
use super::{Most, begin, stop, stop_all};
use crate::calendar::UnixTime;
use crate::decay::{How, Origin};
use crate::effects::race;
use crate::following;
use crate::leaving::{self, Leaver};
use crate::moment::WhileDying;
use crate::morgue;
use crate::movement::come_into;
use crate::newcomers::{self, Finish, Making, Parts};
use crate::player::saving::{IN_THE_GAME, Saving, keep, save};
use crate::random::Random;
use crate::recovery;
use crate::rent::Rates;
use crate::save::InFile;
use crate::session::Account;
use crate::skills::Skill;
use crate::spells::working::{Goal, Source, Working};
use crate::spells::{dispel_all, together};
use crate::telling::{Act, Line, Stage, Telling, To};
use crate::world::code::ItemKind;
use crate::world::flags::{DoorFlags, ItemFlags, RoomFlags, WearFlags};
use crate::world::live::life::{AtHome, LaidOut, Lost};
use crate::world::live::{
    Back, Character, CharacterId, Condition, Item, ItemId, Kind, Place, Remains, Rent, RoomId,
    Settled, World,
};
use crate::world::making;
use crate::world::number::{Direction, ItemNumber, RoomNumber};
use crate::zones::{self, Sweeps};

/// What a death asks of the rest of the game. Each belongs to the part that is named.
pub trait Dying: Making + Saving + Sweeps + crate::actions::FileLog {
    // Programs.

    /// The program of the zone for a player who dies there: `zprog_death_trigger`. True if they are to
    /// lose nothing, as in an arena: only for a 1, and no other number that a program gives back. No
    /// program takes a player out of the game who is dying.
    fn spares(&mut self, during: &WhileDying<'_>) -> bool;
    /// The shape hears its last followers before the player leaves it.
    fn parts_during(&mut self, body: CharacterId, during: &WhileDying<'_>);
    /// The one for a player who has died in an arena, and lives again: `zprog_arena_trigger`. True if
    /// it has seen to them, for any number but 0. They may have left the game after it.
    fn sees_to(&mut self, who: CharacterId) -> bool;

    // Players.

    /// They see what is there: `do_look`.
    fn looks(&mut self, who: CharacterId);
    fn most(&self, who: CharacterId) -> Most;
    /// The client of a player hears that they died, and in which room: `gmcp_died`.
    fn hears_of_it(&mut self, who: CharacterId);
    /// They are out of the game, and whoever played them is at the menu, with this account. For a monster
    /// nothing was saved.
    fn has_left(&mut self, who: CharacterId, account: Option<Account>);

    // Items.

    /// It is gone after so many hours: [`decay::begin`](crate::decay::begin).
    fn rots(&mut self, item: ItemId, origin: Origin, hours: i32);
    /// The corpse of a player who died in this room outlives a crash: `savecorpse`.
    fn keeps_a_copy(&mut self, who: CharacterId, corpse: ItemId, died_in: Option<RoomId>);
}

/// In these rooms, a shape goes on after a death, if they are an arena now.
const SHAPES_GO_ON: std::ops::RangeInclusive<i64> = 33300..=33399;

pub(crate) const HEAD: ItemNumber = ItemNumber(15);

/// The third value of a corpse and of a piece of one: `NPC_CORPSE` and `PC_CORPSE`.
pub(super) const OF_A_MONSTER: i32 = 1;
pub(crate) const OF_A_PLAYER: i32 = 2;
/// The fourth value of a head: `HEAD_ITEM`.
const A_HEAD: i32 = 6;

/// `MAX_NPC_CORPSE_TIME`, `MAX_PC_CORPSE_TIME` and `MAX_HEAD_TIME`
pub(super) const HOURS_OF_A_MONSTER: i32 = 5;
const HOURS_OF_A_PLAYER: i32 = 144;
const HOURS_OF_A_HEAD: i32 = 10;

/// Nobody is hungry or thirsty after a death, whatever number they had before.
const SATED: i32 = 24;

/// Somebody has died, and whoever killed them has what they get for it: `die`. In an arena, a player
/// loses nothing and wakes up at the portal. Everybody else leaves the game, and what this gives back:
/// a corpse with all that they had, which may lie elsewhere than they died.
pub fn dies(scene: &mut impl Dying, death: Settled) -> Option<ItemId> {
    super::too_few(scene, usize::from(death.stopped_at_zero()));
    let died = death.who();
    let world = scene.world();
    let plays = is_player(world, world.who_is(died));
    scene.world_mut().drops_unkept(died);
    let death = match goes_on_as_a_shape(scene.world(), died) {
        true => death,
        false => comes_home(scene, death).spared(),
    };
    let who = death.who();
    let is_spared = is_player(scene.world(), who) && scene.spares(&WhileDying::from_speech(&death));
    let world = scene.world();
    let is_murdered = death.is_for_the_morgue() && world.is_free_for_all();
    if is_spared || plays && (is_arena(world, who) || is_murdered) {
        lives_again(scene, death);
        None
    } else {
        is_gone(scene, death)
    }
}

pub(super) fn is_player(world: &World, who: CharacterId) -> bool {
    world.character(who).is_some_and(|who| who.is_player())
}

pub(super) fn is_arena(world: &World, who: CharacterId) -> bool {
    let room = world.room_of(who).and_then(|room| world.room(room));
    room.is_some_and(|room| room.flags.has(RoomFlags::ARENA))
}

fn goes_on_as_a_shape(world: &World, who: CharacterId) -> bool {
    let room = world.room_of(who).and_then(|room| world.room(room));
    is_arena(world, who) && room.is_some_and(|room| SHAPES_GO_ON.contains(&room.number().0))
}

/// Whoever died in a shape is in their own body: `back_to_go`. Whoever follows the shape or fights it
/// does so no longer.
fn comes_home(scene: &mut impl Dying, death: Settled) -> AtHome {
    shape_parts(scene, death.who(), Some(&WhileDying::from_speech(&death)));
    let (death, back) = scene.world_mut().comes_home(death);
    shape_is_gone(scene, back);
    death
}

fn shape_parts(scene: &mut impl Dying, who: CharacterId, during: Option<&WhileDying<'_>>) {
    let world = scene.world();
    let body = world.body_of(world.who_is(who));
    if world.character(body).is_some_and(|is| is.is_shape()) {
        match during {
            Some(words) => scene.parts_during(body, words),
            None => following::part(scene, body),
        }
        // Naming the waiting body leaves it where it is.
        if body == who {
            zones::comes_from_storage(scene, body, |_, _| ());
        }
    }
}

/// Whoever fought the shape has nobody to fight.
fn shape_is_gone(scene: &mut impl Dying, back: Option<Back>) {
    if let Some(from) = back.and_then(|back| back.from) {
        if let Some(entered) = from.entered {
            scene.arrived(entered);
        }
        stop_all(scene, from.left.ends);
    }
}

/// `arena_die`
fn lives_again(scene: &mut impl Dying, death: Settled) {
    let who = death.who();
    fights_no_more(scene, who);
    cries(scene, who);
    end_all_of(
        scene.world_mut(),
        who,
        &[Skill::Blindness, Skill::Paralyze, Skill::Poison],
    );
    scene.world_mut().revive(death);
    let is_seen_to = is_player(scene.world(), who) && scene.sees_to(who);
    if scene.world().character(who).is_none() {
        return;
    }
    if is_seen_to {
        save(scene, who, false);
        return;
    }
    everything_ends(scene, who);
    let world = scene.world_mut();
    world.has_hit_points(who, Living::nearest(1, 1));
    is_taken_to(scene, who, RoomNumber::PORTAL);
    scene.tell(who, MAN_IN_BLACK);
    scene.looks(who);
    save(scene, who, false);
}

const MAN_IN_BLACK: &str = "\n\r\
    Your soul drifts away from your body, letting you watch the last breath\n\r\
    before you die.\n\r\n\r\
    A man in black appears before you and flips though a large stack of papers.\n\r\
    Death says, 'Hm... you don't appear on any of my lists.  I'm afraid you will\n\r\
    just have to make another appointment.'\r\n\r\n";

/// They lose what a death costs, and leave the game.
fn is_gone(scene: &mut impl Dying, death: Settled) -> Option<ItemId> {
    let death = comes_home(scene, death);
    let lost = scene.world_mut().loses_by_dying(death);
    leaves_all(scene, lost)
}

/// A god has ended them with a word. They lose nothing but what they carry, no arena and no program
/// saves them, and what nobody can rent with is in the corpse, too.
pub fn is_slain(scene: &mut impl Dying, death: Settled) -> Option<ItemId> {
    super::too_few(scene, usize::from(death.stopped_at_zero()));
    let death = comes_home(scene, death);
    let lost = scene.world_mut().loses_nothing(death);
    leaves_all(scene, lost)
}

/// Fido finds a zombie. It is taken out together with the spells and
/// fights that end with it. All that it had goes in what remains of it,
/// also what a player could never rent with. No death cry or reward.
pub(crate) fn extract_with_remains(scene: &mut impl Making, who: CharacterId) {
    if scene.world().may_be_taken(who).is_err() {
        return;
    }
    if scene.world().opponent(who).is_some() {
        stop(scene, who);
    }
    let Parts { world, random, .. } = scene.parts();
    let Some(remains) = corpse_of(world, who, None, random) else {
        return;
    };
    let hours = HOURS_OF_A_MONSTER;
    let Ok(corpse) = world.leaves_remains(who, remains, hours, random) else {
        return;
    };
    if let Some(corpse) = corpse {
        let begins = crate::decay::begin(corpse, How::Rots, hours, world);
        debug_assert!(begins, "the remains are new");
    }
    let left = leaving::leaves(scene, Leaver::Monster(who));
    debug_assert!(
        left.is_ok(),
        "it could leave and nobody has acted in between"
    );
}

/// All that they had is in their corpse, and they are out of the game: `raw_kill`.
fn leaves_all(scene: &mut impl Dying, lost: Lost) -> Option<ItemId> {
    let who = lost.who();
    fights_no_more(scene, who);
    cries(scene, who);
    everything_ends(scene, who);
    for sated in [Condition::Quenched, Condition::Full] {
        let world = scene.world_mut();
        let has = world.character(who).map(|who| who.conditions().of(sated));
        let lacks = SATED - i32::from(has.unwrap_or_default());
        let _ = world.gain_condition(who, sated, lacks);
    }
    let plays = is_player(scene.world(), who);
    let rent = plays.then(|| Rates::MORGUE.asks(scene.world(), who));
    let died_in = scene.world().room_of(who);
    // With all that they have on, before it is in the corpse.
    let restores = scene.world().is_chaos_night().then(|| scene.most(who));
    let (how, hours) = match plays {
        true => (How::RotsAsPlayer, HOURS_OF_A_PLAYER),
        false => (How::Rots, HOURS_OF_A_MONSTER),
    };
    let Parts { world, random, .. } = scene.parts();
    let corpse = corpse_of(world, who, rent, random)?;
    let laid = newcomers::lay_out(scene, lost, corpse, hours)?;
    if let Some(most) = restores {
        recovery::lacks_nothing(scene.world_mut(), who, most);
    }
    let corpse = laid.corpse();
    if let Some(corpse) = corpse {
        if plays {
            scene.keeps_a_copy(who, corpse, died_in);
        }
        if let Some(room) = laid.taken_to() {
            a_demon_brings(scene, corpse, room);
        }
        scene.rots(corpse, how.into(), hours);
    }
    together::all_ends(scene, who);
    leaves(scene, laid);
    corpse
}

/// A room kills somebody with whoever they ride and whoever rides them: `do_death_trap`. It takes all
/// that they have, which lies there now, and nothing else. They do not die as others do, but are out
/// of the game as they are, and come back with as many hit points as they had.
pub fn dies_in_a_trap(scene: &mut impl Dying, who: CharacterId, now: UnixTime) {
    let world = scene.world();
    let Some(room) = world.room_of(who).and_then(|room| world.room(room)) else {
        return;
    };
    let mut text = name_of(world, who);
    text.extend(format!(" hit a death trap: {}", room.number().0).as_bytes());
    all_gods_read(scene, &text);
    // Both are parted before either goes, so neither comes back to the other.
    let world = scene.world_mut();
    let mount = world.parts_with_the_mount(who);
    let rider = world.rider(who);
    if let Some(rider) = rider {
        world.parts_with_the_mount(rider);
    }
    for other in [mount, rider].into_iter().flatten() {
        dies_in_a_trap(scene, other, now);
    }

    cries(scene, who);
    let who = leaves_in_their_body(scene, who, now);
    if let Some(laid) = scene.world_mut().lay_down(who) {
        leaves(scene, laid);
    }
}

/// Whoever leaves a trap or is taken away by a meteor in a shape
/// comes from the store first. The room sees their entry.
pub(crate) fn leaves_in_their_body(
    scene: &mut impl Dying,
    who: CharacterId,
    now: UnixTime,
) -> CharacterId {
    shape_parts(scene, who, None);
    let (who, back) = scene.world_mut().come_back_to_leave(who, now);
    shape_is_gone(scene, back);
    who
}

fn a_demon_brings(scene: &mut impl Dying, corpse: ItemId, room: RoomId) {
    let Some(is) = scene.world().item(corpse) else {
        return;
    };
    let before = b"In a puff of smoke, a demon arrives with ";
    let after = b" and says, \"Here, we only need the souls.\"\n\r\
        After depositing it on the ground,  the demon leaves in a flash of light.\n\r\
        You smell the feint odor of brimstone.\n\r";
    let text = [&before[..], is.short_description.as_bytes(), after].concat();
    scene.tell_room(room, Line::Plain(&text), &[]);
}

/// `extract_dead_char`. A player whose file nobody can write has to stay: what they had is in the
/// corpse, and in their last file too.
fn leaves(scene: &mut impl Dying, laid: LaidOut) {
    let Ok(who) = laid.ready(scene.world()) else {
        return;
    };
    let (mut saved, mut account) = (None, None);
    if is_player(scene.world(), who) {
        scene.hears_of_it(who);
        if let Some(mut effects) = scene.world_mut().effects_mut(who) {
            effects.end_all();
        }
        match keep(scene, who, IN_THE_GAME) {
            Ok(kept) => (saved, account) = (Some(kept.file), Some(kept.account)),
            Err(InFile::Last | InFile::This | InFile::Unknown) => return stays(scene, laid),
        }
    }
    if leaving::leaves(scene, Leaver::Dead(laid, saved)).is_ok() {
        scene.has_left(who, account);
    }
}

/// `stay_dead_in_the_game`: they go on without anything, at home.
fn stays(scene: &mut impl Dying, laid: LaidOut) {
    let Ok(who) = laid.ready(scene.world()) else {
        return;
    };
    let mut text = scene.world().name_of(who).unwrap_or_default().to_vec();
    text.truncate(MOST_OF_A_NAME);
    text.extend(b" died and stays: the save failed.");
    all_gods_read(scene, &text);
    together::all_ends(scene, who);
    following::part(scene, who);
    let world = scene.world_mut();
    world.dismount(who, Position::Standing);
    if let Some(rider) = world.rider(who) {
        world.dismount(rider, Position::Standing);
    }
    if world.opponent(who).is_some() {
        stop(scene, who);
    }
    // They lie there still, and may not notice it.
    for attacker in scene.world().attackers_by_age(who) {
        stop(scene, attacker);
    }
    let Ok(left) = scene.world_mut().starts_again(laid) else {
        return;
    };
    stop_all(scene, left);
    let player = scene.world().player_of(who);
    let home = player.map_or(RoomNumber::PORTAL, |player| {
        RoomNumber(player.home.as_saved().into())
    });
    is_taken_to(scene, who, home);
    scene.tell(who, SAVE_FAILED);
    scene.looks(who);
}

/// Somebody is taken out of where they died, or would have died, to this room. If there is none of
/// this number, or its zone does not wake, they come to the portal. When even that room
/// is missing, `char_to_room` takes them to the Void.
pub(super) fn is_taken_to(scene: &mut (impl Stage + Sweeps), who: CharacterId, home: RoomNumber) {
    let world = scene.world();
    let rooms = [
        world.find_room(home),
        world.find_room_or_void(RoomNumber::PORTAL),
    ];
    for room in rooms.into_iter().flatten() {
        if come_into(scene, who, room).is_ok() {
            return;
        }
    }
    let mut text = scene.world().name_of(who).unwrap_or_default().to_vec();
    text.extend(b" cannot be taken home, nor to the temple.");
    all_gods_read(scene, &text);
}

const MOST_OF_A_NAME: usize = 64;

const SAVE_FAILED: &str = "!!!SAVE FAILED!!! The game cannot store you. \
    Do not leave before 'save' works.\n\r";

fn fights_no_more(scene: &mut impl Dying, who: CharacterId) {
    if scene.world().opponent(who).is_some() {
        stop(scene, who);
    }
    scene.world_mut().stop_charge(who);
}

/// `RemAllAffects`: as if they had cast it on themselves. What else holds them ends without a word.
fn everything_ends(scene: &mut impl Dying, who: CharacterId) {
    scene.file_log(crate::actions::Action::Cast(Working {
        spell: Skill::DispelMagic,
        level: u8::MAX,
        source: Source::Spell,
        caster: who,
        on: Some(Goal::Somebody(who)),
    }));
    if dispel_all(scene, who) && !is_player(scene.world(), who) {
        begin(scene, who, who);
    }
    end_all_of(
        scene.world_mut(),
        who,
        &[Skill::Poison, Skill::Paralyze, Skill::Charm],
    );
}

fn end_all_of(world: &mut World, who: CharacterId, spells: &[Skill]) {
    if let Some(mut effects) = world.effects_mut(who) {
        for spell in spells {
            effects.end_all_of(spell.number() as i16);
        }
    }
}

/// Everybody in the room knows that somebody dies, and next door it is heard: `death_cry`.
pub fn cries(scene: &mut impl Dying, who: CharacterId) {
    let Some(room) = scene.world().room_of(who) else {
        return;
    };
    let cry = scene.random().number(0, LAST_CRY) as usize;
    if let Some(text) = HERE.get(cry) {
        scene.act(&Act::new(*text, who), To::Room);
    }
    if cry == BEHEADED {
        leaves_a_head(scene, who, room);
    }
    for way in Direction::ALL {
        let Some(next) = is_open(scene.world(), room, way) else {
            continue;
        };
        let cry = scene.random().number(0, LAST_CRY) as usize;
        let Some(text) = NEXT_DOOR.get(cry) else {
            continue;
        };
        let act = Act::new(*text, who);
        let people: Vec<_> = scene.world().people(next).collect();
        for reader in people.into_iter().filter(|reader| *reader != who) {
            scene.act_for(&act, reader);
        }
    }
}

/// Where this way out leads, if one can go there now: `CAN_GO`.
pub(crate) fn is_open(world: &World, room: RoomId, way: Direction) -> Option<RoomId> {
    let exit = world.room(room)?.exits[way].as_ref()?;
    let is_closed = exit.flags.has(DoorFlags::CLOSED);
    world.find_room(exit.to).filter(|_| !is_closed)
}

/// The last of them says nothing.
const LAST_CRY: i32 = 13;

/// The one that takes their head off.
const BEHEADED: usize = 5;

const OFTEN: &str = "$CgYour blood freezes as you hear $n's death cry.$CN";

const HERE: [&str; LAST_CRY as usize] = [
    "$Cg$n falls to the ground, splattering blood on your armor.$CN",
    "$CgYou freeze as $n wails a death cry.$CN",
    "$CgYour blood becomes cold as $n dies.$CN",
    "$CgYour heart races as you see $n fall to the ground... dead.$CN",
    "$CgBlood spurts out of $n's chest as they hit the ground... $CRdead.$CN",
    "$Cg$n's head is severed and falls to the ground with a clunk.  $n is dead.$CN",
    "$CgDeath carries $n to the afterlife!$CN",
    OFTEN,
    OFTEN,
    OFTEN,
    OFTEN,
    OFTEN,
    OFTEN,
];

const SOMEONE: &str = "$CwYour blood freezes as someone dies!$CN";

const NEXT_DOOR: [&str; LAST_CRY as usize] = [
    "$CwBlood splatters into the room.$CN",
    "$CwDeath cackles with glee... nearby!!$CN",
    "$CwWhat was that...a death scream?$CN",
    "$CwDeath claims another victim...on TW$CN",
    "$CwNearby...a body falls to the ground!$CN",
    "$CwYou hear a loud thud, nearby!$CN",
    "$CwYou hear a fierce struggle, nearby.$CN",
    SOMEONE,
    SOMEONE,
    SOMEONE,
    SOMEONE,
    SOMEONE,
    SOMEONE,
];

fn leaves_a_head(scene: &mut impl Dying, who: CharacterId, room: RoomId) {
    let Some(is) = scene.world().character(who) else {
        return;
    };
    let short = [
        b"the bloody head of ",
        is.about().short_description.as_bytes(),
    ]
    .concat();
    let lies = Place::Room(room);
    let Ok(id) = newcomers::item_or_log(scene, HEAD, lies, Finish::Exact) else {
        return;
    };
    let Some(head) = scene.world_mut().item_mut(id) else {
        return;
    };
    head.description = Some([&short[..], b" is lying on the ground."].concat().into());
    head.action_description = short.clone().into();
    head.short_description = short.into();
    head.values[0] = 0;
    head.values[3] = A_HEAD;
    head.rent = Rent::NONE;
    scene.rots(id, Origin::Head, HOURS_OF_A_HEAD);
}

/// What is written on the corpse of somebody, before and after their name: the words that mean it,
/// what it is, and how it lies there.
struct Looks(&'static str, &'static str, &'static str);

/// None if they are dust: they were dead before, or have never lived.
fn looks_of(who: &Character) -> Option<Looks> {
    match who.traits().race {
        _ if who.is_player() => Some(CORPSE_OF),
        race::UNDEAD | race::HEAVEN => None,
        race::SHERRINPIP => Some(Looks(
            "carcass ",
            "the carcass of ",
            "The petrified carcass of ",
        )),
        race::GOLEM | race::ELEMENTAL => Some(Looks(
            "remains ",
            "the remains of ",
            "The material remains of ",
        )),
        _ => Some(CORPSE_OF),
    }
}

const CORPSE_OF: Looks = Looks("corpse ", "the corpse of ", "The corpse of ");

/// `make_corpse`, but for what is in it: that is the [`World`]'s to put there. The corpse of a player
/// says what the inn would have asked for their things, for whoever wants to buy them back.
fn corpse_of(
    world: &World,
    who: CharacterId,
    rent: Option<i32>,
    random: &mut impl Random,
) -> Option<Item> {
    let mut corpse = making::corpse(world.item_kinds(), random);
    let is = world.character(who)?;
    let looks = looks_of(is);
    corpse.remains = Some(Remains {
        name: looks.is_some().then(|| is.name().into()),
        kind: match is.kind() {
            Kind::Player => None,
            Kind::Monster(kind) => Some(kind),
        },
        level: is.life().level(),
    });
    if let Some(Looks(name, short, long)) = looks {
        let called = is.about().short_description.as_bytes();
        let with = |before: &str, name| [before.as_bytes(), name].concat();
        corpse.name = with(name, is.name()).into();
        corpse.short_description = with(short, called).into();
        corpse.description = Some(
            [&with(long, called)[..], b" is lying here."]
                .concat()
                .into(),
        );
        corpse.weight = world.numbers_of(who)?.weight.into();
    } else {
        corpse.name = "dust pile".into();
        corpse.short_description = "a pile of dust".into();
        corpse.description = Some("A pile of dust is here.".into());
        corpse.weight = 1.into();
    }
    corpse.kind = ItemKind::Container.into();
    corpse.wear = WearFlags::TAKE;
    corpse.flags = ItemFlags::ORGANIC;
    // Nobody can put anything into it.
    corpse.values[0] = 0;
    corpse.values[2] = OF_A_MONSTER;
    if let Some(rent) = rent {
        corpse.values[2] = OF_A_PLAYER;
        corpse.values[morgue::PRICE] = rent / 10 + 1;
    }
    corpse.rent = Rent::NONE;
    Some(corpse)
}
