//! How somebody walks from one room to the next, alone or before those who follow: `act.move.c`.
//!
//! [`walk`] is the whole of it. What it needs of the world, and what other parts of the game do on
//! the way, it asks of a [`Scene`]: special procedures, traps, programs, `look`, death. Any of these
//! can move somebody or end them, so nothing that was asked before is held to be true after.
//!
//! Two decisions need values only, and are apart: [`may_pass`], whether the way is open to somebody,
//! and [`toll`], what the ground asks of them.

use crate::channels::log::the_file_has;
use rules::position::Position;

use crate::commands::BETRAYED;
use crate::effects::change::Flags;
use crate::find::far::rooms_ahead;
use crate::find::first_letters;
use crate::find::unseen::real_names;
use crate::pulse::ROUND;
use crate::random::Random;
use crate::riding;
use crate::sight::{View, can_see, is_immortal, is_player};
use crate::skills::Skill;
use crate::spells::saving::Saving;
use crate::spells::working::saves;
use crate::telling::{Act, Attention, Connections, Line, Stage, Telling, To};
use crate::world::code::{ItemKind, Sector};
use crate::world::flags::{AffectFlags, DoorFlags, MonsterFlags, RoomFlags};
use crate::world::live::{CannotEnter, CharacterId, Condition, Place, RoomId, World};
use crate::world::number::{Direction, RoomNumber, ZoneNumber};
use crate::world::template::{Exit, Room};
use crate::world::trust;
use crate::zones::{Sweeps, wake_for};

mod flow;
mod indoors;
#[cfg(kani)]
mod proofs;
mod running;

pub use flow::carries_on;
pub use indoors::{enter, leave};
pub use running::run;

/// Both `goto home` and `mpgoto home` set the first home even if that room is missing.
/// Each command checks who may enter the room it finds.
pub(crate) fn home_for_goto(world: &mut World, who: CharacterId) -> Option<RoomId> {
    let home = world.home_of(who).unwrap_or_else(|| {
        let first = RoomNumber(20);
        world.is_at_home(who, first);
        first
    });
    world.find_room(home)
}

/// Where somebody or something comes from that went this way: `dir_from`.
pub(crate) fn origin(direction: Direction) -> &'static str {
    match direction {
        Direction::North => "from the south",
        Direction::East => "from the west",
        Direction::South => "from the north",
        Direction::West => "from the east",
        Direction::Up => "from below",
        Direction::Down => "from above",
    }
}

pub(crate) fn heading(direction: Direction) -> &'static str {
    match direction {
        Direction::North => "to the north",
        Direction::East => "to the east",
        Direction::South => "to the south",
        Direction::West => "to the west",
        Direction::Up => "upwards",
        Direction::Down => "downwards",
    }
}

/// The movement points for a step from here to the same: `movement_loss`.
fn cost(sector: Sector) -> i32 {
    match sector {
        Sector::Inside => 1,
        Sector::City | Sector::Field | Sector::Air | Sector::Sky => 2,
        Sector::Forest => 3,
        Sector::Hills | Sector::Desert => 4,
        Sector::Mountain => 6,
        Sector::WaterSwim => 8,
        Sector::WaterNoSwim => 10,
        Sector::Underwater => 20,
    }
}

/// Where camouflage helps: `wilderness`.
fn is_wild(sector: Sector) -> bool {
    use Sector::*;
    matches!(sector, Field | Forest | Hills | Mountain | Desert)
}

/// A room, for those who walk in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ground {
    /// Two rooms of the world have a number that stands for no sector. A step costs as little there
    /// as inside.
    pub sector: Option<Sector>,
    pub zone: ZoneNumber,
    pub indoors: bool,
    /// Whoever comes here dies.
    pub deadly: bool,
    /// Only for gods: `IMMORT_RM`.
    pub for_gods: bool,
    /// Only for the greatest of them: `GOD_RM`.
    pub for_lords: bool,
    /// Only for the brotherhood: `BRUJAH_RM`.
    pub for_brujah: bool,
    /// More than so many find no room: `TUNNEL`, with `moblim`.
    pub tunnel: Option<u8>,
    /// Nobody can sneak here: `NO_SNEAK`.
    pub no_sneaking: bool,
}

impl Ground {
    pub fn new(room: &Room) -> Ground {
        let has = |flag| room.flags.has(flag);
        let tunnel = room.most_monsters.filter(|_| has(RoomFlags::TUNNEL));
        Ground {
            sector: room.sector.known(),
            zone: room.zone,
            indoors: has(RoomFlags::INDOORS),
            deadly: has(RoomFlags::DEATH),
            for_gods: has(RoomFlags::IMMORT_RM),
            for_lords: has(RoomFlags::GOD_RM),
            for_brujah: has(RoomFlags::BRUJAH_RM),
            tunnel,
            no_sneaking: has(RoomFlags::NO_SNEAK),
        }
    }

