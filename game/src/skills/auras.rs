//! What a paladin can have around them: one of eight auras, which do something from time to time as long as
//! there is mana for it. `do_aura` in skills.c, and the events behind it.
//!
//! | | It begins | It ends |
//! |---|---|---|
//! | all of them | by the command | by the same command again, without mana, or with whoever has it |
//! | those that burn | | also in a room of peace, and in another zone, which does not hold for a god |
//!
//! When it does something, how long it is there and that nobody has the same one twice is for the
//! [`World`](crate::world::live::World): `rites.rs`.

use super::table::Aura;
use super::using::{Able, Cost, Draw, Drawn, Mana, Scene, Trial};
use crate::commands::{begins, whole};
use crate::decay;
use crate::fight::{self, FeelsAura, HEAD, Means};
use crate::peace::Peace;
use crate::random::Random;
use crate::recovery::body;
use crate::skills::user::Played;
use crate::spells::harm::may_hurt;
use crate::spells::working::{Magic, is_god};
use crate::telling::{Act, Line, Phrase, Stage, Telling, To, pronoun};
use crate::world::code::ItemKind;
use crate::world::live::{ActiveAura, Beat, CharacterId, Corpse, ItemId, Place, RoomId};

struct Terms {
    name: &'static str,
    /// The highest level in any class counts.
    level: u8,
    /// What the list says that it takes to begin. Nobody pays that: they pay `mana`.
    shown: u8,
    /// For the beginning, and for each third time that it does something.
    mana: u8,
    /// So many pulses are between two times. The first time comes after [`FIRST`] for all.
    every: i32,
    does: Does,
    end: Line<'static>,
}

enum Does {
    /// It hurts everybody around.
    Burns(Burns),
    /// What is dead in the room falls apart, and heals them.
    ///
    /// Protection and reflection do that too, and nothing else.
    Decomposes,
}

