//! What somebody types to begin a fight, to help in one and to get out of it: `hit`, `kill`, `assist` and
//! `flee`, in act.offensive.c, and [`retreat`].
//!
//! Whoever is badly hurt may run away without typing anything, and so may a monster that is afraid:
//! [`flees`].

use rules::position::Position;

use crate::class::Levels;
use crate::commands::whole;
use crate::fight::{self, Blow, Strikes, is_open};
use crate::find::{People, Wanted, person};
use crate::peace::Peace;
use crate::player::saving;
use crate::pulse::ROUND;
use crate::random::Random;
use crate::skills::Skill;
use crate::spells::saving::Saving;
use crate::spells::working::saves;
use crate::telling::{Act, Line, Stage, Telling, To};
use crate::world::flags::{AffectFlags, MonsterFlags, RoomFlags};
use crate::world::live::{Character, CharacterId, Feeling, Gone, Here, RoomId, World};
use crate::world::number::Direction;
use crate::world::trust;
use crate::{feelings, hunt, learning, movement};

mod retreating;

pub use retreating::retreat;

/// Whoever has begun a fight, or gone into one, waits so long for their next command.
const TO_STRIKE: u32 = ROUND + 2;

// ---- Beginning ----

/// Somebody strikes whom they name: `do_hit`.
pub fn hit(scene: &mut (impl Strikes + Peace), who: CharacterId, argument: &[u8]) {
    if scene.world().in_the_casino(who) {
        return crate::casino::hit(scene, who);
    }
    let world = scene.world();
    let Some(position) = world.character(who).map(|who| who.life().position()) else {
        return;
    };
    if position.is_below(Position::Fighting) {
        return scene.tell(who, "Maybe you should get on your feet first.");
    }
    if scene.is_peaceful_around(who) {
        return scene.tell(who, "You feel too peaceful to contemplate violence.\n\r");
    }
    let name = whole(argument);
    if name.is_empty() {
        return scene.tell(who, "Hit who?\n\r");
    }
    let Some(whom) = person(scene, who, Wanted::read(name), People::Here) else {
        return scene.tell(who, NOT_HERE);
    };
    if whom == who {
        scene.tell(who, "You hit yourself..OUCH!.\n\r");
        let act = Act::new("$n hits $mself, and says OUCH!", who);
        return scene.act(&act.towards(whom), To::Room);
    }
    if let Err(why) = may_strike(scene, who, whom) {
        return match why {
            Why::Unseen => scene.tell(who, NOT_HERE),
            Why::Protected => scene.tell(who, "I'm sorry...you can not hit that player.\n\r"),
            Why::God => scene.tell(who, "Y'know, I really dont think thats a good idea!\n\r"),
            Why::Friend => {
                let text = "$N is just such a good friend, you simply can't hit $M.";
                scene.act(&Act::new(text, who).towards(whom), To::Actor);
            }
        };
    }
    let is_up = matches!(
        position.known(),
        Some(Position::Standing | Position::Mounted)
    );
    if !is_up || scene.world().opponent(who) == Some(whom) {
        return scene.tell(who, "You do the best you can!\n\r");
    }
    let _ = scene.strikes(who, whom, Blow::Plain);
    scene.world_mut().holds_back(who, TO_STRIKE);
}

const NOT_HERE: &str = "They aren't here.\n\r";

enum Why {
    /// A god who does not want to be seen by them.
    Unseen,
    /// Players may not fight all players.
    Protected,
    God,
    /// It is their master, who has charmed them.
    Friend,
}