    /// Why somebody may not be here, however they come: `keeps_out` in utility.c. `crowd` is how many
    /// are here.
    pub fn keeps_out(&self, walker: &Walker, crowd: usize) -> Option<Refusal> {
        let is_full = self.tunnel.is_some_and(|most| crowd > most.into());
        let why = [
            (self.for_gods && !walker.god).then_some(Refusal::ForGods),
            (self.for_brujah && !walker.brujah).then_some(Refusal::ForBrujah),
            (self.for_lords && !walker.lord).then_some(Refusal::ForLords),
            (is_full && !walker.immortal).then_some(Refusal::NoRoom),
            (self.indoors && walker.huge).then_some(Refusal::TooBig),
        ];
        why.into_iter().flatten().next()
    }
}

/// What is between two rooms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Door {
    /// It has a keyword.
    pub named: bool,
    pub closed: bool,
    pub secret: bool,
}

impl Door {
    pub fn new(exit: &Exit) -> Door {
        Door {
            named: exit.keyword.present().is_some(),
            closed: exit.flags.has(DoorFlags::CLOSED),
            secret: exit.flags.has(DoorFlags::SECRET),
        }
    }
}

/// What a character is like at one moment, as far as walking depends on it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Walker {
    /// A player, also in the shape of a monster: `IS_PC`.
    pub player: bool,
    /// `IS_IMMORTAL`: the ground asks nothing of them.
    pub immortal: bool,
    /// They have the trust of a god: `IS_GOD`.
    pub god: bool,
    /// The trust of a lord or more.
    pub lord: bool,
    /// `PLR_BRUJAH`
    pub brujah: bool,
    /// `PLR_STEALTH`
    pub stealthy: bool,
    pub huge: bool,
    pub liquid: bool,
    /// Monsters that leave their zone, and those that do not even when they roam.
    pub roams: bool,
    pub stays_in_zone: bool,
    /// They follow a trail.
    pub hunting: bool,
    /// Somebody is connected to the character.
    pub connected: bool,
    pub charmed: bool,
    pub flies: bool,
    pub breathes_water: bool,
    pub sneaks: bool,
    /// They hide, and not as a chameleon, whom nothing betrays.
    pub hidden: bool,
    pub webbed: bool,
    pub shielded: bool,
    pub camouflaged: bool,
    /// They carry a boat, or what lifts them into the sky.
    pub has_boat: bool,
    pub has_lift: bool,
    /// Nothing stands for a number above those that structs.h names.
    pub position: Option<Position>,
    pub moves: i32,
    /// From 0 to 24.
    pub drunk: i32,
    /// How many fight them.
    pub attackers: usize,
}

impl Walker {
    /// Nothing if they are no longer in the world.
    fn new(scene: &impl Connections, who: CharacterId) -> Option<Walker> {
        let world = scene.world();
        let is = world.character(who)?;
        let rank = scene.world().rank(who);
        let flag = |flag| is.traits().flags.has(flag);
        let flags = world.flags_of(who)?.affected;
        let affected = |flag| flags.has(flag);
        let under = |spell: Skill| is.causes().effects().any_of(spell as i16);
        let carries = |kind| {
            let mut items = world.items_in(Place::Carried(who));
            items.any(|id| world.item(id).is_some_and(|i| i.kind.known() == Some(kind)))
        };
        Some(Walker {
            player: is_player(is),
            immortal: is_immortal(is, &rank),
            god: rank.trust != 0,
            lord: rank.trust >= trust::LORD,
            brujah: rank.brujah,
            stealthy: rank.stealthy,
            huge: flag(MonsterFlags::HUGE),
            liquid: flag(MonsterFlags::LIQUID),
            roams: flag(MonsterFlags::ROAM),
            stays_in_zone: flag(MonsterFlags::STAY_ZONE),
            hunting: world.hunt_of(who).is_some(),
            connected: scene.attention(who) != Attention::Away,
            charmed: affected(AffectFlags::CHARM),
            flies: affected(AffectFlags::FLYING),
            breathes_water: affected(AffectFlags::WATERBREATH),
            sneaks: affected(AffectFlags::SNEAK),
            hidden: hides(world, who),
            webbed: under(Skill::Web),
            shielded: under(Skill::SpellShield),
            camouflaged: under(Skill::Camouflage),
            has_boat: carries(ItemKind::Boat),
            has_lift: carries(ItemKind::Sky),
            position: is.life().position().known(),
            moves: is.energy().movement().into(),
            drunk: is.conditions().of(Condition::Drunk).into(),
            attackers: scene.world().attackers(who).count(),
        })
    }

    fn is_at_least(&self, position: Position) -> bool {
        self.position.is_none_or(|p| p >= position)
    }
}