struct Burns {
    /// Of the dice that are thrown for the harm, one for each level. Half of that hurts.
    sides: i32,
    /// For whoever is struck, everybody around, and whoever has it.
    hits: [&'static str; 3],
    /// The same if they feel nothing of it.
    misses: [&'static str; 3],
}

/// The first time comes after so many pulses.
const FIRST: i32 = 20;
/// At most so many things fall apart at once.
const MOST_THINGS: usize = 256;

impl Aura {
    fn terms(self) -> &'static Terms {
        match self {
            Aura::Fire => &FIRE,
            Aura::Ice => &ICE,
            Aura::Acid => &ACID,
            Aura::Decompose => &DECOMPOSE,
            Aura::Protection => &PROTECTION,
            Aura::Lightning => &LIGHTNING,
            Aura::Reflection => &REFLECTION,
            Aura::Nova => &NOVA,
        }
    }
}

const FIRE: Terms = Terms {
    name: "fire",
    level: 20,
    shown: 10,
    mana: 5,
    every: 20,
    does: Does::Burns(Burns {
        sides: 3,
        hits: [
            "$CrYou are enveloped in $n's fire aura!$CN",
            "$Cr$N is enveloped in $n's fire aura!$CN",
            "$Cr$N is enveloped in your fire aura!$CN",
        ],
        misses: [
            "$Cr$n's fire aura swirls around you harmlessly!$CN",
            "$Cr$n's fire aura swirls around $N harmlessly!$CN",
            "$CrYour fire aura swirls around $N harmlessly!$CN",
        ],
    }),
    end: Line::Plain(b"Your fire aura has been extinguished.\n\r"),
};

const ICE: Terms = Terms {
    name: "ice",
    level: 30,
    shown: 15,
    mana: 10,
    every: 24,
    does: Does::Burns(Burns {
        sides: 4,
        hits: [
            "$CbYou are chilled by $n's ice aura!$CN",
            "$Cb$N is chilled by $n's ice aura!$CN",
            "$Cb$N is chilled by your ice aura!$CN",
        ],
        misses: [
            "$Cb$n's ice aura melts away from you harmlessly!$CN",
            "$Cb$n's ice aura melts away from $N harmlessly!$CN",
            "$CbYour ice aura melts away from $N harmlessly!$CN",
        ],
    }),
    end: Line::Plain(b"Your ice aura has melted away.\n\r"),
};

const ACID: Terms = Terms {
    name: "acid",
    level: 40,
    shown: 20,
    mana: 15,
    every: 28,
    does: Does::Burns(Burns {
        sides: 5,
        hits: [
            "$CyYour skin corrodes from $n's acid aura!$CN",
            "$Cy$N's skin corrodes from $n's acid aura!$CN",
            "$Cy$N's skin corrodes from your acid aura!$CN",
        ],
        misses: [
            "$CyYou are protected from $n's acid aura!$CN",
            "$Cy$N is protected from $n's acid aura!$CN",
            "$Cy$N is protected from your acid aura!$CN",
        ],
    }),
    end: Line::Plain(b"Your acid aura has been neutralized.\n\r"),
};

const DECOMPOSE: Terms = Terms {
    name: "decompose",
    level: 50,
    shown: 25,
    mana: 5,
    every: 20,
    does: Does::Decomposes,
    end: Line::Colored(b"Your decomposition aura has ceased its work.\n\r"),
};

const PROTECTION: Terms = Terms {
    name: "protection",
    level: 60,
    shown: 30,
    mana: 10,
    every: 20,
    does: Does::Decomposes,
    end: Line::Colored(b"Your protection aura has ceased its work.\n\r"),
};

const LIGHTNING: Terms = Terms {
    name: "lightning",
    level: 70,
    shown: 35,
    mana: 20,
    every: 28,
    does: Does::Burns(Burns {
        sides: 7,
        hits: [
            "$CyYour skin electrifies from $n's lightning aura!$CN",
            "$Cy$N's skin electrifies from $n's lightning aura!$CN",
            "$Cy$N's skin electrifies from your lightning aura!$CN",
        ],
        misses: [
            "$CyYou are protected from $n's lightning aura!$CN",
            "$Cy$N is protected from $n's lightning aura!$CN",
            "$Cy$N is protected from your lightning aura!$CN",
        ],
    }),
    end: Line::Plain(b"Your lightning aura has been neutralized.\n\r"),
};

const REFLECTION: Terms = Terms {
    name: "reflection",
    level: 80,
    shown: 40,
    mana: 15,
    every: 20,
    does: Does::Decomposes,
    end: Line::Colored(b"Your reflection aura has ceased its work.\n\r"),
};

const NOVA: Terms = Terms {
    name: "nova",
    level: 100,
    shown: 45,
    mana: 25,
    every: 28,
    does: Does::Burns(Burns {
        sides: 10,
        hits: [
            "$CyYour skin fries from $n's nova aura!$CN",
            "$Cy$N's skin fries from $n's nova aura!$CN",
            "$Cy$N's skin fries from your nova aura!$CN",
        ],
        misses: [
            "$CyYou are protected from $n's nova aura!$CN",
            "$Cy$N is protected from $n's nova aura!$CN",
            "$Cy$N is protected from your nova aura!$CN",
        ],
    }),
    end: Line::Plain(b"Your nova aura has been neutralized.\n\r"),
};

/// Somebody types `aura`: they get one, get rid of it, or read which there are.
pub(super) fn aura(stage: &mut impl Played, able: Able<'_>) {
    // An aura has its own price, and nothing is drawn before it does something.
    const TRIAL: Trial = Trial {
        draw: Draw::Nothing,
        well: Cost {
            mana: Mana::Nothing,
            rounds: 0,
        },
        badly: Cost {
            mana: Mana::Nothing,
            rounds: 0,
        },
    };
    let me = stage.player();
    let typed = whole(able.argument());
    let is_meant = |aura: &Aura| begins(typed, aura.terms().name);
    let meant = Aura::ALL.into_iter().find(is_meant);
    let has_another = { Aura::ALL.into_iter() }
        .any(|aura| Some(aura) != meant && stage.world().has_aura(me, aura));
    if !typed.is_empty() && has_another && !is_god(stage, me) {
        return stage.tell(me, "You may not have multiple auras on yourself.\n\r");
    }
    let Some(aura) = meant else {
        return lists(stage, me);
    };
    let terms = aura.terms();
    if stage.world().has_aura(me, aura) {
        let text = format!("De-activating {} aura.\n\r", terms.name);
        stage.tell(me, text.as_bytes());
        return stage.world_mut().drops_aura(me, aura);
    }
    if stage.world().level_of(me) < terms.level {
        return stage.tell(me, "You're not high enough to create that aura.\n\r");
    }
    if !has_mana(stage, me, terms) {
        let text = "You do not have enough mana to bring up the aura.\n\r";
        return stage.tell(me, Line::Colored(text.as_bytes()));
    }
    let known = stage.known(able.skill());
    let Drawn::Well = able.draw(stage, &TRIAL) else {
        return;
    };
    stage.world_mut().pay_mana(me, terms.mana.into());
    let name = terms.name;
    let an = if name.starts_with(['a', 'i']) {
        "an"
    } else {
        "a"
    };
    let own = format!("You create {an} {name} aura around your body.\n\r");
    stage.tell(me, Line::Colored(own.as_bytes()));
    let his = pronoun(stage, me, ["its", "his", "her"]);
    let world = stage.world();
    if let Some((room, is)) = world.room_of(me).zip(world.character(me)) {
        let seen = [
            is.about().short_description.as_bytes(),
            format!(" creates {an} {name} aura around ").as_bytes(),
            his,
            b" body.\n\r",
        ]
        .concat();
        stage.tell_room(room, seen.as_slice(), &[me]);
    }
    stage.world_mut().takes_aura(me, aura, known, FIRST);
}

fn has_mana(stage: &impl Stage, who: CharacterId, terms: &Terms) -> bool {
    let is = stage.world().character(who);
    is.is_some_and(|is| i32::from(is.energy().mana()) >= terms.mana.into())
}

/// Which there are, and whether they have it. What they have not the level for is red.
fn lists(stage: &mut impl Played, me: CharacterId) {
    let head = "You must specify which aura you'd like to activate:\n\r";
    stage.tell(me, head);
    let [name, status, level, mana, leech] = ["Name", "Status", "Min Lvl", "Mana", "Leech"];
    let head = format!("{name:<12} {status:<12} {level:<7} {mana:<7} {leech:<7}\n\r");
    stage.tell(me, Line::Colored(head.as_bytes()));
    for aura in Aura::ALL {
        let world = stage.world();
        let Terms {
            name,
            level,
            shown,
            mana,
            ..
        } = aura.terms();
        let color = if world.level_of(me) >= *level {
            "$Cw"
        } else {
            "$Cr"
        };
        let status = if world.has_aura(me, aura) {
            "*Activated*"
        } else {
            ""
        };
        let line = format!("{color}{name:<12} {status:<12} {level:<7} {shown:<7} {mana:<7}$CN\n\r");
        stage.tell(me, Line::Colored(line.as_bytes()));
    }
}

/// An aura does something, and goes on after that or is over: `general_aura_event` and `decomp_check`.
pub fn goes_on(stage: &mut (impl Magic + Peace + FeelsAura), due: Beat) {
    let Some(beat) = due.active(stage.world()) else {
        return;
    };
    let who = beat.who;
    let terms = beat.aura.terms();
    let goes_on = match &terms.does {
        Does::Burns(burns) => burns.carry_out(stage, &beat, terms),
        Does::Decomposes => decomposes(stage, who, terms),
    };
    let world = stage.world_mut();
    if !goes_on {
        world.aura_is_over(due);
        return stage.tell(who, terms.end);
    }
    world.aura_goes_on(due, terms.every, terms.mana);
}

fn lacks_mana(stage: &mut impl Magic, who: CharacterId, terms: &Terms) -> bool {
    let has = has_mana(stage, who, terms);
    if !has {
        let name = terms.name;
        let text = format!("You no longer have enough mana to upkeep your {name} aura.\n\r");
        stage.tell(who, Line::Colored(text.as_bytes()));
    }
    !has
}

impl Burns {
    /// Whether it goes on.
    fn carry_out(
        &self,
        stage: &mut (impl Magic + Peace + FeelsAura),
        beat: &ActiveAura,
        terms: &Terms,
    ) -> bool {
        let me = beat.who;
        let Some(room) = stage.world().room_of(me) else {
            return false;
        };
        if lacks_mana(stage, me, terms) || beat.is_abroad && !is_god(stage, me) {
            return false;
        }
        if stage.is_peaceful_around(me) {
            let name = terms.name;
            let text =
                format!("Due to the peaceful nature of the area, your {name} aura dissipates.\n\r");
            stage.tell(me, Line::Colored(text.as_bytes()));
            return false;
        }
        let around: Vec<_> = stage.world().people(room).collect();
        for who in around {
            // Whoever burns somebody can die of their shield.
            if stage.world().room_of(me) != Some(room) {
                break;
            }
            if stage.world().room_of(who) == Some(room) && may_hurt(stage, me, who) {
                self.burns(stage, beat, who);
            }
        }
        true
    }