fn may_strike(scene: &impl Stage, who: CharacterId, whom: CharacterId) -> Result<(), Why> {
    let world = scene.world();
    let (Some(is), Some(them)) = (world.character(who), world.character(whom)) else {
        return Err(Why::Unseen);
    };
    let player = them.player();
    let hides_from = player.map_or(0, |player| i32::from(player.rank.invisible));
    let is_charmed = world
        .flags_of(who)
        .is_some_and(|flags| flags.affected.has(AffectFlags::CHARM));
    if world.rank(who).trust < hides_from {
        Err(Why::Unseen)
    } else if (is.is_player() && them.is_player() || world.is_free_for_all())
        && world.may_attack(who, whom).is_err()
    {
        Err(Why::Protected)
    } else if player.is_some_and(|player| player.is_god()) {
        Err(Why::God)
    } else if is_charmed && world.leader(who) == Some(whom) {
        Err(Why::Friend)
    } else {
        Ok(())
    }
}

/// Everybody strikes with this word, but for a god who has the power: whoever they name dies at once,
/// and nobody gets anything for it. A player loses nothing by it but what they carry: `do_kill`.
pub fn kill(scene: &mut (impl Strikes + Peace + fight::Dying), who: CharacterId, argument: &[u8]) {
    let own = scene.world().rank(who).trust;
    if own < trust::LESSER_GOD {
        return hit(scene, who, argument);
    }
    let name = whole(argument);
    if name.is_empty() {
        return scene.tell(who, "Kill who?\n\r");
    }
    let Some(whom) = person(scene, who, Wanted::read(name), People::Here) else {
        return scene.tell(who, NOT_HERE);
    };
    if whom == who {
        return scene.tell(who, "Your mother would be so sad.. :(\n\r");
    }
    let is_monster = |is: &Character| is.player().is_none();
    let is_monster = scene.world().character(whom).is_some_and(is_monster);
    if own < trust::LORD && !is_monster {
        return;
    }
    let act = |text| Act::new(text, who).towards(whom);
    scene.act(&act("You chop $M to pieces! Ah! The blood!"), To::Actor);
    let felt = Act::new("$N chops you to pieces!", whom).towards(who);
    scene.act(&felt, To::Actor);
    scene.act(&act("$n brutally slays $N"), To::Room);
    if let Some(death) = scene.world_mut().kill(whom) {
        fight::is_slain(scene, death.unrewarded());
    }
}

// ---- Helping ----

/// Whoever has so many around them can be helped by nobody else.
const MOST_AROUND: usize = 6;

/// Somebody strikes whom somebody else fights: `do_assist`.
pub fn assist(scene: &mut (impl Strikes + Peace), who: CharacterId, argument: &[u8]) {
    if scene.is_peaceful_around(who) {
        return scene.tell(who, "No one should need assistance here.\n\r");
    }
    let name = whole(argument);
    let Some(friend) = person(scene, who, Wanted::read(name), People::Here) else {
        return scene.tell(who, "Who do you want to assist?\n\r");
    };
    let world = scene.world();
    let refusal = match world.opponent(who) {
        _ if friend == who => Some("Oh, by all means, help yourself...\n\r"),
        Some(whom) if whom == friend => Some("That would be counterproductive?\n\r"),
        Some(_) => Some("You have your hands full right now\n\r"),
        None if world.attackers(friend).count() >= MOST_AROUND => {
            Some("You can't get close enough to them to assist!\n\r")
        }
        None => None,
    };
    if let Some(refusal) = refusal {
        return scene.tell(who, refusal);
    }
    let Some(whom) = world.opponent(friend) else {
        let act = Act::new("But $E's not fighting anyone.", who).towards(friend);
        return scene.act(&act, To::Actor);
    };
    if world.may_attack(who, whom).is_err() {
        return scene.tell(who, "You're not allowed to kill that person.\n\r");
    }
    let _ = scene.strikes(who, whom, Blow::Plain);
    // It is the one who is helped who waits, as in the server.
    scene.world_mut().holds_back(friend, TO_STRIKE);
}

// ---- Getting away ----

/// Somebody types that they want to get away: `do_flee`.
pub fn flee(scene: &mut (impl movement::Scene + saving::Saving), who: CharacterId) {
    runs(scene, who, true);
}