/// What other parts of the game do for whoever comes into a room, on foot or by a spell.
pub trait Arrives: Stage + Sweeps {
    /// They look around.
    fn look(&mut self, who: CharacterId);
    /// They die in a room that kills, with whoever rides them or whom they ride: `do_death_trap`, which
    /// does not ask whether those are there. After a spell they are not. Nobody can meet that in the
    /// shipped world: magic leads to neither of its two rooms that kill.
    fn die(&mut self, who: CharacterId);
}

/// What other parts of the game do for those who walk in the world.
pub trait Scene: Arrives {
    /// Ask every special procedure around for the command of this direction, as a line that
    /// somebody types does. Whether one of them takes it.
    fn special(&mut self, who: CharacterId, direction: Direction) -> bool;
    /// Set off the first trap in the room for whoever goes this way. If one goes off, they get no
    /// further, whatever it does to them.
    fn trap(&mut self, who: CharacterId, direction: Direction) -> bool;
    /// Whether they save themselves from a web: a throw against paralysis.
    fn breaks_free(&mut self, who: CharacterId) -> bool
    where
        Self: Sized,
    {
        saves(self, who, Saving::Paralysis, 0)
    }
    /// Where somebody drunk goes: one of the first four directions, by chance.
    fn stumble(&mut self) -> Direction;
    /// Run the program of a monster for coming into a room.
    fn run_entry(&mut self, who: CharacterId);
    /// Run the programs of the monsters that greet them.
    fn run_greetings(&mut self, who: CharacterId);
}

/// Why somebody stays where they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    NoWay,
    Closed,
    ForGods,
    ForLords,
    ForBrujah,
    NoRoom,
    MountRefuses,
    TooBig,
    /// A monster that does not leave its zone. One that is told to stay there is told nothing.
    OutOfZone,
    MountIsDown,
    MountCannotCross,
    CannotSwim,
    NeedsBoat,
    MountCannotFly,
    CannotFly,
    NeedsLift,
    NeedsGills,
    MountNeedsGills,
    Exhausted,
    MountIsExhausted,
}

impl Refusal {
    /// What they read, when the door is called `door`.
    pub fn text(self, door: &[u8]) -> Vec<u8> {
        let text = match self {
            Refusal::Closed => return [b"The ", door, b" seems to be closed.\n\r"].concat(),
            Refusal::NoWay => "Alas, you cannot go that way...\n\r",
            Refusal::ForGods => "Who do you think you are, an Immortal?\n\r",
            Refusal::ForLords => "Who do you think you are, a God?\n\r",
            Refusal::ForBrujah => "You do not have the ability to go here.\n\r",
            Refusal::NoRoom => "Sorry, there is no room to get in there.\n\r",
            Refusal::MountRefuses => "Your mount refuses to go that way.\n\r",
            Refusal::TooBig => "Sorry, but you are much too big to fit in there.\n\r",
            Refusal::OutOfZone => "Mobs can't leave their zones!",
            Refusal::MountIsDown => "Your mount must be standing.\n\r",
            Refusal::MountCannotCross => "Your mount would have to fly or swim to go there.\n\r",
            Refusal::CannotSwim => "You would need to swim to go there.\n\r",
            Refusal::NeedsBoat => "You need a boat to go there.\n\r",
            Refusal::MountCannotFly => "Your mount would have to fly to go there!\n\r",
            Refusal::CannotFly => "You would have to fly to go there!\n\r",
            Refusal::NeedsLift => "You need assistance to fly that high.\n\r",
            Refusal::NeedsGills => "You would need gills to go there!\n\r",
            Refusal::MountNeedsGills => "Your mount would need gills to go there!\n\r",
            Refusal::Exhausted => "You are too exhausted.\n\r",
            Refusal::MountIsExhausted => "Your mount is too exhausted.\n\r",
        };
        text.as_bytes().to_vec()
    }
}

/// How somebody goes through an exit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Passage {
    Open,
    /// Through a closed door, as a god who is stealthy does.
    ThroughTheDoor,
    /// Under it, as what is liquid does.
    ThroughTheCracks,
}

