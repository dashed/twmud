//! Which part of the game does what a command says.

use game::channels::{self, Channel, log};
use game::commands::{Call, CommandNumber, Handler};
use game::doors::{self, Work};
use game::following::{self, Manner};
use game::gods::last_on::laston;
use game::gods::loading::{self, NotYet};
use game::gods::purging::{self, How};
use game::gods::{
    admission, building, events, favors, gaps, judging, links, listings, messages, meteor, places,
    powers, raising, seen, setting, show, shutdown, snoop, stat, strings, system, through,
    tinkering,
};
use game::hunt::Tracked;
use game::monsters::{guard, procedures};
use game::notes::{self, Note};
use game::player::saving::save;
use game::posture::{self, Posture};
use game::presence::temple;
use game::program::deeds::{self, Deed};
use game::skills::feats::use_skill;
use game::skills::mind;
use game::socials;
use game::speech::{self, Aside, Tone};
use game::spells::{together, use_magic};
use game::telling::{Pages, Telling};
use game::world::live::{CharacterId, Poof, Settled};
use game::world::number::Direction;
use game::{
    aliases, asking, attacking, auction, carrying, casino, drinking, fame, fight, giving, guilds,
    idle, looking, mail, masters, movement, notices, oneself, pkill, presence, reading, riding,
    settings, shapes, tag, tells, votes, wearing, who,
};

use crate::missing::Part;
use crate::play::{Doer, Play};

/// What whoever types a command reads that nothing does yet.
pub const MISSING: &str = "This is not ported yet.\n\r";
/// Ident asks the machine of a player for a user name.
pub const LEFT_OUT: [Handler; 1] = [Handler::Ident];
/// What a god reads who types it.
pub const NO_IDENT: &str = "This server asks no machine for the names of its users.\n\r";
/// `chomp`: `purge`, in other words.
const CHOMP: CommandNumber = CommandNumber(349);
/// `follow`, but only the one who does it reads of it.
const SHADOW: CommandNumber = CommandNumber(447);
/// `invisible`, which is for gods. `vis` has the same function.
const INVISIBLE: CommandNumber = CommandNumber(242);
/// `mptrack`, but for something.
const MPOTRACK: CommandNumber = CommandNumber(533);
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
    /// Theirs, if they do this while it is being told.
    pub death: Option<&'a Settled>,
}

type Does = fn(&mut Play<'_, Doer>, Given<'_>);