/// Somebody runs away without a command, out of fear or because they are badly hurt. Whether they are
/// still in the game: on the way they can run into anything.
pub fn flees(
    scene: &mut (impl movement::Scene + saving::Saving),
    who: CharacterId,
) -> Result<Here, Gone> {
    runs(scene, who, false);
    scene.world().still_there(who)
}

/// So often somebody looks for a way out, in a fight and else.
const TRIES: [u32; 2] = [3, 6];
/// Up to this level, whoever runs away loses nothing by it.
const LAST_TO_LOSE_NOTHING: u8 = 3;

const NO_ESCAPE: &[u8] = b"$CRPANIC!$Cw You couldn't escape!$CN\n\r";

fn runs(scene: &mut (impl movement::Scene + saving::Saving), who: CharacterId, is_typed: bool) {
    if !can_run(scene, who, is_typed) {
        return;
    }
    if scene.random().number(1, 9) < 3 {
        return scene.tell(who, Line::Colored(NO_ESCAPE));
    }
    let [in_a_fight, alone] = TRIES;
    let tries = match scene.world().opponent(who) {
        Some(_) => in_a_fight,
        None => alone,
    };
    for _ in 0..tries {
        let way = scene.random().number(0, 5);
        let way = Direction::from_number(way.into());
        let from = scene.world().room_of(who);
        if let Some((from, way)) = from.zip(way)
            && is_safe(scene.world(), from, way)
        {
            return goes(scene, who, from, way);
        }
    }
    scene.tell(who, Line::Colored(NO_ESCAPE));
}

/// What keeps somebody from running, before they look for a way out.
fn can_run(
    scene: &mut (impl movement::Scene + saving::Saving),
    who: CharacterId,
    is_typed: bool,
) -> bool {
    let world = scene.world();
    let (Some(is), Some(has)) = (world.character(who), world.flags_of(who)) else {
        return false;
    };
    if is.life().hit_points() < 1 {
        return false;
    }
    let is_up = !is.life().position().is_below(Position::Fighting);
    let is_webbed = is.causes().effects().any_of(Skill::Web as i16);
    if has.affected.has(AffectFlags::BERSERK) {
        if is_typed {
            scene.tell(who, Line::Colored(b"$CYFlee ???$CR NEVER !$CN\n\r"));
        }
        return false;
    }
    if has.affected.has(AffectFlags::PARALYSIS) {
        return false;
    }
    if world.captor(who).is_some() {
        let text = b"$CYYou struggle to flee but can't!$CN\n\r";
        scene.tell(who, Line::Colored(text));
        return false;
    }
    let sees = |scene: &mut _, text: &'static str, to| {
        Telling::act(scene, &Act::new(text, who).hidden(), to);
    };
    if is_webbed {
        let is_free = saves(scene, who, Saving::Paralysis, 0);
        let (mine, others): (&[u8], _) = match is_free {
            true => (
                b"$CGYou pull free from the sticky webbing!$CN\n\r",
                "$CG$n manages to pull free from the sticky webbing!$CN",
            ),
            false => (
                b"$CrYou are ensared in webs, you cannot move!$CN\n\r",
                "$Cg$n struggles against the webs that hold $m$CN",
            ),
        };
        if !is_free {
            scene.world_mut().holds_back(who, 10 * ROUND);
        }
        scene.tell(who, Line::Colored(mine));
        sees(scene, others, To::Room);
        if !is_free {
            return false;
        }
    }
    if !is_up {
        sees(scene, "$CG$n scrambles madly to $s feet!$CN", To::Room);
        let mine = "$CGPanic-stricken, you scramble to your feet!$CN";
        sees(scene, mine, To::Actor);
        let world = scene.world_mut();
        world.get_up(who);
        world.holds_back(who, 4 * ROUND);
        return false;
    }
    if is_typed && scene.world().opponent(who).is_none() {
        sees(scene, "$CY$n looks around nervously.$CN", To::Room);
        let mine = "$CYYou coward!  From whom are you fleeing?$CN";
        sees(scene, mine, To::Actor);
        return false;
    }
    true
}

