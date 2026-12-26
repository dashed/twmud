//! Lightning strikes a player outdoors, once in a long while: `beware_lightning` in weather.c, with
//! `Phase::Lightning`.

use crate::channels::log::all_gods_read;
use rules::flags::Immunities;

use crate::calendar::weather::Sky;
use crate::class::Class;
use crate::peace::Peace;
use crate::random::Random;
use crate::recovery;
use crate::sight::is_immortal;
use crate::telling::{Act, Attention, Audience, Line, Telling, To};
use crate::world::code::Sector;
use crate::world::flags::{AffectFlags, RoomFlags};
use crate::world::live::{CharacterId, Kind, Settled};

/// Nobody up to this level is struck.
const SPARED: u8 = 30;

/// So often it looks for somebody.
const ROUNDS: u32 = 5000;

pub trait Scene: recovery::Scene + Peace {
    /// Lightning has killed them, and everybody there has read so. Nobody gets experience for it.
    fn dies(&mut self, death: Settled);
}

/// Knows whom lightning struck last. It does not strike them again before somebody else.
#[derive(Clone, Copy, Debug, Default)]
pub struct Lightning {
    last: Option<CharacterId>,
}

impl Lightning {
    /// It may strike now, if there is a thunderstorm.
    pub fn may_strike(&mut self, sky: Sky, game: &mut impl Scene) {
        if sky != Sky::Lightning || game.random().number(0, 1000) < 990 {
            return;
        }
        if game.random().number(0, 1000) < 990 {
            let thunder = "You hear the clap of distant thunder.\n\r";
            game.tell_all(thunder, Audience::Outdoors);
            return;
        }
        for _ in 0..ROUNDS {
            match self.round(game) {
                Round::Struck { who, by } => {
                    self.last = Some(who);
                    strike(game, who, by);
                    return;
                }
                Round::Over => return,
                Round::Again => {}
            }
        }
        all_gods_read(
            game,
            "BUG - over 5000 iterations of beware_lightning. Exiting function.",
        );
    }

    /// Looks for somebody among all who are outdoors. Another round follows if there is anybody, and
    /// the last one of them was not picked.
    fn round(&self, game: &mut impl Scene) -> Round {
        let most = 5 * game.playing().len() as i32;
        let mut round = Round::Over;
        let mut next = game.world().characters().next().map(|(who, _)| who);
        while let Some(who) = next {
            next = game.world().character_before(who);
            if !self.reaches(game, who) {
                continue;
            }
            round = Round::Again;
            if game.random().number(0, most) == 0 {
                round = Round::Over;
                let by = harm(game, who);
                if !is_spared(game, who) {
                    return Round::Struck { who, by };
                }
            }
        }
        round
    }

    fn reaches(&self, game: &impl Scene, who: CharacterId) -> bool {
        let world = game.world();
        let is_player = world
            .character(who)
            .is_some_and(|is| is.kind() == Kind::Player);
        let Some(room) = world.room_of(who).and_then(|room| world.room(room)) else {
            return false;
        };
        is_player
            && !room.flags.has(RoomFlags::INDOORS)
            && room.sector.known() != Some(Sector::Inside)
            && !game.is_peaceful_around(who)
            && self.last != Some(who)
    }
}

enum Round {
    /// These are the hit points that it takes.
    Struck {
        who: CharacterId,
        by: i32,
    },
    /// It strikes nobody.
    Over,
    Again,
}

/// It is drawn for whoever is picked, also if they are spared.
fn harm(game: &mut impl Scene, who: CharacterId) -> i32 {
    let most = recovery::most_hit_points(game, who);
    let flags = game.world().flags_of(who).unwrap_or_default();
    let mut by = game.random().number(1, most) / 2;
    if flags.affected.has(AffectFlags::SANCTUARY) {
        by /= 2;
    }
    if flags.immunity.immune.has(Immunities::ELEC) {
        by /= 4;
    } else if flags.immunity.resistant.has(Immunities::ELEC) {
        by /= 2;
    }
    by.max(0)
}

/// Who has lost their link, gods, beginners, and druids, who are friends of nature.
fn is_spared(game: &impl Scene, who: CharacterId) -> bool {
    let world = game.world();
    let (is, classes) = (world.character(who), world.classes_of(who));
    game.attention(who) == Attention::Away
        || is.is_none_or(|is| {
            is_immortal(is, &game.world().rank(who)) || is.life().level() <= SPARED
        })
        || classes.is_some_and(|classes| classes.set.has(Class::Druid))
}

/// They read it before they feel it: whoever it fells knows what it was.
fn strike(game: &mut impl Scene, who: CharacterId, by: i32) {
    let act = |text: &'static str| Act::new(text, who);
    let room = "$CwKAZAK! $CNa lightning bolt hits $n.  You hear a sick sizzle.";
    let them = "$CwKAZAK! $CNa lightning bolt hits you.  You hear a sick sizzle.";
    game.act(&act(room).hidden(), To::Room);
    game.act(&act(them), To::Actor);
    if by > recovery::most_hit_points(game, who) >> 2 {
        game.act(&act("That Really did HURT!"), To::Actor);
    }
    let everywhere = "*BOOM* The ground rumbles as lightning strikes nearby.\n\r";
    game.tell_all(everywhere, Audience::Outdoors);
    let Some(death) = game.world_mut().hurt(who, by) else {
        return;
    };
    game.act(&act("$n is dead! $CGR.I.P.$CN").hidden(), To::Room);
    game.act(&act("$CrYou are dead!  Sorry...$CN").felt(), To::Actor);
    let name = game
        .world()
        .character(who)
        .map(|is| is.about().short_description.clone());
    let name = name.unwrap_or_default();
    let line =
        |before: &str, after: &str| [before.as_bytes(), name.as_bytes(), after.as_bytes()].concat();
    all_gods_read(game, &line("Thunderstorm killed ", ""));
    game.dies(death.unrewarded().for_the_morgue());
    let told = line(
        "$Cr\n\r   ### ",
        " was just electrocuted to death by lightning!$CN\n\r",
    );
    game.tell_all(Line::Colored(&told), Audience::Everybody);
}
