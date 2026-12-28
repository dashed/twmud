//! Somebody has killed somebody: who gets what for it, who hears of it, and what the killer takes from
//! the dead. `DamageEpilog` in fight.c. What becomes of the dead themselves is in
//! [`death`](super::death).

use super::death::{Dying, cries, dies, is_arena, is_player};
use super::pieces::tear_off;
use super::stop;
use crate::carrying::Loot;
use crate::channels::log::all_gods_read;
use crate::channels::{Channel, Listening, Voice, who_hears};
use crate::learning::by_a_kill;
use crate::moment::WhileDying;
use crate::random::Random;
use crate::slot::Slot;
use crate::sounds::is_deaf;
use crate::telling::{Act, Audience, Line, Phrase, Telling, To};
use crate::world::flags::{ItemFlags, MonsterFlags, PlayerFlags};
use crate::world::live::{Character, CharacterId, Death, ItemId, Kind, Place, Settled, World};

/// The programs that a killing starts, in the order in which they run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moment {
    /// Of the killer: `mprog_kill_trigger2`.
    Kills,
    /// Of whoever dies, in the older language: `mprog_death_trigger`.
    Dies,
    /// The same in the newer one: `mprog_death_trigger2`.
    DiesByScript,
}

/// What a killing asks of the rest of the game, besides what the death does.
pub trait Killing: Dying + Listening {
    /// A monster may have a program for this. Either of the two may have left the game after it.
    ///
    /// Whoever dies says their last words in it, though nobody else can do anything without hit points.
    /// `during.death` shows that the game is still being told of this death.
    fn runs(&mut self, moment: Moment, during: &WhileDying<'_>, killer: CharacterId);
    /// The programs of an item that somebody no longer has on: `oprog_remove_trigger`.
    fn is_taken_off(&mut self, item: ItemId, during: &WhileDying<'_>);

    /// Last words can leave the victim standing for the announcements of the killing.
    fn act_during(&mut self, during: &WhileDying<'_>, act: &Act<'_>, to: To);
    /// They take this out of what is left of somebody: [`carrying::loots`](crate::carrying::loots).
    fn takes_out_of(&mut self, who: CharacterId, what: Loot, remains: ItemId);
    /// A line for the file of who killed whom: `PKILL_LOG`.
    fn notes_a_killing(&mut self, text: &[u8]);
}

/// Somebody has died by the hand of somebody.
pub(super) fn killed(scene: &mut impl Killing, mut death: Death, killer: CharacterId) {
    super::too_few(scene, usize::from(death.take_short_stop()));
    let who = death.who();
    if scene.world().opponent(who).is_some() {
        stop(scene, who);
    }
    if scene.world().opponent(killer) == Some(who) {
        stop(scene, killer);
    }
    let was_in_arena = is_arena(scene.world(), who);
    let (death, by_a_player) = if is_player(scene.world(), who) || was_in_arena {
        let death = death.unrewarded();
        let by_a_player = is_told(scene, &death, killer, was_in_arena);
        (death, by_a_player)
    } else {
        let (death, rewards) = scene.world_mut().reward(death, killer);
        for reward in rewards {
            by_a_kill(scene, reward.who, reward.learned.as_ref());
        }
        (death, false)
    };
    let loot = !by_a_player && wants_loot(scene.world(), killer, who);

    let during = WhileDying::new(&death);
    scene.runs(Moment::Kills, &during, killer);
    scene.runs(Moment::Dies, &during, killer);
    cries(scene, who);
    scene.runs(Moment::DiesByScript, &during, killer);
    if scene.world().character(who).is_none() {
        return;
    }
    let is_there = scene.world().character(killer).is_some();
    let is_murder = by_a_player && is_there && !was_in_arena;
    let text = "$n is dead! $CGR.I.P.$CN";
    scene.act_during(&during, &Act::new(text, who).hidden(), To::Room);
    let points = scene.world_mut().counts_a_kill(who, killer, is_murder);
    if is_murder && !scene.world().is_free_for_all() {
        takes_two(scene, killer, &during);
    }
    tear_off(scene, &during, killer);
    let shown = during.finish();
    let death = death.after_words(shown, scene.now());
    let remains = dies(
        scene,
        match is_murder {
            true => death.for_the_morgue(),
            false => death,
        },
    );
    if is_murder {
        let many = if points == 1 { "" } else { "s" };
        let text = format!("You just gained $CW{points}$CN pkill point{many}.\n\r");
        scene.tell(killer, Line::Colored(text.as_bytes()));
    }
    if loot
        && let Some(remains) = remains
        && scene.world().character(killer).is_some()
    {
        // A program may have changed what the killer takes in the meantime.
        let what = if scene.world().has_chosen(killer, PlayerFlags::AUTOLOOT) {
            Loot::Everything
        } else {
            Loot::Gold
        };
        scene.takes_out_of(killer, what, remains);
    }
}

/// Whether the killer will take anything, decided before the last words of the dead.
/// A player who kills themselves takes nothing unless in the body of a monster.
fn wants_loot(world: &World, killer: CharacterId, dead: CharacterId) -> bool {
    let Some(is) = world.character(killer) else {
        return false;
    };
    if killer == dead && is.kind() == Kind::Player {
        return false;
    }
    let is_scavenger = !is.is_player() && is.traits().flags.has(MonsterFlags::SCAVENGER);
    is_scavenger || world.has_chosen(killer, PlayerFlags::AUTOLOOT.with(PlayerFlags::AUTOGOLD))
}

/// Everybody hears of the death of a player, and of whoever dies in the arena. Whether a player is
/// behind it, themselves or by a monster that follows them. Nobody murders themselves.
fn is_told(scene: &mut impl Killing, death: &Settled, killer: CharacterId, is_arena: bool) -> bool {
    let dead = death.who();
    let world = scene.world();
    let (Some(victim), Some(is)) = (world.character(dead), world.character(killer)) else {
        return false;
    };
    let leader = world.leader(killer);
    let leader = leader.filter(|leader| !is.is_player() && is_player(world, *leader));
    let player = is.is_player().then_some(killer).or(leader);
    let is_legal = world.may_attack(killer, dead).is_ok();
    let room = world.room_of(dead).and_then(|room| world.room(room));
    let place = room.map_or(&b"nowhere"[..], |room| room.name.as_bytes());

    let verdict: &[u8] = match (player, is_legal) {
        (None, _) => b"",
        (Some(_), true) => b" -- <Legal Player Kill>",
        (Some(_), false) => b" -- <Illegal Player kill>",
    };
    let of_both = [shown(victim), b" killed by ", shown(is)].concat();
    let under: Vec<u8> = match leader.and_then(|leader| world.character(leader)) {
        Some(leader) => [b" under the command of ", shown(leader)].concat(),
        None => Vec::new(),
    };
    let note = [&of_both[..], &under, b" at ", place, b" ", verdict].concat();
    let is_outlaw = !is_legal
        && !is_arena
        && !death.attacked_first()
        && !world.has_chosen(dead, PlayerFlags::LOSER);
    let named = in_full(world, dead);
    // A monster of its own is meant by the words for it, and one that a god has borrowed by their name.
    let killers = match player {
        Some(player) => in_full(world, player),
        None => world
            .name_of(world.who_is(killer))
            .unwrap_or_default()
            .to_vec(),
    };
    let line = [
        &named[..],
        b" killed by ",
        &killers,
        b" at ",
        place,
        verdict,
    ]
    .concat();
    let boast = (is.kind() != Kind::Player).then(|| [shown(is), shown(victim)].map(<[u8]>::to_vec));

    if let Some(player) = player {
        scene.notes_a_killing(&note);
        if is_outlaw {
            scene.world_mut().outlaws(player);
        }
    }
    if !is_arena {
        scene.world_mut().absolves(dead);
    }
    if let Some([is, victim]) = boast {
        let (before, after) = BOASTS[scene.random().number(0, BOASTS.len() as i32 - 1) as usize];
        let parts: [&[u8]; 7] = [
            b"\n\r$Cw",
            &is,
            b" brags, '",
            before.as_bytes(),
            &victim,
            after.as_bytes(),
            b"'$CN\n\r",
        ];
        scene.tell_all(Line::Colored(&parts.concat()), Audience::Everybody);
    }
    if !is_arena {
        all_gods_read(scene, &line);
    }
    let texts = match is_arena {
        true => &IN_THE_ARENA[..],
        false => &NEWS[..],
    };
    let news = &texts[scene.random().number(0, texts.len() as i32 - 1) as usize];
    announces(scene, &news.of(&named, &killers), [dead, killer]);
    player.is_some() && killer != dead
}

/// In red, for whoever sees colors. It is a sound here, though the game itself says it.
fn announces(scene: &mut impl Killing, text: &[u8], but: [CharacterId; 2]) {
    for who in who_hears(scene, Channel::Shout, Voice::OfTheGame) {
        if but.contains(&who) || is_deaf(scene.world(), who) {
            continue;
        }
        let text = match scene.world().sees_colors(who) {
            true => [RED, text, NORMAL].concat(),
            false => text.to_vec(),
        };
        scene.tell(who, Line::Plain(&text));
    }
}

const RED: &[u8] = b"\x1b[31m";
const NORMAL: &[u8] = b"\x1b[0m";

fn shown(who: &Character) -> &[u8] {
    who.about().short_description.as_bytes()
}

/// Whoever stands there, and in the body of a monster who is in it too. A monster that nobody is in is
/// in itself.
fn in_full(world: &World, who: CharacterId) -> Vec<u8> {
    let Some(is) = world.character(who) else {
        return Vec::new();
    };
    match (is.kind(), world.character(world.who_is(who))) {
        (Kind::Monster(_), Some(within)) => [shown(is), b" (", shown(within), b")"].concat(),
        _ => is.name().to_vec(),
    }
}

/// What is said of a death: before the name of the dead, between it and that of the killer, if that is
/// said, and after both.
struct News(&'static str, Option<&'static str>, &'static str);

impl News {
    fn of(&self, dead: &[u8], killer: &[u8]) -> Vec<u8> {
        let News(before, between, after) = self;
        let killer = match between {
            Some(between) => [between.as_bytes(), killer].concat(),
            None => Vec::new(),
        };
        let parts = [
            b"\n\r   ### ",
            before.as_bytes(),
            dead,
            &killer,
            after.as_bytes(),
        ];
        [&parts.concat()[..], b"\n\r"].concat()
    }
}

const NEWS: [News; 12] = [
    News("", Some(" was just killed by "), " in cold blood."),
    News("", Some(" was just killed by "), " mercilessly."),
    News(
        "",
        Some(" was just killed by "),
        " mercilessly in cold blood.",
    ),
    News("", Some(" was just massacred to death by "), "."),
    News("", None, " just became vitality impaired."),
    News("", Some(" has been murdered by "), " in cold blood!"),
    News("Death has taken the life of ", None, "."),
    News("", Some("'s life has been taken by "), "."),
    News("", Some(" has been demolished by "), "."),
    News(
        "The soul of ",
        None,
        " has left the corpse and went to HELL!!!!",
    ),
    News("", None, " has been minimized to dust."),
    News("", None, " has left the mortal plane rather abruptly..."),
];

const IN_THE_ARENA: [News; 3] = [
    News("", Some(" was just bested by "), " in the arena."),
    News(
        "",
        Some(" has been massacred to death in the Arena by "),
        ".",
    ),
    News("", None, " has just been added to the Arena death toll!"),
];

/// What a monster has to say, before and after the name of whom it has killed: `brag` in comm.c.
const BOASTS: [(&str, &str); 14] = [
    ("", " was just too easy a kill!"),
    ("", " was a tasty dinner, now who's for desert? Muhaha!"),
    ("Bahaha! ", " should stick to Odif's !"),
    ("", " is now in need of some exp...Muhaha!"),
    ("", " needs a hospital now. Muhaha!"),
    ("", "'s mother is a whore!  Muhaha!"),
    ("", " is a punk and hits like a swampfly. Bah."),
    ("", ", your life force has just run out...Muahaha!"),
    ("Bah, ", " should stick to the newbie zone!"),
    (
        "",
        ", give me your daughter's number and I might return your corpse.  Muhaha!",
    ),
    ("Hey ", "!  Come back, you dropped your corpse! Muahaha"),
    (
        "I think ",
        " wears pink chainmail.  Fights like a girl!  Muhaha!",
    ),
    ("", " needs food.... BADLY!!!"),
    ("Beg for mercy ", "!!!!!"),
];

/// A player who has killed a player takes two of the things that they had on, whichever these are.
/// Some tries find nothing, and what is not to be taken costs no try.
fn takes_two(scene: &mut impl Killing, killer: CharacterId, during: &WhileDying<'_>) {
    let dead = during.death.who();
    let can_be_taken = |world: &World, item| world.item(item).is_some_and(|item| item.no_loot == 0);
    let world = scene.world();
    let worn = Slot::ALL.iter().filter_map(|slot| world.worn(dead, *slot));
    let mut tries = worn
        .filter(|item| can_be_taken(world, *item))
        .count()
        .min(2);
    // Each draw is as likely to end it, so nobody ever comes near this.
    for _ in 0..MOST_DRAWS {
        if tries == 0 {
            return;
        }
        let slot = scene.random().number(0, Slot::ALL.len() as i32 - 1);
        let slot = Slot::ALL[slot as usize];
        let world = scene.world();
        let Some(item) = world.worn(dead, slot) else {
            tries -= 1;
            continue;
        };
        if !world.can_hold_more(killer) {
            return scene.tell(killer, "You seem to have your hands full.\n\r");
        }
        if !can_be_taken(world, item) {
            continue;
        }
        tries -= 1;
        // What they cannot let go of stays with them, and a program can have done anything with it.
        if !lets_go(scene, during, slot) || scene.world().place(item) != Some(Place::Carried(dead))
        {
            continue;
        }
        if scene.world_mut().put(item, Place::Carried(killer)).is_err() {
            continue;
        }
        // The thing's program may have changed the name of its wearer.
        let Some(name) = scene.world().character(dead).map(shown) else {
            return;
        };
        let mine = Phrase::from("You take $p from ").words(name);
        let theirs = Phrase::from("$n takes $p from ").words(name);
        let end = "'s dead corpse.\n\r";
        scene.act_during(
            during,
            &Act::new(mine.then(end), killer).with(item),
            To::Actor,
        );
        scene.act_during(
            during,
            &Act::new(theirs.then(end), killer).with(item).hidden(),
            To::Room,
        );
    }
}

const MOST_DRAWS: u32 = 10_000;

/// Somebody has this no longer on, but in their hands, and a missile with the bow from which it would
/// fly: `remove_equip`. Whoever cannot do that reads why.
fn lets_go(scene: &mut impl Killing, during: &WhileDying<'_>, slot: Slot) -> bool {
    let who = during.death.who();
    let world = scene.world();
    let Some(item) = world.worn(who, slot) else {
        return false;
    };
    let missile = world
        .worn(who, Slot::Loaded)
        .filter(|_| slot == Slot::Wielded);
    let is_cursed = |item| {
        world
            .item(item)
            .is_some_and(|item| item.flags.has(ItemFlags::NODROP))
    };
    let most = world.most_things(who).unwrap_or_default();
    let refusal = if is_cursed(item) {
        Some("You can't let go of it, it must be CURSED!\n\r")
    } else if missile.is_some_and(is_cursed) {
        Some("The missile is CURSED!  You can't let go of either.\n\r")
    } else if world.carried_count(who) + usize::from(missile.is_some()) >= most {
        Some("You can't carry that many items.\n\r")
    } else {
        None
    };
    if let Some(refusal) = refusal {
        scene.tell(who, refusal);
        return false;
    }
    scene.world_mut().take_off(who, &[slot]);
    if missile.is_some() {
        lets_go(scene, during, Slot::Loaded);
    }
    scene.is_taken_off(item, during);
    true
}