/// Whether the way is open: `ValidMove`. `crowd` is how many are in the room that it leads to.
///
/// Of all that stops somebody, the first says why. A closed door comes before the room, so that nobody
/// learns from the answer what is behind it. Whoever passes one is asked all the rest.
pub fn may_pass(
    walker: &Walker,
    mounted: bool,
    door: Door,
    from: &Ground,
    to: &Ground,
    crowd: usize,
) -> Result<Passage, Refusal> {
    let passage = match door.closed {
        false => Passage::Open,
        true if walker.stealthy && walker.immortal => Passage::ThroughTheDoor,
        true => Passage::ThroughTheCracks,
    };
    let under_it = passage == Passage::ThroughTheCracks;
    let at_home = walker.player || walker.charmed || walker.roams || walker.hunting;
    let barred = to.keeps_out(walker, crowd);
    let why = [
        (door.closed && !door.named).then_some(Refusal::NoWay),
        (under_it && door.secret).then_some(Refusal::NoWay),
        (under_it && !walker.liquid).then_some(Refusal::Closed),
        barred.filter(|why| *why != Refusal::TooBig),
        ((to.indoors || to.deadly) && mounted).then_some(Refusal::MountRefuses),
        barred,
        (to.zone != from.zone && !at_home).then_some(Refusal::OutOfZone),
    ];
    match why.into_iter().flatten().next() {
        Some(why) => Err(why),
        None => Ok(passage),
    }
}

/// How many movement points a step costs whoever pays for it, the walker or their mount, if they can
/// take it.
///
/// What helps into the sky is to sneak: the C++ server means `AFF2_FLIGHT`, which nothing in the
/// world gives, and looks at the same bit of the other word, `AFF_SNEAK`.
pub fn toll(
    walker: &Walker,
    mount: Option<&Walker>,
    from: &Ground,
    to: &Ground,
) -> Result<i32, Refusal> {
    let cost = |ground: &Ground| cost(ground.sector.unwrap_or(Sector::Inside));
    let mut points = match walker.flies {
        true if to.indoors => 3,
        true => 1,
        false => (cost(from) + cost(to)) / 2,
    };
    let crosses = |sector| !walker.immortal && [from.sector, to.sector].contains(&Some(sector));

    if crosses(Sector::WaterNoSwim) {
        match mount {
            Some(mount) if mount.flies => {}
            Some(mount) if !mount.breathes_water => return Err(Refusal::MountCannotCross),
            Some(_) if !walker.breathes_water => return Err(Refusal::CannotSwim),
            Some(_) => {}
            None if walker.flies => {}
            None if walker.has_boat => points = 1,
            None if !walker.breathes_water => return Err(Refusal::NeedsBoat),
            None => {}
        }
    }
    if crosses(Sector::Air) {
        match mount {
            Some(mount) if !mount.flies => return Err(Refusal::MountCannotFly),
            None if !walker.flies => return Err(Refusal::CannotFly),
            _ => {}
        }
    }
    if crosses(Sector::Sky) && !walker.sneaks {
        if !walker.has_lift {
            return Err(Refusal::NeedsLift);
        }
        points = 1;
    }
    if crosses(Sector::Underwater) {
        if !walker.breathes_water {
            return Err(Refusal::NeedsGills);
        }
        if mount.is_some_and(|mount| !mount.breathes_water) {
            return Err(Refusal::MountNeedsGills);
        }
    }
    if walker.liquid {
        points *= 15;
    }
    match mount {
        Some(mount) if mount.moves < points => Err(Refusal::MountIsExhausted),
        None if walker.moves < points => Err(Refusal::Exhausted),
        _ => Ok(points),
    }
}

/// So many different ones, at most, are told of together when a group arrives, and so many who lead
/// others are greeted.
const MOST_IN_A_GROUP: usize = 50;

/// Somebody goes this way, with those who follow them: `do_move`. On whom somebody rides goes where
/// the rider does.
pub fn walk(scene: &mut impl Scene, who: CharacterId, direction: Direction) {
    if let Some(rider) = scene.world().rider(who) {
        if riding::stays_on(scene, rider, 0) {
            return walk(scene, rider, direction);
        }
        riding::falls_off(scene, rider);
    }
    let Some(walker) = Walker::new(scene, who) else {
        return;
    };
    let direction = match walker.drunk > 5 {
        true => scene.stumble(),
        false => direction,
    };
    if walker.attackers > 1 {
        let text = b"There's too many people around, no place to flee!\n\r";
        return scene.tell(who, text);
    }
    if scene.world().followers(who).next().is_none() {
        step(scene, who, direction);
        return;
    }
    let mut leaders = Vec::new();
    lead(scene, who, direction, &mut leaders);
    // Programs can move or end anybody, so they wait until everybody has come.
    for leader in leaders {
        arrive(scene, leader);
    }
}

/// Somebody runs this way to whom they charge, if they see through: `clearpath` and `do_move` in
/// `perform_violence`.
pub fn rushes(scene: &mut impl Scene, who: CharacterId, way: Direction) {
    let world = scene.world();
    let here = world.room_of(who);
    if here.is_some_and(|here| rooms_ahead(world, here, way).next().is_some()) {
        walk(scene, who, way);
    }
}

/// Somebody goes this way without those who follow them: `MoveOne`. Whether they went.
pub fn step(scene: &mut impl Scene, who: CharacterId, direction: Direction) -> bool {
    let Some(from) = pass(scene, who, direction) else {
        return false;
    };
    show(scene, who, direction, from);
    arrive(scene, who);
    true
}

