//! Whoever stands up, sits down, rests, sleeps or wakes: `do_stand`, `do_sit`, `do_rest`, `do_sleep` and
//! `do_wake` of act.move.c in the C++ server.
//!
//! What comes of it is in one table, [`change`]. Only [`takes`] and [`wake`] use it, and they leave the
//! position to the world. During a death, only the speaker's temporary position can change.
//! A blow, a spell and falling off a mount have ways of their own to these two.

use crate::commands::first_that_counts;
use crate::find::{People, Wanted, person};
use crate::telling::{Act, Stage, Telling, To};
use crate::world::code::Coded;
use crate::world::flags::AffectFlags;
use crate::world::live::{CharacterId, Down, World};
use rules::position::Position;

/// What somebody does about their own position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Posture {
    Stand,
    Sit,
    Rest,
    Sleep,
    Wake,
}

impl Posture {
    pub const ALL: [Posture; 5] = [
        Posture::Stand,
        Posture::Sit,
        Posture::Rest,
        Posture::Sleep,
        Posture::Wake,
    ];
}

/// Where that leads. Nobody comes into a fight or into a saddle by it, nor are they wounded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leads {
    /// On their feet, or back in the saddle if they have a mount.
    Up,
    To(Down),
}

/// What whoever does it reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Own {
    /// As what somebody does, without the end of the line. A program can wait for it.
    Act(&'static str),
    Told(&'static str),
}

/// What the others in the room read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Others {
    Nothing,
    /// Only who sees them.
    Seen(&'static str),
    /// Of somebody, if they do not see them.
    Noticed(&'static str),
}

/// What comes of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub own: Own,
    pub others: Others,
    /// None: they stay as they are.
    pub leads: Option<Leads>,
}

const RIDES: Change = refused("Not while riding you don't!\n\r");
const IS_AWAKE: Change = refused("You are already awake...\n\r");

const fn refused(told: &'static str) -> Change {
    Change {
        own: Own::Told(told),
        others: Others::Nothing,
        leads: None,
    }
}

const fn no(text: &'static str) -> Change {
    Change {
        own: Own::Act(text),
        others: Others::Nothing,
        leads: None,
    }
}

const fn yes(own: Own, others: Others, leads: Leads) -> Change {
    Change {
        own,
        others,
        leads: Some(leads),
    }
}

/// The table. The position is none for three kinds of monsters, whose files have a number for it that means
/// nothing. They float.
///
/// No change: the table of commands does not let whoever is in that position do it. Somebody asleep cannot
/// stand up before they are awake, and whom their wounds hold down does not get up by a command. The end of
/// the game has everybody stand up, and does nothing to these either.
///
/// Whoever is stunned cannot type `wake`, but there is a row for it: the procedure of the wraith 3207 takes it,
/// and so will that of the elf 1495, which is not ported yet. So a stun holds them until their next turn, and
/// everybody else as long as it lasts. That is so on purpose, as in C++, until the owner decides about it.
pub const fn change(from: Option<Position>, does: Posture) -> Option<Change> {
    use Others::{Noticed, Seen};
    use Own::{Act, Told};
    use Position::{
        Dead, Fighting, Incapacitated, MortallyWounded, Mounted, Resting, Sitting, Sleeping,
        Standing, Stunned,
    };
    let Some(from) = from else {
        return Some(floats(does));
    };
    Some(match (does, from) {
        (Posture::Wake, Sleeping | Stunned) => yes(
            Told("You wake, and sit up.\n\r"),
            Seen("$n awakens."),
            Leads::To(Down::Sitting),
        ),
        (_, Dead | MortallyWounded | Incapacitated | Stunned)
        | (Posture::Stand | Posture::Sit | Posture::Rest, Sleeping) => return None,

        (Posture::Stand, Resting) => yes(
            Act("$CyYou stop resting, and stand up.$CN"),
            Seen("$Cy$n stops resting, and clambers on $s feet.$CN"),
            Leads::Up,
        ),
        (Posture::Stand, Sitting) => yes(
            Act("$CyYou stand up.$CN"),
            Seen("$Cy$n clambers on $s feet.$CN"),
            Leads::Up,
        ),
        (Posture::Stand, Fighting) => no("Do you not consider fighting as standing?"),
        (Posture::Stand, Standing) => no("You are already standing."),

        (Posture::Sit, Resting) => yes(
            Act("You stop resting, and sit up."),
            Seen("$n stops resting."),
            Leads::To(Down::Sitting),
        ),
        (Posture::Sit, Sitting) => refused("You're sitting already.\n\r"),
        (Posture::Sit, Fighting) => no("Sit down while fighting? are you MAD?"),
        (Posture::Sit, Standing) => yes(
            Act("You sit down."),
            Noticed("$n sits down."),
            Leads::To(Down::Sitting),
        ),

        (Posture::Rest, Resting) => no("You are already resting."),
        (Posture::Rest, Sitting) => yes(
            Act("You rest your tired bones."),
            Seen("$n rests."),
            Leads::To(Down::Resting),
        ),
        (Posture::Rest, Fighting) => no("Rest while fighting? are you MAD?"),
        (Posture::Rest, Standing) => yes(
            Act("You sit down and rest your tired bones."),
            Seen("$n sits down and rests."),
            Leads::To(Down::Resting),
        ),

        (Posture::Sleep, Sleeping) => refused("You are already sound asleep.\n\r"),
        (Posture::Sleep, Resting | Sitting | Standing) => yes(
            Told("You go to sleep.\n\r"),
            Seen("$n lies down and falls asleep."),
            Leads::To(Down::Sleeping),
        ),
        (Posture::Sleep, Fighting) => refused("Sleep while fighting? are you MAD?\n\r"),

        (Posture::Stand | Posture::Sit | Posture::Rest | Posture::Sleep, Mounted) => RIDES,

        (Posture::Wake, Resting | Sitting | Fighting | Standing | Mounted) => IS_AWAKE,
    })
}

/// The row of whoever floats: the `default` of each function in C++. They stay where they are when they stand
/// up, and whoever wants to rest sits.
const fn floats(does: Posture) -> Change {
    use Others::{Noticed, Seen};
    use Own::Act;
    match does {
        Posture::Stand => Change {
            own: Act("You stop floating around, and put your feet on the ground."),
            others: Seen("$n stops floating around, and puts $s feet on the ground."),
            leads: None,
        },
        Posture::Sit => yes(
            Act("You stop floating around, and sit down."),
            Seen("$n stops floating around, and sits down."),
            Leads::To(Down::Sitting),
        ),
        Posture::Rest => yes(
            Act("You stop floating around, and stop to rest your tired bones."),
            Noticed("$n stops floating around, and rests."),
            Leads::To(Down::Sitting),
        ),
        Posture::Sleep => yes(
            Act("You stop floating around, and lie down to sleep."),
            Seen("$n stops floating around, and lie down to sleep."),
            Leads::To(Down::Sleeping),
        ),
        Posture::Wake => IS_AWAKE,
    }
}

fn position(stage: &impl Stage, who: CharacterId) -> Option<Coded<Position>> {
    let is = stage.world().character(who)?;
    Some(stage.last_words().shown_position(who, is.life().position()))
}

fn down(stage: &mut impl Stage, who: CharacterId, to: Down) {
    if !stage.last_words().sits(who, to) {
        stage.world_mut().settles_down(who, to);
    }
}

/// Somebody does it, by a command or because something makes them.
pub fn takes(stage: &mut impl Stage, who: CharacterId, does: Posture) {
    if does == Posture::Sit && stage.world().in_the_casino(who) && !crate::casino::sits(stage, who)
    {
        return;
    }
    if does == Posture::Wake && is_kept_asleep(stage.world(), who) {
        return stage.tell(who, "You can't wake up!\n\r");
    }
    let Some(shown) = position(stage, who) else {
        return;
    };
    let from = shown.known();
    let Some(change) = change(from, does) else {
        return;
    };
    if change.leads == Some(Leads::Up) {
        let effects = stage.world_mut().effects_mut(who);
        if effects.is_some_and(|mut effects| effects.stop_meditating()) {
            let text = "You enter a more conscious state, as you stop meditating.\n\r";
            stage.tell(who, text);
        }
    }
    let at_table = from == Some(Position::Sitting) && stage.world().in_the_casino(who);
    if at_table && matches!(does, Posture::Stand | Posture::Rest) {
        crate::casino::leaves(stage, who);
    }
    match change.own {
        Own::Act(text) => stage.act(&Act::new(text, who), To::Actor),
        Own::Told(text) => stage.tell(who, text),
    }
    match change.others {
        Others::Nothing => {}
        Others::Seen(text) => stage.act(&Act::new(text, who).hidden(), To::Room),
        Others::Noticed(text) => stage.act(&Act::new(text, who), To::Room),
    }
    if at_table && does == Posture::Sleep {
        crate::casino::leaves(stage, who);
    }
    match change.leads {
        None => {}
        Some(Leads::Up) => {
            let mounted = stage.world().mount(who).is_some();
            if !stage.last_words().gets_up(who, mounted) {
                stage.world_mut().get_up(who);
            }
        }
        Some(Leads::To(to)) => down(stage, who, to),
    }
}

/// `wake` alone is for oneself. With a name it is for somebody else in the room.
pub fn wake(stage: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    let (name, _) = first_that_counts(argument);
    if name.is_empty() {
        return takes(stage, who, Posture::Wake);
    }
    if position(stage, who) == Some(Position::Sleeping.into()) {
        let text = "You can't wake people up if you are asleep yourself!\n\r";
        return stage.tell(who, text);
    }
    let Some(whom) = person(stage, who, Wanted::read(&name), People::Here) else {
        return stage.tell(who, "You do not see that person here.\n\r");
    };
    let own = |text| Act::new(text, who).towards(whom);
    if whom == who {
        let act = own("If you want to wake yourself up, just type 'wake'");
        return stage.act(&act, To::Actor);
    }
    if position(stage, whom) != Some(Position::Sleeping.into()) {
        return stage.act(&own("$N is already awake."), To::Actor);
    }
    if is_kept_asleep(stage.world(), whom) {
        return stage.act(&own("You can not wake $M up!"), To::Actor);
    }
    stage.act(&own("You wake $M up."), To::Actor);
    down(stage, whom, Down::Sitting);
    stage.act(&own("You are awakened by $n."), To::Other);
}

/// A spell or a thing lets them sleep, and no word wakes them.
fn is_kept_asleep(world: &World, who: CharacterId) -> bool {
    let flags = world.flags_of(who);
    flags.is_some_and(|flags| flags.affected.has(AffectFlags::SLEEP))
}