/// Whether nothing is in the way there, and nobody dies of it to be there.
fn is_safe(world: &World, from: RoomId, way: Direction) -> bool {
    let to = is_open(world, from, way).and_then(|to| world.room(to));
    to.is_some_and(|to| !to.flags.has(RoomFlags::DEATH))
}

/// They go this way, and whoever rides them leads. Whom they fought has seen the last of them. A player
/// loses experience by it, the more the better they are.
fn goes(
    scene: &mut (impl movement::Scene + saving::Saving),
    who: CharacterId,
    from: RoomId,
    way: Direction,
) {
    let act = |text| Act::new(text, who).hidden();
    scene.act(&act("$CY$n panics, and attempts to flee.$CN"), To::Room);
    let feet = scene.world().rider(who).unwrap_or(who);
    if !movement::step(scene, feet, way) {
        return scene.act(
            &act("$CR$n tries to flee, but is too exhausted!$CN"),
            To::Room,
        );
    }
    if let Some(whom) = scene.world().opponent(who) {
        fears(scene, who, whom);
    }
    let text = b"$CYYou flee head over heels.$CN\n\r";
    scene.tell(who, Line::Colored(text));
    fight::leave(scene, who, from);
}

/// A monster is afraid from now on of whom it runs away from, or is hunted by them, if it attacks
/// people by itself.
fn fears(scene: &mut (impl movement::Scene + saving::Saving), who: CharacterId, whom: CharacterId) {
    let world = scene.world();
    let Some(is) = world.character(who) else {
        return;
    };
    if !is.is_player() {
        return match is.traits().flags.has(MonsterFlags::AGGRESSIVE) {
            false => feelings::begin(scene, Feeling::Fear, who, whom),
            true => hunt::begin(scene, whom, who),
        };
    }
    let theirs = world.character(whom).map(|whom| whom.life().levels());
    let loss = loss(is.life().levels(), theirs.unwrap_or_default());
    if loss > 0 {
        learning::lose(scene, who, loss);
    }
}

/// What a player loses who runs away from somebody: the more the better they are, and nothing if they are
/// no better than the other one. `equal::flee` proves that `do_flee` takes as much.
pub fn loss(own: Levels, theirs: Levels) -> i32 {
    let (own, theirs) = (best(own), best(theirs));
    if own[0] <= LAST_TO_LOSE_NOTHING {
        return 0;
    }
    ((weight(own) - weight(theirs)) * i32::from(own[0])).max(0)
}

/// The four best of their levels, the best one first.
fn best(levels: Levels) -> [u8; 4] {
    let mut best = [0; 4];
    for mut level in levels.0 {
        for place in &mut best {
            if level > *place {
                std::mem::swap(&mut level, place);
            }
        }
    }
    best
}

/// The best level counts whole, the third best half, and the fourth best a third. The second best does not
/// count: `GetSecMaxLev` and `GetThirdMaxLev` of the server are each one place off, which stays so
/// (compat/README.md, found with patch 0302).
fn weight([first, _, third, fourth]: [u8; 4]) -> i32 {
    i32::from(first) + i32::from(third) / 2 + i32::from(fourth) / 3
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn nobody_gains_by_running_away() {
        let (own, theirs) = (Levels(kani::any()), Levels(kani::any()));
        let loss_here = loss(own, theirs);
        assert!(loss_here >= 0);
        // Of two who run away from each other, one at most loses something.
        assert!(loss_here == 0 || loss(theirs, own) == 0);
        assert!(best(own)[0] > LAST_TO_LOSE_NOTHING || loss_here == 0);
        kani::cover!(loss_here > 0, "it costs something");
    }
}