/// Somebody gets into the room behind an exit by force, alone, and those in both read of it. Nobody asks here
/// whether it lets them in, and no program greets them. Whether they are still there: a room that kills lets
/// others see first who comes.
pub(crate) fn bursts_into(
    scene: &mut impl Arrives,
    who: CharacterId,
    direction: Direction,
    room: RoomId,
) -> bool {
    let Some(from) = scene.world().room_of(who) else {
        return false;
    };
    if come_into(scene, who, room).is_err() {
        return false;
    }
    scene.look(who);
    show(scene, who, direction, from);
    let is_a_god = scene.world().rank(who).trust != 0;
    if ground(scene.world(), room).is_some_and(|ground| ground.deadly) && !is_a_god {
        scene.die(who);
        return false;
    }
    true
}

/// `MoveGroup`, but for the programs. `leaders` gets those who went and had followers.
///
/// Whoever goes can end others: a mount and its rider die together. So each follower is looked up
/// again when it is their turn, as in the C++ server since patch 0142.
fn lead(
    scene: &mut impl Scene,
    who: CharacterId,
    direction: Direction,
    leaders: &mut Vec<CharacterId>,
) {
    let Some(from) = pass(scene, who, direction) else {
        return;
    };
    show(scene, who, direction, from);
    if leaders.len() < MOST_IN_A_GROUP {
        leaders.push(who);
    }
    let mut came = Vec::new();
    let followers: Vec<_> = scene.world().followers(who).collect();
    for follower in followers {
        let world = scene.world();
        if world.leader(follower) != Some(who) || world.room_of(follower) != Some(from) {
            continue;
        }
        let Some(walker) = Walker::new(scene, follower) else {
            continue;
        };
        if !walker.is_at_least(Position::Standing) {
            continue;
        }
        if walker.hidden {
            betray(scene, follower);
        }
        let text = "$CwYou follow $N.$CN";
        scene.act(&Act::new(text, follower).towards(who), To::Actor);
        if scene.world().followers(follower).next().is_some() {
            lead(scene, follower, direction, leaders);
        } else if pass(scene, follower, direction).is_some() {
            came.push(follower);
        }
    }
    // One of each kind of monster is told of, who must not have ended since they came.
    let mut kinds: Vec<CharacterId> = Vec::new();
    for one in came {
        if kinds.len() >= MOST_IN_A_GROUP {
            show(scene, one, direction, from);
        } else if scene.world().character(one).is_some()
            && !kinds
                .iter()
                .any(|kind| is_one_of_the_kind(scene.world(), one, *kind))
        {
            kinds.push(one);
        }
    }
    for one in kinds {
        show(scene, one, direction, from);
    }
}

/// The programs for somebody who has come into a room. Each can move them or end them.
fn arrive(scene: &mut impl Scene, who: CharacterId) {
    if scene.world().room_of(who).is_some() {
        scene.run_entry(who);
    }
    if scene.world().room_of(who).is_some() {
        scene.run_greetings(who);
    }
}

/// Whether they hide, and what they do can betray them. Nothing betrays whoever looks like what is
/// around them.
pub fn hides(world: &World, who: CharacterId) -> bool {
    let (Some(is), Some(has)) = (world.character(who), world.flags_of(who)) else {
        return false;
    };
    let effects = is.causes().effects();
    has.affected.has(AffectFlags::HIDE) && !effects.any_of(Skill::ChameleonSkin as i16)
}

/// They hide no longer, which they and the room are told: `hide_test`.
pub fn betray(scene: &mut impl Stage, who: CharacterId) {
    if let Some(mut effects) = scene.world_mut().effects_mut(who) {
        effects.clear(Flags::affected(AffectFlags::HIDE));
    }
    for (text, to) in BETRAYED.into_iter().zip([To::Actor, To::Room]) {
        scene.act(&Act::new(text, who).hidden(), to);
    }
}

fn end_spell(scene: &mut impl Scene, who: CharacterId, spell: Skill) {
    if let Some(mut effects) = scene.world_mut().effects_mut(who) {
        effects.end_all_of(spell as i16);
    }
}

/// `AddToCharHeap` groups monsters by kind and `GET_REAL_NAME`. A god in one of them
/// therefore gets a separate line.
fn is_one_of_the_kind(world: &World, one: CharacterId, other: CharacterId) -> bool {
    let (Some(first), Some(next)) = (world.character(one), world.character(other)) else {
        return false;
    };
    let Some(kind) = first.monster_entry() else {
        return false;
    };
    next.monster_entry() == Some(kind) && real_names(world, one) == real_names(world, other)
}

