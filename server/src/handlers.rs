//! Which part of the game does what a command says.

use game::channels::{self, Channel};
use game::commands::{Call, CommandNumber, Handler};
use game::doors::{self, Work};
use game::following::{self, Manner};
use game::skills::feats::use_skill;
use game::skills::{Skill, around};
use game::socials;
use game::speech::{self, Aside, Tone};
use game::spells::use_magic;
use game::telling::{Act, Telling, To};
use game::world::flags::PlayerFlags;
use game::world::live::CharacterId;
use game::world::number::Direction;
use game::{
    asking, attacking, fight, looking, movement, notices, oneself, pkill, presence, reading, tells,
    who,
};

use crate::missing::{Missing, Part};
use crate::play::Play;

/// What whoever types a command reads that nothing does yet.
pub const MISSING: &str = "This is not ported yet.\n\r";
/// `follow`, but only the one who does it reads of it.
const SHADOW: CommandNumber = CommandNumber(447);
/// `whozone`: `who`, but only those who are in the same zone.
const WHOZONE: CommandNumber = CommandNumber(234);
/// `allskills`, which has the same function as `allspells`.
const ALL_SKILLS: CommandNumber = CommandNumber(550);

/// What somebody has typed: which command, and all behind it.
pub struct Given<'a> {
    pub who: CharacterId,
    pub number: CommandNumber,
    pub argument: &'a [u8],
    /// Which command and which argument that is, for what wants to know that somebody may do it now.
    pub call: Call<'a>,
}

type Does = fn(&mut Play<'_, CharacterId>, Given<'_>);