    fn burns(&self, stage: &mut (impl Magic + FeelsAura), beat: &ActiveAura, who: CharacterId) {
        let me = beat.who;
        let level = stage.world().level_of(me);
        let harm = (stage.random().dice(level.into(), self.sides) / 2).max(1);
        let hits = stage.random().number(1, 101) <= beat.known.0.into();
        let harm = if hits { harm } else { 0 };
        // general_aura_event asks DamageTrivia here, before the words. The blow below
        // still gets the original roll, even when the answer here was zero.
        let [victim, others, own] = if stage.feels_aura(me, who, harm, beat.aura) {
            self.hits
        } else {
            self.misses
        };
        let act = |text: Phrase| Act::new(text, me).towards(who);
        stage.act(&act(victim.into()), To::Other);
        stage.act(&act(others.into()).hidden(), To::Room);
        let own = fight::shown(stage.world(), me, own.into(), harm);
        stage.act(&act(own), To::Actor);
        let _ = stage.hurt(me, who, harm, Means::Aura(beat.aura));
    }
}

/// What is dead in the room is gone, and what was in it lies there. Each heals them. Whether it goes on.
fn decomposes(stage: &mut impl Magic, me: CharacterId, terms: &Terms) -> bool {
    if lacks_mana(stage, me, terms) {
        return false;
    }
    // Whoever is in another body meanwhile is nowhere, and it goes on.
    let Some(room) = stage.world().room_of(me) else {
        return true;
    };
    let dead = lies_dead(stage, room);
    if dead.is_empty() {
        return true;
    }
    let most = body(stage, me, stage.now()).map_or(0, |body| body.most_hit_points());
    let world = stage.world_mut();
    let heals = world.level_of(me) / 5;
    for (item, is_corpse) in dead {
        match is_corpse {
            true => decay::leaves_what_is_inside(world, item),
            false => drop(world.remove_item(item)),
        }
        world.heal(me, heals.into(), most);
    }
    let name = terms.name;
    let own = format!("$CyYour {name} aura breaks down all of the dead matter in the room.\n\r");
    stage.tell(me, Line::Colored(own.as_bytes()));
    if let Some(is) = stage.world().character(me) {
        let seen = [
            b"$CyThe dead matter in the room breaks down because of ",
            is.about().short_description.as_bytes(),
            b"'s influence.\n\r",
        ]
        .concat();
        stage.tell_room(room, Line::Colored(&seen), &[me]);
    }
    true
}

/// The corpses that are no player's, heads, and trash. Whether it is a corpse.
fn lies_dead(stage: &impl Magic, room: RoomId) -> Vec<(ItemId, bool)> {
    let world = stage.world();
    let is_dead = |item| {
        let is = world.item(item)?;
        match is.corpse() {
            Some(Corpse::OfMonster(_) | Corpse::OfNobody) if is.values[2] > 0 => Some((item, true)),
            _ => (is.kind == ItemKind::Trash.into()
                || (is.number() == HEAD && world.item_kinds().find(HEAD).is_some()))
            .then_some((item, false)),
        }
    };
    let lies_there = world.items_in(Place::Room(room));
    lies_there.filter_map(is_dead).take(MOST_THINGS).collect()
}