/// The exit, if it leads to a room.
fn exit(world: &World, room: RoomId, direction: Direction) -> Option<(&Exit, RoomId)> {
    let exit = world.room(room)?.exits[direction].as_ref()?;
    Some((exit, world.find_room(exit.to)?))
}

fn ground(world: &World, room: RoomId) -> Option<Ground> {
    world.room(room).map(Ground::new)
}

/// An exit that somebody may go through, and what is on both of its sides.
struct Way {
    door: Door,
    from: RoomId,
    to: RoomId,
    here: Ground,
    there: Ground,
}

/// Whether the way is open to them. If not, they read why. The walk asks this again.
pub(crate) fn is_let_through(scene: &mut impl Scene, who: CharacterId, way: Direction) -> bool {
    way_through(scene, who, way).is_some()
}

/// `ValidMove`. To ask it is to try: they may pull free of a web, or it holds them for a while.
fn way_through(scene: &mut impl Scene, who: CharacterId, direction: Direction) -> Option<Way> {
    let from = scene.world().room_of(who)?;
    let walker = Walker::new(scene, who)?;
    if walker.webbed {
        if !scene.breaks_free(who) {
            scene.tell(who, b"You are entrapped in sticky webs!\n\r");
            scene.world_mut().holds_back(who, ROUND);
            return None;
        }
        end_spell(scene, who, Skill::Web);
        scene.tell(who, b"You pull free from the sticky webbing!\n\r");
    }
    let (way, name) = match exit(scene.world(), from, direction) {
        Some((exit, to)) => {
            let name = first_letters(exit.keyword.as_bytes()).to_vec();
            (Some((Door::new(exit), to)), name)
        }
        None => (None, Vec::new()),
    };
    let refuse = |scene: &mut _, why: Refusal| {
        Telling::tell(scene, who, &why.text(&name));
        None
    };
    if let Some(mount) = scene.world().mount(who) {
        let up = |mount: Walker| mount.is_at_least(Position::Fighting);
        if !Walker::new(scene, mount).is_some_and(up) {
            return refuse(scene, Refusal::MountIsDown);
        }
    }

    let Some((door, to)) = way else {
        return refuse(scene, Refusal::NoWay);
    };
    let (here, there) = (ground(scene.world(), from)?, ground(scene.world(), to)?);
    let crowd = scene.world().people(to).count();
    let mounted = scene.world().mount(who).is_some();
    match may_pass(&walker, mounted, door, &here, &there, crowd) {
        Ok(Passage::Open | Passage::ThroughTheCracks) => {}
        Ok(Passage::ThroughTheDoor) => {
            let text = [b"You move right through the ", &name[..], b".\n\r"].concat();
            scene.tell(who, &text);
        }
        Err(why) => return refuse(scene, why),
    }
    Some(Way {
        door,
        from,
        to,
        here,
        there,
    })
}

/// `RawMove`: somebody goes through an exit, with their mount, and nobody else is told. The room
/// that they left, if they went and are still alive.
fn pass(scene: &mut impl Scene, who: CharacterId, direction: Direction) -> Option<RoomId> {
    scene.world().room_of(who)?;
    if scene.special(who, direction) {
        return None;
    }
    let way = way_through(scene, who, direction)?;
    let walker = Walker::new(scene, who)?;
    let leader = scene.world().leader(who).filter(|_| walker.charmed);
    if let Some(leader) = leader.filter(|leader| scene.world().room_of(*leader) == Some(way.from)) {
        scene.act(&Act::new("$n bursts into tears.", who), To::Room);
        let text = "You burst into tears at the thought of leaving $N";
        scene.act(&Act::new(text, who).towards(leader), To::Actor);
        return None;
    }
    if walker.stays_in_zone && !walker.player && !walker.charmed && way.here.zone != way.there.zone
    {
        return None;
    }
    end_what_ends(scene, who, &walker, way.here.sector);

    let walker = Walker::new(scene, who)?;
    let mount = scene.world().mount(who);
    let steed = mount.and_then(|mount| Walker::new(scene, mount));
    let points = match toll(&walker, steed.as_ref(), &way.here, &way.there) {
        Ok(points) => points,
        Err(why) => {
            // None of these names a door.
            Telling::tell(scene, who, &why.text(b""));
            return None;
        }
    };
    let feet = mount.unwrap_or(who);
    if !walker.immortal {
        scene.world_mut().pay_movement(feet, points);
    }
    if scene.trap(feet, direction) {
        return None;
    }
    if way.door.closed && walker.liquid {
        scene.tell(who, b"You seep through the cracks and crevices...\n\r");
    }
    // Whoever cannot come in stays where they are, and has paid for the attempt.
    let comes = together(scene, |scene| {
        come_into(scene, who, way.to)?;
        if let Some(mount) = scene.world().mount(who) {
            // One that cannot come is left behind.
            let _ = come_into(scene, mount, way.to);
        }
        Ok::<_, CannotEnter>(())
    });
    comes.ok()?;
    scene.look(who);
    if way.there.deadly && !walker.immortal {
        scene.die(who);
        return None;
    }
    // Who looked around may have seen the end of the trail.
    if scene.world().hunt_of(who).is_some() && walker.connected {
        if walker.player {
            scene.tell(who, b"You search for a trail.\n\r");
        }
        scene.world_mut().holds_back(who, ROUND);
    }
    Some(way.from)
}