/// None: nothing does it yet. Every new handler has to be named here.
pub fn doing(handler: Handler) -> Option<Does> {
    let does: Does = match handler {
        Handler::Absolve => |play, given| favors::absolve(play, given.who, given.argument),
        Handler::Action => |play, given| {
            socials::act_out(
                play,
                &play.texts().deeds,
                given.who,
                given.number,
                given.argument,
            )
        },
        Handler::Adrenalize => uses_a_skill,
        Handler::Advance => |play, given| favors::advance(play, given.who, given.argument),
        Handler::Affect => |play, given| oneself::affects(play, given.who),
        Handler::Afk => |play, given| idle::goes_away(play, given.who),
        Handler::Alias => |play, given| aliases::alias(play, given.who, given.argument),
        Handler::Allow => |play, given| admission::allow(play, given.who, given.argument),
        Handler::AnimalFriendship => uses_a_skill,
        Handler::Appraise => uses_a_skill,
        Handler::Ask => |play, given| speech::aside(play, given.who, given.argument, Aside::Ask),
        Handler::Assist => |play, given| attacking::assist(play, given.who, given.argument),
        Handler::At => |play, given| {
            places::at(play, given.who, given.argument, given.call.whose());
        },
        Handler::Attribute => |play, given| oneself::attributes(play, given.who),
        Handler::Auction => |play, given| auction::auction(play, given.who, given.argument),
        Handler::Aura => uses_a_skill,
        Handler::Auth => |play, given| admission::auth(play, given.who, given.argument),
        Handler::Awe => uses_a_skill,
        Handler::Backstab => uses_a_skill,
        Handler::Ban => |play, given| admission::ban(play, given.who, given.argument),
        Handler::Bash => uses_a_skill,
        Handler::Beep => |play, given| play.tell(given.who, "\x07"),
        Handler::Berserk => uses_a_skill,
        Handler::Bet => |play, given| casino::bet(play, given.who, given.argument),
        Handler::Brew => uses_a_skill,
        Handler::Bind => uses_a_skill,
        Handler::Blessing => uses_a_skill,
        Handler::Brainstorm => uses_a_skill,
        Handler::Breath => lets_out_magic,
        Handler::Bug => |play, given| notes::note(play, given.who, given.argument, Note::Bug),
        Handler::Calculate => |play, given| asking::calculate(play, given.who, given.argument),
        Handler::Canibalize => uses_a_skill,
        Handler::Cast => lets_out_magic,
        Handler::Chameleon => uses_a_skill,
        Handler::Channels => |play, given| channels::channels(play, given.who),
        Handler::ChargeElements => uses_a_skill,
        Handler::Close => {
            |play, given| doors::command(play, given.who, given.argument, Work::Close)
        }
        Handler::Cls => |play, given| play.tell(given.who, "\x1b[H\x1b[J"),
        Handler::Cocoon => uses_a_skill,
        Handler::Comm => |play, given| {
            if let Some(channel) = Channel::of(given.number) {
                channels::speak(play, given.who, channel, given.argument);
            }
        },
        Handler::Color | Handler::More | Handler::Plrtog => {
            |play, given| settings::turns(play, given.who, given.number)
        }
        Handler::Commands => |play, given| asking::commands(play, given.who),
        Handler::Compare => |play, given| wearing::compare(play, given.who, given.argument),
        Handler::Consider => |play, given| {
            fight::consider(play, given.who, given.argument, |world, who| {
                procedures::of(world, who).is_some()
            });
        },
        Handler::Contract => uses_a_skill,
        Handler::Create => |play, given| building::create(play, given.who, given.argument),
        Handler::Credits => {
            |play, given| reading::read(play, given.who, &play.texts().writings.credits)
        }
        Handler::Deafen => |play, given| channels::deafen(play, given.who),
        Handler::Csocket => |play, given| links::csocket(play, given.who, given.argument),
        // do_debug is silent in the Linux build. s-linux.h disables mallinfo.
        Handler::Debug => |_, _| {},
        Handler::Deny => |play, given| admission::deny(play, given.who, given.argument),
        Handler::Disarm => uses_a_skill,
        Handler::Dispel => lets_out_magic,
        Handler::Divert => uses_a_skill,
        Handler::Donate => |play, given| carrying::donate(play, given.who, given.argument),
        Handler::Doorbash => uses_a_skill,
        Handler::DrainMana => uses_a_skill,
        Handler::Drink => |play, given| drinking::drink(play, given.who, given.argument),
        Handler::Drop => |play, given| carrying::drop_things(play, given.who, given.argument),
        Handler::Dup => |play, given| loading::duplicate(play, given.who, given.argument),
        Handler::Eat => |play, given| drinking::eat(play, given.who, given.argument),
        Handler::Echo => |play, given| speech::echo(play, given.who, given.argument),
        Handler::EgoWhip => uses_a_skill,
        Handler::Emote => |play, given| speech::emote(play, given.who, given.argument),
        Handler::Enter => |play, given| movement::enter(play, given.who, given.argument),
        Handler::Equipment => |play, given| looking::equipment(play, given.who),
        Handler::Events => |play, given| {
            let game = &mut play.game;
            let text = events::events(&mut game.heart, &mut game.world, given.argument);
            play.tell(given.who, &text);
        },
        Handler::Examine => |play, given| looking::examine(play, given.who, given.argument),
        Handler::Exits => |play, given| looking::exits(play, given.who),
        Handler::Explode => uses_a_skill,
        Handler::Expset => |play, given| favors::exp(play, given.who, given.argument),
        Handler::Farlook => |play, given| looking::far_look(play, given.who, given.argument),
        Handler::Fedit => |play, given| notices::edits(play, given.who, given.argument),
        Handler::Feint => uses_a_skill,
        Handler::Fiddle => |play, given| tinkering::fiddle(play, given.who, given.argument),
        Handler::Find => |play, given| {
            let world = &play.game.world;
            if world.character(given.who).is_some_and(|is| is.is_player()) {
                let colors = world.sees_colors(given.who);
                let text = play.sessions.find(given.argument, colors, play.game);
                if !text.is_empty() {
                    play.tell(given.who, &text);
                }
            }
        },
        Handler::Fire => uses_a_skill,
        Handler::Flags => |play, given| settings::flags(play, given.who),
        Handler::Flail => uses_a_skill,
        Handler::Flee => |play, given| attacking::flee(play, given.who),
        Handler::Follow => |play, given| {
            let manner = match given.number {
                SHADOW => Manner::Shadowing,
                _ => Manner::Openly,
            };
            following::follow(play, given.who, given.argument, manner);
        },
        Handler::Force => |play, given| through::force(play, given.who, given.argument),
        Handler::Forge => |play, given| play.tell(given.who, "There is no clan forger here\n\r"),
        Handler::Form => uses_a_skill,
        Handler::Freeze => |play, given| admission::freeze(play, given.who, given.argument),
        Handler::Fsave => |play, given| notices::saves(play, given.who),
        Handler::Fury => uses_a_skill,
        // Nothing is left of it in the C++ server either.
        Handler::Gain => |_, _| {},
        Handler::Generate => |play, given| tinkering::make(play, given.who, given.argument),
        Handler::Get => |play, given| carrying::get(play, given.who, given.argument),
        Handler::Give => |play, given| giving::give(play, given.who, given.argument),
        Handler::Gateway => uses_a_skill,
        Handler::Gills => uses_a_skill,
        Handler::Gold => |play, given| oneself::gold(play, given.who),
        Handler::Goto => |play, given| places::goto(play, given.who, given.argument),
        Handler::Gouge => uses_a_skill,
        Handler::Grab => |play, given| wearing::grab(play, given.who, given.argument),
        Handler::GreatSight => uses_a_skill,
        Handler::Group => |play, given| following::group(play, given.who, given.argument),
        Handler::GroupAttack => uses_a_skill,
        Handler::Guard => |play, given| guard::guard(play, given.who, given.argument),
        Handler::Guild => |play, given| guilds::commands::guild(play, given.who, given.argument),
        Handler::Help => {
            |play, given| reading::help(play, given.who, given.argument, &play.texts().help)
        }
        Handler::Helptopics => |play, given| reading::topics(play, given.who, &play.texts().help),
        Handler::HeroicRescue => uses_a_skill,
        Handler::Herolist => |play, given| fame::heroes(play, given.who),
        Handler::Hi => |play, given| {
            let text = "You have to type hit - no less, to hit!\n\r";
            play.tell(given.who, text);
        },
        Handler::Hide => uses_a_skill,
        Handler::Highfive => |play, given| socials::high_five(play, given.who, given.argument),
        Handler::Hit => |play, given| attacking::hit(play, given.who, given.argument),
        Handler::HolyWarcry => uses_a_skill,
        Handler::Home => |play, given| places::home(play, given.who, given.argument),
        Handler::Hypnosis => uses_a_skill,
        Handler::Hunt => uses_a_skill,
        Handler::Idea => |play, given| notes::note(play, given.who, given.argument, Note::Idea),
        Handler::IllusionaryShroud => uses_a_skill,
        Handler::Info => |play, given| reading::read(play, given.who, &play.texts().writings.info),
        Handler::InscribeSpellbook => {
            |play, given| tinkering::inscribe(play, given.who, given.argument)
        }
        Handler::Instazone => |play, given| building::instazone(play, given.who, given.argument),
        Handler::Insult => |play, given| socials::insult(play, given.who, given.argument),
        Handler::Inventory => |play, given| looking::inventory(play, given.who),
        Handler::Invis => |play, given| match given.number {
            INVISIBLE => seen::hide(play, given.who, given.argument),
            _ => seen::show(&mut play.game.world, given.who),
        },
        Handler::Invisibility => uses_a_skill,
        Handler::Judge => |play, given| judging::judge(play, given.who, given.argument),
        Handler::Junk => |play, given| carrying::junk(play, given.who, given.argument),
        Handler::Kick => uses_a_skill,
        Handler::Kil => |play, given| {
            let text = "You have to type kill - no less, to kill!\n\r";
            play.tell(given.who, text);
        },
        Handler::Kill => |play, given| attacking::kill(play, given.who, given.argument),
        Handler::Laston => |play, given| laston(play, given.who, given.argument),
        Handler::LayOnHands => uses_a_skill,
        Handler::Leave => |play, given| movement::leave(play, given.who),
        Handler::Levels => |play, given| asking::levels(play, given.who, given.argument),
        Handler::Levitate => uses_a_skill,
        Handler::Limb => uses_a_skill,
        Handler::Load => |play, given| wearing::notch(play, given.who, given.argument),
        Handler::Lock => |play, given| doors::command(play, given.who, given.argument, Work::Lock),
        Handler::Logall => |play, given| admission::logall(play, given.who, given.argument),
        Handler::Look => |play, given| looking::look(play, given.who, given.argument),
        Handler::Lose => |play, given| following::lose(play, given.who, given.argument),
        Handler::Make => |play, given| {
            if let Err(NotYet) = loading::load(play, given.who, given.argument) {
                play.is_missing(Part::Loading);
                play.tell(given.who, MISSING);
            }
        },
        Handler::Mask => |play, given| settings::mask(play, given.who),
        Handler::Meditation => uses_a_skill,
        Handler::Melt => uses_a_skill,
        Handler::Mkick => uses_a_skill,
        Handler::Move => |play, given| {
            let way = i64::from(given.number.0) - 1;
            if let Some(way) = Direction::from_number(way) {
                movement::walk(play, given.who, way);
            }
        },
        Handler::Mount => {
            |play, given| riding::rides(play, given.who, given.number, given.argument)
        }
        Handler::MailCheck => |play, given| mail::checks(play, given.who, true),
        Handler::MailReceive => |play, given| mail::receives(play, given.who),
        Handler::MailSend => |play, given| mail::sends(play, given.who, given.argument),
        Handler::Mpat => |play, given| by_a_program(play, given, Deed::At),
        Handler::Mpforce => |play, given| by_a_program(play, given, Deed::Force),
        Handler::Mpgoto => |play, given| by_a_program(play, given, Deed::GoTo),
        Handler::Mpjunk => |play, given| by_a_program(play, given, Deed::Junk),
        Handler::Mpkill => |play, given| by_a_program(play, given, Deed::Kill),
        Handler::Mpload => |play, given| by_a_program(play, given, Deed::Load),
        Handler::Mppurge => |play, given| by_a_program(play, given, Deed::Purge),
        Handler::Mpquestup => |play, given| {
            if deeds::may(play, given.who) {
                raising::raise(play, given.who, given.argument);
            }
        },
        Handler::Mpsend => |play, given| by_a_program(play, given, Deed::Send),
        Handler::Mpset => |play, given| by_a_program(play, given, Deed::Set),
        Handler::Mpstat => |play, given| lists(play, given, listings::Of::Monsters),
        Handler::Mptrackgo => |play, given| {
            let tracked = match given.number {
                MPOTRACK => Tracked::Something,
                _ => Tracked::Somebody,
            };
            by_a_program(play, given, Deed::Track(tracked));
        },
        Handler::Mptransfer => |play, given| by_a_program(play, given, Deed::Transfer),
        Handler::Mysongs => |play, given| oneself::songs(play, given.who),
        Handler::Myspells => |play, given| oneself::spells(play, given.who),
        Handler::Name => |play, given| oneself::name(play, given.who, given.argument),
        Handler::News => |play, given| reading::read(play, given.who, &play.texts().writings.news),
        Handler::Nohassle => |play, given| judging::nohassle(play, given.who, given.argument),
        Handler::Noshout => |play, given| judging::noshout(play, given.who, given.argument),
        Handler::Nominate => |play, given| votes::nominate(play, given.who, given.argument),
        Handler::NotHere => |play, given| {
            let text = "Sorry, but you cannot do that here!\n\r";
            play.tell(given.who, text);
        },
        Handler::OngoingMana => |play, given| oneself::leeches(play, given.who),
        Handler::Open => |play, given| doors::command(play, given.who, given.argument, Work::Open),
        Handler::Opstat => |play, given| lists(play, given, listings::Of::Items),
        Handler::Order => |play, given| following::order(play, given.who, given.argument),
        Handler::Page => |play, given| {
            messages::page(play, given.who, given.argument, given.call.whose());
        },
        Handler::Palm => uses_a_skill,
        Handler::Passwd => |play, given| admission::chpwd(play, given.who, given.argument),
        Handler::Path => |play, given| game::hunt::path(play, given.who, given.argument),
        Handler::Peek => |play, given| casino::peek(play, given.who),
        Handler::PhantasmalKiller => uses_a_skill,
        Handler::Pick => uses_a_skill,
        Handler::Pinch => uses_a_skill,
        Handler::Pkill => |play, given| pkill::pkill(play, given.who, given.argument),
        Handler::Plate => uses_a_skill,
        Handler::Player => |play, given| looking::player(play, given.who, given.argument),
        Handler::Points => |play, given| oneself::points(play, given.who),
        Handler::Policy => {
            |play, given| reading::read(play, given.who, &play.texts().writings.policy)
        }
        Handler::Poofin => |play, given| seen::poof(play, given.who, Poof::Arrival, given.argument),
        Handler::Poofout => {
            |play, given| seen::poof(play, given.who, Poof::Departure, given.argument)
        }
        Handler::Pose => |play, given| socials::pose(play, &play.texts().deeds, given.who),
        Handler::Pour => |play, given| drinking::pour(play, given.who, given.argument),
        Handler::Probe => uses_a_skill,
        Handler::Practice => |play, given| masters::practice(play, given.who, given.argument),
        Handler::PsiAttack => uses_a_skill,
        Handler::PulseSkill => uses_a_skill,
        Handler::Purge => |play, given| {
            let how = match given.number {
                CHOMP => How::Chomp,
                _ => How::Purge,
            };
            purging::purge(play, given.who, given.argument, how);
        },
        Handler::Push => uses_a_skill,
        Handler::Put => |play, given| carrying::put(play, given.who, given.argument),
        Handler::Qcontrol => {
            |play, given| channels::control_quests(play, given.who, given.argument)
        }
        Handler::Qfunction => |play, given| gaps::qfunc(play, given.who, given.argument),
        Handler::Quaff => lets_out_magic,
        Handler::Qui => |play, given| {
            let text = "You have to write quit - no less, to quit!\n\r";
            play.tell(given.who, text);
        },
        Handler::Questup => |play, given| raising::raise(play, given.who, given.argument),
        Handler::QuickDraw => |play, given| wearing::quick_draw(play, given.who, given.argument),
        Handler::Quit => |play, given| presence::quits(play, given.who),
        Handler::Ration => uses_a_skill,
        Handler::Read => |play, given| looking::read(play, given.who, given.argument),
        Handler::ReadImotd => {
            |play, given| reading::read(play, given.who, &play.texts().writings.today_for_gods)
        }
        Handler::ReadMotd => {
            |play, given| reading::read(play, given.who, &play.texts().writings.today)
        }
        Handler::Recite => lets_out_magic,
        Handler::Reimburse => |play, given| favors::reimburse(play, given.who, given.argument),
        Handler::Remort => |play, given| favors::reincarnate(play, given.who, given.argument),
        Handler::Remove => |play, given| wearing::remove(play, given.who, given.argument),
        Handler::Reply => |play, given| tells::reply(play, given.who, given.argument),
        Handler::Report => |play, given| speech::report(play, given.who, given.argument),
        Handler::Reroll => |play, given| favors::reroll(play, given.who, given.argument),
        Handler::Rescue => uses_a_skill,
        Handler::Rest => |play, given| posture::takes(play, given.who, Posture::Rest),
        Handler::Restore => |play, given| favors::restore(play, given.who, given.argument),
        Handler::Restring => |play, given| {
            play.tell(given.who, "You may only restring in a clan shop\n\r");
            if play.game.world.rank(given.who).trust > 0 {
                let text = "I believe you are looking for the 'string' command.\n\r";
                play.tell(given.who, text);
            }
        },
        Handler::Retreat => |play, given| attacking::retreat(play, given.call),
        Handler::Run => |play, given| movement::run(play, given.who, given.argument),
        Handler::Return => |play, given| shapes::come_back(play, given.who),
        Handler::Rewiz => |play, given| {
            if let Err(why) = play.knows_everybody() {
                let why = format!("Nobody can say who has a save: {why}");
                play.game.log(why.as_bytes());
            }
            play.tell(given.who, "Re-Reading Wizlist and Listwiz.\n\r");
        },
        Handler::Rpsay => {
            |play, given| speech::say(play, given.who, given.argument, Tone::InCharacter)
        }
        Handler::Rsave => |play, given| building::rsave(play, given.who, given.argument),
        Handler::Rload => |play, given| building::rload(play, given.who, given.argument),
        Handler::Rpstat => |play, given| lists(play, given, listings::Of::Room),
        Handler::Sample => uses_a_skill,
        Handler::Save => |play, given| save(play, given.who, true),
        Handler::Say => |play, given| speech::say(play, given.who, given.argument, Tone::Plain),
        Handler::Scan => |play, given| {
            let pulses = looking::scan(play, given.who, given.argument);
            play.game.world.holds_back(given.who, pulses.into());
        },
        Handler::Scatter => |play, given| places::scatter(play, given.who, given.argument),
        Handler::Score => |play, given| oneself::score(play, given.who),
        Handler::Scry => uses_a_skill,
        Handler::Search => uses_a_skill,
        Handler::Set => |play, given| setting::set(play, given.who, given.argument),
        Handler::SetTrap => |play, given| together::lay(play, given.who, given.argument),
        Handler::Setlog => |play, given| log::setlog(play, given.who, given.argument),
        Handler::ShieldPunch => uses_a_skill,
        Handler::Shift => uses_a_skill,
        Handler::Sing => lets_out_magic,
        Handler::Sip => |play, given| drinking::sip(play, given.who, given.argument),
        Handler::Show => |play, given| {
            let world = &play.game.world;
            if world
                .character(given.who)
                .and_then(|is| is.player())
                .is_none()
            {
                return;
            }
            let trust = world.rank(given.who).trust;
            match show::show(world, &play.game.zones, trust, given.argument) {
                Ok(text) => play.page(given.who, &text),
                Err(why) => play.tell(given.who, why),
            }
        },
        Handler::Shutdow => |play, given| {
            play.tell(
                given.who,
                "If you want to shut something down - say so!\n\r",
            );
        },
        Handler::Shutdown => |play, given| shutdown::shutdown(play, given.who, given.argument),
        Handler::Sit => |play, given| posture::takes(play, given.who, Posture::Sit),
        Handler::Sleep => |play, given| posture::takes(play, given.who, Posture::Sleep),
        Handler::Slownames => |play, given| {
            let text = play.sessions.slownames();
            play.tell(given.who, text);
        },
        Handler::Sneak => uses_a_skill,
        Handler::Snoop => |play, given| snoop::snoop(play, given.who, given.argument),
        Handler::SpellShield => uses_a_skill,
        Handler::Spells => {
            |play, given| asking::spells(play, given.who, given.number == ALL_SKILLS)
        }
        Handler::Split => |play, given| following::split(play, given.who, given.argument),
        Handler::Stand => |play, given| posture::takes(play, given.who, Posture::Stand),
        Handler::Stat => |play, given| stat::stat(play, given.who, given.argument),
        Handler::Stats => |play, given| {
            use game::gods::stats::Work;
            let game = &mut *play.game;
            let result = match game.stats.request(given.argument, game.heart.now()) {
                Work::Show => {
                    let text = game.stats.report(
                        &game.world,
                        play.sessions,
                        game.heart.started(),
                        game.heart.now(),
                    );
                    return play.tell(given.who, &text);
                }
                Work::Tell(text) => return play.tell(given.who, text),
                Work::Start => game.files.start_stats(),
                Work::Stop => Ok(()),
                Work::Reset => game.files.reset_stats(),
            };
            if let Err(why) = result {
                game.log(format!("stats: {why}").as_bytes());
            }
        },
        Handler::Stay => |play, given| casino::stay(play, given.who),
        Handler::Steal => uses_a_skill,
        Handler::Stealth => |play, given| seen::stealth(play, given.who, given.argument),
        Handler::String => |play, given| strings::string(play, given.who, given.argument),
        Handler::Stun => uses_a_skill,
        Handler::Suggestion => |play, given| mind::suggest(play, given.call),
        Handler::Swapzone => |play, given| building::swapzone(play, given.who, given.argument),
        Handler::Switch => |play, given| through::switch(play, given.who, given.argument),
        Handler::Tag => |play, given| tag::tag(play, given.who, given.argument),
        Handler::Tan => uses_a_skill,
        Handler::Taste => |play, given| drinking::taste(play, given.who, given.argument),
        Handler::Taunt => uses_a_skill,
        Handler::Teleport => |play, given| places::teleport(play, given.who, given.argument),
        Handler::System => |play, given| system::system(play, given.who, given.argument),
        Handler::Tell => |play, given| tells::tell(play, given.who, given.argument),
        Handler::TellGroup => |play, given| tells::tell_group(play, given.who, given.argument),
        Handler::Temple => |play, given| temple::temple(play, given.who),
        Handler::Terrain => |play, given| asking::terrain(play, given.who),
        Handler::Throw => uses_a_skill,
        Handler::Thrust => uses_a_skill,
        Handler::Time => |play, given| {
            let shown = play.game.calendar.shows();
            asking::time(play, given.who, shown);
        },
        Handler::Title => |play, given| oneself::title(play, given.who, given.argument),
        Handler::Tolerance => uses_a_skill,
        Handler::Track => |play, given| game::hunt::kneel(play, given.who, given.argument),
        Handler::Trans => |play, given| places::transfer(play, given.who, given.argument),
        Handler::Trip => uses_a_skill,
        Handler::Twstory => {
            |play, given| reading::read(play, given.who, &play.texts().writings.story)
        }
        Handler::Typo => |play, given| notes::note(play, given.who, given.argument, Note::Typo),
        Handler::Unalias => |play, given| aliases::unalias(play, given.who, given.argument),
        Handler::Unban => |play, given| admission::unban(play, given.who, given.argument),
        Handler::Unlock => {
            |play, given| doors::command(play, given.who, given.argument, Work::Unlock)
        }
        Handler::Use => lets_out_magic,
        Handler::Users => |play, given| links::users(play, given.who, given.argument),
        Handler::Viewfile => {
            |play, given| notes::view(play, given.who, given.argument, &play.texts().writings)
        }
        Handler::Vote => |play, given| votes::vote(play, given.who, given.argument),
        Handler::Vprint => crate::acting::vprint,
        Handler::Wake => |play, given| posture::wake(play, given.who, given.argument),
        Handler::Wear => |play, given| wearing::wear(play, given.who, given.argument),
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
        Handler::Wield => |play, given| wearing::wield(play, given.who, given.argument),
        Handler::Wimp => |play, given| settings::wimpy(play, given.who, given.argument),
        Handler::Wings => uses_a_skill,
        Handler::Wizcomm => |play, given| powers::show(play, given.who, given.argument),
        Handler::Wizhelp => |play, given| asking::gods_commands(play, given.who),
        Handler::Wizlist => |play, given| fame::gods_by_trust(play, given.who),
        Handler::Wizlistnew => |play, given| fame::gods_by_position(play, given.who),
        Handler::Wizlock => |play, given| admission::wizlock(play, given.who),
        Handler::Wizset => |play, given| powers::wizset(play, given.who, given.argument),
        Handler::Wizrep => |play, given| notes::note(play, given.who, given.argument, Note::Report),
        Handler::World => |play, given| {
            let heart = &play.game.heart;
            let text = asking::world(
                &play.game.world,
                given.who,
                &play.game.calendar,
                play.sessions,
                &machine::local_date(heart.started().0),
                &machine::local_date(heart.now().0),
            );
            play.tell(given.who, &text);
        },
        Handler::Write => |play, given| speech::write(play, given.who, given.argument),
        Handler::Zap => |play, given| meteor::meteor(play, given.who, given.argument),
        Handler::Zexit => |play, given| building::zexit(play, given.who, given.argument),
        Handler::Zreset => |play, given| building::zreset(play, given.who, given.argument),
        Handler::Zones => |play, given| {
            reading::zones(
                play,
                given.who,
                given.argument,
                &play.texts().writings.guides,
            )
        },
        // These are not ported yet. A comment stands here above them all: between them, it would keep rustfmt
        // from this whole `match`.
        Handler::Edit | Handler::Ident => return None,
    };
    Some(does)
}

fn uses_a_skill(play: &mut Play<'_, Doer>, given: Given<'_>) {
    let is_known = use_skill(play, given.call).is_ok();
    debug_assert!(is_known, "a command that uses no skill");
}

fn lets_out_magic(play: &mut Play<'_, Doer>, given: Given<'_>) {
    let is_known = use_magic(play, &given.call);
    debug_assert!(is_known, "a command that lets out no magic");
}

fn lists(play: &mut Play<'_, Doer>, given: Given<'_>, of: listings::Of) {
    listings::list(play, given.who, of, given.argument);
}

fn by_a_program(play: &mut Play<'_, Doer>, given: Given<'_>, deed: Deed) {
    deeds::does(play, deed, given.who, given.death, given.argument);
}