/// None: nothing does it yet. Every new handler has to be named here.
pub fn doing(handler: Handler) -> Option<Does> {
    let does: Does = match handler {
        Handler::Action => |play, given| {
            let texts = play.texts();
            socials::act_out(play, &texts.deeds, given.who, given.number, given.argument);
        },
        Handler::Adrenalize => uses_a_skill,
        Handler::Affect => |play, given| oneself::affects(play, given.who),
        Handler::Afk => |play, given| afk(play, given.who),
        Handler::Ask => |play, given| speech::aside(play, given.who, given.argument, Aside::Ask),
        Handler::Assist => |play, given| attacking::assist(play, given.who, given.argument),
        Handler::Attribute => |play, given| {
            let now = play.game.heart.now();
            oneself::attributes(play, given.who, now);
        },
        Handler::Awe => uses_a_skill,
        Handler::Backstab => |play, given| match Skill::of(given.call.command()) {
            Some(Skill::Circle) => attacking::circle(play, given.call),
            _ => attacking::backstab(play, given.call),
        },
        Handler::Berserk => uses_a_skill,
        Handler::Bind => uses_a_skill,
        Handler::Brainstorm => |play, given| around::brainstorm(play, given.call),
        Handler::Cast => lets_out_magic,
        Handler::Channels => |play, given| channels::channels(play, given.who),
        Handler::Close => {
            |play, given| doors::command(play, given.who, given.argument, Work::Close)
        }
        Handler::Comm => |play, given| {
            if let Some(channel) = Channel::of(given.number) {
                channels::speak(play, given.who, channel, given.argument);
            }
        },
        Handler::Commands => |play, given| asking::commands(play, given.who),
        Handler::Consider => |play, given| {
            // Which kinds of monsters have one is in spec_assign.c.
            play.is_missing(Part::SpecialProcedures);
            fight::consider(play, given.who, given.argument, |_| false);
        },
        Handler::Contract => uses_a_skill,
        Handler::Credits => |play, given| {
            let texts = play.texts();
            reading::read(play, given.who, &texts.writings.credits);
        },
        Handler::Deafen => |play, given| channels::deafen(play, given.who),
        Handler::Divert => |play, given| attacking::divert(play, given.call),
        Handler::EgoWhip => uses_a_skill,
        Handler::Emote => |play, given| speech::emote(play, given.who, given.argument),
        Handler::Equipment => |play, given| looking::equipment(play, given.who),
        Handler::Examine => |play, given| looking::examine(play, given.who, given.argument),
        Handler::Exits => |play, given| looking::exits(play, given.who),
        Handler::Explode => |play, given| around::explode(play, given.call),
        Handler::Farlook => |play, given| looking::far_look(play, given.who, given.argument),
        Handler::Fedit => |play, given| notices::edits(play, given.who, given.argument),
        Handler::Feint => uses_a_skill,
        Handler::Flail => |play, given| around::flail(play, given.call),
        Handler::Flee => |play, given| attacking::flee(play, given.who),
        Handler::Follow => |play, given| {
            let manner = match given.number {
                SHADOW => Manner::Shadowing,
                _ => Manner::Openly,
            };
            following::follow(play, given.who, given.argument, manner);
        },
        Handler::Fsave => |play, given| notices::saves(play, given.who),
        Handler::Fury => uses_a_skill,
        Handler::Gold => |play, given| oneself::gold(play, given.who),
        Handler::Gouge => uses_a_skill,
        Handler::GreatSight => uses_a_skill,
        Handler::Group => |play, given| following::group(play, given.who, given.argument),
        Handler::Help => |play, given| {
            let texts = play.texts();
            reading::help(play, given.who, given.argument, &texts.help);
        },
        Handler::Helptopics => |play, given| {
            let texts = play.texts();
            reading::topics(play, given.who, &texts.help);
        },
        Handler::HeroicRescue => |play, given| attacking::heroic_rescue(play, given.call),
        Handler::Hide => uses_a_skill,
        Handler::Hit => |play, given| attacking::hit(play, given.who, given.argument),
        Handler::IllusionaryShroud => uses_a_skill,
        Handler::Info => |play, given| {
            let texts = play.texts();
            reading::read(play, given.who, &texts.writings.info);
        },
        Handler::Insult => |play, given| socials::insult(play, given.who, given.argument),
        Handler::Inventory => |play, given| looking::inventory(play, given.who),
        Handler::Invisibility => uses_a_skill,
        Handler::Kill => |play, given| attacking::kill(play, given.who, given.argument),
        Handler::Levels => |play, given| asking::levels(play, given.who, given.argument),
        Handler::Levitate => uses_a_skill,
        Handler::Lock => |play, given| doors::command(play, given.who, given.argument, Work::Lock),
        Handler::Look => |play, given| looking::look(play, given.who, given.argument),
        Handler::Lose => |play, given| following::lose(play, given.who, given.argument),
        Handler::Meditation => uses_a_skill,
        Handler::Move => |play, given| {
            let way = i64::from(given.number.0) - 1;
            if let Some(way) = Direction::from_number(way) {
                movement::walk(play, given.who, way);
            }
        },
        Handler::Name => |play, given| oneself::name(play, given.who, given.argument),
        Handler::News => |play, given| {
            let texts = play.texts();
            reading::read(play, given.who, &texts.writings.news);
        },
        Handler::NotHere => |play, given| {
            let text = "Sorry, but you cannot do that here!\n\r";
            play.tell(given.who, text);
        },
        Handler::Open => |play, given| doors::command(play, given.who, given.argument, Work::Open),
        Handler::Order => |play, given| following::order(play, given.who, given.argument),
        Handler::Pinch => uses_a_skill,
        Handler::Pkill => |play, given| pkill::pkill(play, given.who, given.argument),
        Handler::Points => |play, given| {
            let now = play.game.heart.now();
            oneself::points(play, given.who, now);
        },
        Handler::Policy => |play, given| {
            let texts = play.texts();
            reading::read(play, given.who, &texts.writings.policy);
        },
        Handler::Pose => |play, given| {
            let texts = play.texts();
            socials::pose(play, &texts.deeds, given.who);
        },
        Handler::PsiAttack => uses_a_skill,
        Handler::Qcontrol => {
            |play, given| channels::control_quests(play, given.who, given.argument)
        }
        Handler::Quaff => lets_out_magic,
        Handler::Qui => |play, given| {
            let text = "You have to write quit - no less, to quit!\n\r";
            play.tell(given.who, text);
        },
        Handler::Quit => |play, given| presence::quits(play, given.who),
        Handler::ReadImotd => |play, given| {
            let texts = play.texts();
            reading::read(play, given.who, &texts.writings.today_for_gods);
        },
        Handler::ReadMotd => |play, given| {
            let texts = play.texts();
            reading::read(play, given.who, &texts.writings.today);
        },
        Handler::Recite => lets_out_magic,
        Handler::Reply => |play, given| tells::reply(play, given.who, given.argument),
        Handler::Rescue => |play, given| attacking::rescue(play, given.call),
        Handler::Rpsay => {
            |play, given| speech::say(play, given.who, given.argument, Tone::InCharacter)
        }
        Handler::Save => |play, given| presence::saves(play, given.who, true),
        Handler::Say => |play, given| speech::say(play, given.who, given.argument, Tone::Plain),
        Handler::Scan => |play, given| {
            let pulses = looking::scan(play, given.who, given.argument);
            play.game.world.holds_back(given.who, pulses.into());
        },
        Handler::Score => |play, given| {
            let now = play.game.heart.now();
            oneself::score(play, given.who, now);
        },
        Handler::ShieldPunch => uses_a_skill,
        Handler::Sing => lets_out_magic,
        Handler::Sneak => uses_a_skill,
        Handler::SpellShield => uses_a_skill,
        Handler::Spells => {
            |play, given| asking::spells(play, given.who, given.number == ALL_SKILLS)
        }
        Handler::Split => |play, given| following::split(play, given.who, given.argument),
        Handler::Taunt => |play, given| attacking::taunt(play, given.call),
        Handler::Tell => |play, given| tells::tell(play, given.who, given.argument),
        Handler::TellGroup => |play, given| tells::tell_group(play, given.who, given.argument),
        Handler::Terrain => |play, given| asking::terrain(play, given.who),
        Handler::Thrust => uses_a_skill,
        Handler::Time => |play, given| {
            let shown = play.game.calendar.shows();
            asking::time(play, given.who, shown);
        },
        Handler::Tolerance => uses_a_skill,
        Handler::Twstory => |play, given| {
            let texts = play.texts();
            reading::read(play, given.who, &texts.writings.story);
        },
        Handler::Unlock => {
            |play, given| doors::command(play, given.who, given.argument, Work::Unlock)
        }
        Handler::Use => lets_out_magic,
        Handler::Weather => |play, given| {
            let weather = play.game.calendar.weather;
            asking::weather(play, given.who, weather);
        },
        Handler::Where => |play, given| looking::whereabouts(play, given.who, given.argument),
        Handler::Whisper => {
            |play, given| speech::aside(play, given.who, given.argument, Aside::Whisper)
        }
        Handler::Who => |play, given| {
            let in_zone = given.number == WHOZONE;
            who::who(play, given.who, given.argument, in_zone);
        },
        Handler::Wizhelp => |play, given| asking::gods_commands(play, given.who),
        Handler::Write => |play, given| speech::write(play, given.who, given.argument),
        Handler::Zones => |play, given| {
            let texts = play.texts();
            reading::zones(play, given.who, given.argument, &texts.writings.guides);
        },
        Handler::Absolve
        | Handler::Advance
        | Handler::Alias
        | Handler::Allow
        | Handler::AnimalFriendship
        | Handler::Appraise
        | Handler::At
        | Handler::Auction
        | Handler::Aura
        | Handler::Auth
        | Handler::Ban
        | Handler::Bash
        | Handler::Beep
        | Handler::Bet
        | Handler::Blessing
        | Handler::Breath
        | Handler::Brew
        | Handler::Bug
        | Handler::Calculate
        | Handler::Canibalize
        | Handler::Chameleon
        | Handler::ChargeElements
        | Handler::Cls
        | Handler::Cocoon
        | Handler::Color
        | Handler::Compare
        | Handler::Create
        | Handler::Csocket
        | Handler::Debug
        | Handler::Deny
        | Handler::Disarm
        | Handler::Dispel
        | Handler::Donate
        | Handler::Doorbash
        | Handler::DrainMana
        | Handler::Drink
        | Handler::Drop
        | Handler::Dup
        | Handler::Eat
        | Handler::Echo
        | Handler::Edit
        | Handler::Enter
        | Handler::Events
        | Handler::Expset
        | Handler::Fiddle
        | Handler::Find
        | Handler::Fire
        | Handler::Flags
        | Handler::Force
        | Handler::Forge
        | Handler::Form
        | Handler::Freeze
        | Handler::Gain
        | Handler::Gateway
        | Handler::Generate
        | Handler::Get
        | Handler::Gills
        | Handler::Give
        | Handler::Goto
        | Handler::Grab
        | Handler::GroupAttack
        | Handler::Guard
        | Handler::Guild
        | Handler::Herolist
        | Handler::Hi
        | Handler::Highfive
        | Handler::HolyWarcry
        | Handler::Home
        | Handler::Hunt
        | Handler::Hypnosis
        | Handler::Idea
        | Handler::Ident
        | Handler::InscribeSpellbook
        | Handler::Instazone
        | Handler::Invis
        | Handler::Judge
        | Handler::Junk
        | Handler::Kick
        | Handler::Kil
        | Handler::Laston
        | Handler::LayOnHands
        | Handler::Leave
        | Handler::Limb
        | Handler::Load
        | Handler::Logall
        | Handler::MailCheck
        | Handler::MailReceive
        | Handler::MailSend
        | Handler::Make
        | Handler::Mask
        | Handler::Melt
        | Handler::Mkick
        | Handler::More
        | Handler::Mount
        | Handler::Mpat
        | Handler::Mpforce
        | Handler::Mpgoto
        | Handler::Mpjunk
        | Handler::Mpkill
        | Handler::Mpload
        | Handler::Mppurge
        | Handler::Mpquestup
        | Handler::Mpsend
        | Handler::Mpset
        | Handler::Mpstat
        | Handler::Mptrackgo
        | Handler::Mptransfer
        | Handler::Mysongs
        | Handler::Myspells
        | Handler::Nohassle
        | Handler::Nominate
        | Handler::Noshout
        | Handler::OngoingMana
        | Handler::Opstat
        | Handler::Page
        | Handler::Palm
        | Handler::Passwd
        | Handler::Path
        | Handler::Peek
        | Handler::PhantasmalKiller
        | Handler::Pick
        | Handler::Plate
        | Handler::Player
        | Handler::Plrtog
        | Handler::Poofin
        | Handler::Poofout
        | Handler::Pour
        | Handler::Practice
        | Handler::Probe
        | Handler::PulseSkill
        | Handler::Purge
        | Handler::Push
        | Handler::Put
        | Handler::Qfunction
        | Handler::Questup
        | Handler::QuickDraw
        | Handler::Ration
        | Handler::Read
        | Handler::Reimburse
        | Handler::Remort
        | Handler::Remove
        | Handler::Report
        | Handler::Reroll
        | Handler::Rest
        | Handler::Restore
        | Handler::Restring
        | Handler::Retreat
        | Handler::Return
        | Handler::Rewiz
        | Handler::Rload
        | Handler::Rpstat
        | Handler::Rsave
        | Handler::Run
        | Handler::Sample
        | Handler::Scatter
        | Handler::Scry
        | Handler::Search
        | Handler::Set
        | Handler::SetTrap
        | Handler::Setlog
        | Handler::Shift
        | Handler::Show
        | Handler::Shutdow
        | Handler::Shutdown
        | Handler::Sip
        | Handler::Sit
        | Handler::Sleep
        | Handler::Slownames
        | Handler::Snoop
        | Handler::Stand
        | Handler::Stat
        | Handler::Stats
        | Handler::Stay
        | Handler::Steal
        | Handler::Stealth
        | Handler::String
        | Handler::Stun
        | Handler::Suggestion
        | Handler::Swapzone
        | Handler::Switch
        | Handler::System
        | Handler::Tag
        | Handler::Tan
        | Handler::Taste
        | Handler::Teleport
        | Handler::Temple
        | Handler::Throw
        | Handler::Title
        | Handler::Track
        | Handler::Trans
        | Handler::Trip
        | Handler::Typo
        | Handler::Unalias
        | Handler::Unban
        | Handler::Users
        | Handler::Viewfile
        | Handler::Vote
        | Handler::Vprint
        | Handler::Wake
        | Handler::Wear
        | Handler::Wield
        | Handler::Wimp
        | Handler::Wings
        | Handler::Wizcomm
        | Handler::Wizlist
        | Handler::Wizlistnew
        | Handler::Wizlock
        | Handler::Wizrep
        | Handler::Wizset
        | Handler::World
        | Handler::Zap
        | Handler::Zexit
        | Handler::Zreset => return None,
    };
    Some(does)
}