/// Whether this one may be in this room, however they come there. Whoever takes somebody somewhere
/// asks this first, but for the thing that saves a life: nobody is to die because their home does not
/// want them. Nobody may be in a room that is gone.
pub fn may_be_in(scene: &impl Connections, who: CharacterId, room: RoomId) -> bool {
    what_bars(scene, who, room).is_ok()
}

/// The same for whoever goes home: this is open to somebody of any size.
pub fn may_go_home(scene: &impl Connections, who: CharacterId, home: RoomId) -> bool {
    matches!(
        what_bars(scene, who, home),
        Ok(()) | Err(Barred::By(Refusal::TooBig))
    )
}

/// Why somebody may not be in a room.
enum Barred {
    /// The room is gone, or they are.
    Gone,
    By(Refusal),
}

fn what_bars(scene: &impl Connections, who: CharacterId, room: RoomId) -> Result<(), Barred> {
    let ground = scene.world().room(room).map(Ground::new);
    let walker = Walker::new(scene, who);
    let (Some(ground), Some(walker)) = (ground, walker) else {
        return Err(Barred::Gone);
    };
    let crowd = scene.world().people(room).count();
    match ground.keeps_out(&walker, crowd) {
        Some(why) => Err(Barred::By(why)),
        None => Ok(()),
    }
}

/// Whether magic or the weather leads to this room, and they may be in it.
fn is_open(stage: &impl Connections, id: RoomId, who: CharacterId) -> bool {
    let room = stage.world().room(id);
    room.is_some_and(|room| !room.flags.has(RoomFlags::NO_TRAVEL_IN)) && may_be_in(stage, who, id)
}

/// Numbers are drawn until one is that of a room that magic or the wind can take them to:
/// `anywhere`. None if there is no such destination. Otherwise each number that
/// is drawn can be its number, so this ends with probability one.
///
/// Whether they may be in a room is asked without a draw ([`may_be_in`]), so both servers draw equally
/// often.
///
/// As in the server, a room taken away can still have its number drawn and rejected.
pub(crate) fn anywhere(stage: &mut impl Stage, who: CharacterId) -> Option<RoomId> {
    let world = stage.world();
    let last = i32::try_from(world.highest_room()?.0).ok()?;
    if !world.rooms().any(|(id, _)| is_open(stage, id, who)) {
        return None;
    }
    loop {
        let number = stage.random().number(0, last);
        let room = stage.world().find_room(RoomNumber(number.into()));
        if let Some(room) = room.filter(|room| is_open(stage, *room, who)) {
            return Some(room);
        }
    }
}

/// Whether magic can take somebody to where another one is: `travel_check` in utility.c.
pub fn may_travel(scene: &impl Connections, who: CharacterId, whom: CharacterId) -> bool {
    let world = scene.world();
    let room = |who| Some((world.room_of(who)?, world.room(world.room_of(who)?)?));
    let (Some((_, from)), Some((to, there))) = (room(who), room(whom)) else {
        return false;
    };
    !from.flags.has(RoomFlags::NO_TRAVEL_OUT)
        && !there.flags.has(RoomFlags::NO_TRAVEL_IN)
        && may_be_in(scene, who, to)
}

/// Puts somebody into a room, as whoever moves them has to: `char_to_room`. If its zone sleeps, it
/// wakes for them first.
///
/// A player entering a room can start its current and its teleport. See [`carries_on`].
///
/// # Errors
///
/// They are where they were. A zone that sleeps even now is a fault of [`Sweeps::wake`]: the log says
/// so, and nobody asks it again.
pub fn come_into(
    scene: &mut (impl Stage + Sweeps),
    who: CharacterId,
    room: RoomId,
) -> Result<(), CannotEnter> {
    let entry = scene.world_mut().begins_entry(who, room);
    wake_for(scene, who, room);
    match scene.world_mut().completes_entry(entry) {
        Ok(entered) => {
            scene.arrived(entered);
            Ok(())
        }
        Err(why) => {
            if let CannotEnter::Asleep(zone) = why {
                the_file_has(
                    scene,
                    &format!("Zone {} does not wake, and nobody can come in.", zone.0),
                );
            }
            Err(why)
        }
    }
}

/// The journey shared by 'at' and 'mpat', after each has checked its own destination.
/// The command can move the visitor elsewhere or end them. It can also remove
/// the room they came from. Like char_to_room, return by number or to the Void.
pub(crate) fn visit<S: Stage + Sweeps>(
    scene: &mut S,
    who: CharacterId,
    there: RoomId,
    command: impl FnOnce(&mut S),
) {
    let world = scene.world();
    let before = world
        .room_of(who)
        .and_then(|id| world.room(id))
        .map(|room| room.number());
    if come_into(scene, who, there).is_err() {
        return;
    }
    command(scene);
    let world = scene.world();
    if world.room_of(who) == Some(there)
        && let Some(back) = before.and_then(|number| world.find_room_or_void(number))
    {
        let _ = come_into(scene, who, back);
    }
}

/// Some go somewhere together, one after the other, as a rider and the mount do, or a group that a
/// spell takes along: whoever rides stays on their mount, if both have come in the end.
pub fn together<S: Stage + ?Sized, T>(scene: &mut S, go: impl FnOnce(&mut S) -> T) -> T {
    let journey = scene.world_mut().sets_out();
    let done = go(scene);
    scene.world_mut().has_come(journey);
    done
}

/// The spells that do not last when somebody moves.
fn end_what_ends(
    scene: &mut impl Scene,
    who: CharacterId,
    walker: &Walker,
    sector: Option<Sector>,
) {
    if walker.shielded {
        end_spell(scene, who, Skill::SpellShield);
        let text = "As $n moves, the globe around $m flares and dies.";
        scene.act(&Act::new(text, who).hidden(), To::Room);
        let text = b"As you move, the globe around you flares and dies!\n\r";
        scene.tell(who, text);
    }
    // It lasts for one step out of the wilds.
    if walker.camouflaged && !sector.is_some_and(is_wild) {
        end_spell(scene, who, Skill::Camouflage);
        let text = "As $n leaves the wilds, $s camouflage is lost.";
        scene.act(&Act::new(text, who).hidden(), To::Room);
        let text = b"As you leave the wilds, your camouflage is lost.\n\r";
        scene.tell(who, text);
    }
}

/// Those in both rooms read who has gone: `DisplayMove`.
fn show(scene: &mut impl Stage, who: CharacterId, direction: Direction, from: RoomId) {
    let (Some(walker), Some(to)) = (Walker::new(scene, who), scene.world().room_of(who)) else {
        return;
    };
    let mount = scene.world().mount(who);
    let sneaking_ends = |room| ground(scene.world(), room).is_some_and(|g| g.no_sneaking);
    let sneaks = [from, to].map(|room| walker.sneaks && !walker.liquid && !sneaking_ends(room));
    let sector = ground(scene.world(), to).and_then(|ground| ground.sector);
    let under_water = sector == Some(Sector::Underwater);
    let way = exit(scene.world(), from, direction);
    let closed = way.is_some_and(|(exit, _)| Door::new(exit).closed);
    let (leaves, comes) = match (walker.liquid, closed) {
        (true, true) => ("seeps between the cracks", "seeps between the cracks"),
        (true, false) => ("slithers off", "slithers in"),
        _ if under_water => ("swims", "swims in"),
        _ if walker.flies => ("floats", "floats in"),
        _ => ("leaves", "walks in"),
    };
    let (towards, origin) = (direction.name(), origin(direction));
    let ways = match (walker.liquid, mount) {
        (true, _) => [
            format!(" {leaves} {}.\n\r", heading(direction)),
            format!(" {comes} {origin}.\n\r"),
        ],
        (false, None) => [
            format!(" {leaves} {towards}.\n\r"),
            format!(" {comes} {origin}.\n\r"),
        ],
        (false, Some(_)) => [
            format!(" leaves {towards}, riding on "),
            format!(" has arrived {origin}, riding on "),
        ],
    };
    let name = |scene: &_, who| {
        let who = View::world(scene).character(who);
        who.map_or(Vec::new(), |who| {
            who.about().short_description.as_bytes().to_vec()
        })
    };
    for ((room, way), sneaks) in [from, to].into_iter().zip(ways).zip(sneaks) {
        let people: Vec<_> = scene.world().people(room).collect();
        for viewer in people {
            let notices = |v: Walker| v.immortal || !sneaks;
            if viewer == who
                || !scene.world().is_awake(viewer)
                || !Walker::new(scene, viewer).is_some_and(notices)
                || !can_see(scene, viewer, who)
            {
                continue;
            }
            let mut text = [&name(scene, who)[..], way.as_bytes()].concat();
            if let (Some(mount), false) = (mount, walker.liquid) {
                match can_see(scene, viewer, mount) {
                    true => text.extend(name(scene, mount)),
                    false => text.extend(b"someone"),
                }
                text.extend(b".\n\r");
            }
            scene.tell(viewer, Line::Colored(&text));
        }
    }
}