fn lets_out_magic(play: &mut Play<'_, CharacterId>, given: Given<'_>) {
    // Nobody asks for the timer of an effect that begins here.
    play.is_missing(Part::EffectsEnd);
    let is_known = use_magic(play, &given.call);
    debug_assert!(is_known, "a command that lets out no magic");
}

/// What somebody has learned to do. The skills without an entry in `feats` are not there yet.
fn uses_a_skill(play: &mut Play<'_, CharacterId>, given: Given<'_>) {
    let handler = given.call.command().handler();
    if use_skill(play, given.call).is_err() {
        play.game.missing.asks(Missing::Commands(handler));
        play.tell(given.who, MISSING);
    }
}

/// Somebody goes away from their keyboard, or is back: `do_afk`.
pub fn afk<P>(play: &mut Play<'_, P>, who: CharacterId) {
    let world = &mut play.game.world;
    let is_away = !world.has_chosen(who, PlayerFlags::AFK);
    world.choose(who, PlayerFlags::AFK, is_away);
    let (own, others) = match is_away {
        true => ("You are now AFK.\n\r", "$n steps away from the keyboard."),
        false => (
            "You return to the keyboard.\n\r",
            "$n returns to the keyboard.",
        ),
    };
    play.tell(who, own);
    let rank = play.game.world.rank(who);
    let Some(room) = play.game.world.room_of(who) else {
        return;
    };
    let people: Vec<CharacterId> = play.game.world.people(room).collect();
    for one in people {
        let may_know = !rank.stealthy || play.game.world.rank(one).trust >= rank.unseen_below;
        if one != who && may_know {
            play.act(&Act::new(others, who).towards(one), To::Other);
        }
    }
}
