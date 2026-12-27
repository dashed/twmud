//! The game's table of commands, in the order in which the C++ server registers them
//! (`cmd_list` in `cmdtab.c`). The order is a rule of the game: a short word selects the first
//! command that begins with it, so `k` and `ki` are kiss, `kil` the short form that protects
//! from killing by accident, and only `kill` is kill.
//!
//! `conformance/inventory.tsv` has the same table, read from the running C++ server, and a test
//! compares the two row by row. Commands added here go last, in `OURS`.

use std::fmt;

use rules::position::Position::{self, *};

use Handler::*;

/// One registered command. It is its place in the table, and can only be had from there, so two
/// commands with the same number or the same handler are never taken for one another: `mpstat`
/// and `autosplit` both have the number 454.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Command(u16);

/// The number of a command: what the C++ server calls `cmd` in a handler and in a special
/// procedure. Many of those look at it, and eleven numbers belong to two commands each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CommandNumber(pub u16);

impl From<crate::world::number::Direction> for CommandNumber {
    fn from(way: crate::world::number::Direction) -> CommandNumber {
        CommandNumber(u16::from(way.number()) + 1)
    }
}

impl CommandNumber {
    /// That of the command with this whole name. Whoever means a certain command says so in a constant,
    /// and if the table has no such command, nothing is built:
    ///
    /// ```
    /// use game::commands::CommandNumber;
    /// const LOOK: CommandNumber = CommandNumber::of("look");
    /// assert_eq!(LOOK, CommandNumber(15));
    /// ```
    ///
    /// ```compile_fail,E0080
    /// use game::commands::CommandNumber;
    /// const LOOK: CommandNumber = CommandNumber::of("loko");
    /// ```
    ///
    /// # Panics
    ///
    /// There is no such command. Only constants may ask, so it is the compiler that stops:
    /// `nothing-stops-the-game` in .semguard/rules.
    #[must_use]
    pub const fn of(name: &str) -> CommandNumber {
        let mut at = 0;
        while at < TOTAL {
            let row = registered(OURS, at);
            if row.name.len() == name.len() && starts_with(row.name, name) {
                return row.number;
            }
            at += 1;
        }
        // semguard: -nothing-stops-the-game -- it stops the compiler, as only constants may call this
        panic!("no command has this name")
    }

    /// From 1 for north to 6 for down: the commands that walk.
    pub(super) fn walks(self) -> bool {
        self.0 <= 6
    }
}

/// Whether the name of a command begins with this word, for use in constants.
const fn starts_with(one: &str, other: &str) -> bool {
    let (one, other) = (one.as_bytes(), other.as_bytes());
    let mut at = 0;
    while at < one.len() && at < other.len() && one[at] == other[at] {
        at += 1;
    }
    at == other.len()
}

/// What a command takes of whoever uses it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Needs {
    /// The least position in which it can be used.
    pub position: Position,
    /// The least level.
    pub level: u8,
    /// The group that a god must have been given, if it is a command for gods.
    pub group: Option<Group>,
}

/// A group of commands that `wizset` gives to a god. The value is its bit in [`Groups`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
#[repr(u8)]
pub enum Group {
    General = 0,
    Redit = 1,
    Restore = 2,
    Snoop = 3,
    Noshout = 4,
    Poof = 5,
    Force = 6,
    Chpwd = 7,
    Set = 8,
    Slay = 9,
    Load = 10,
    Pload = 11,
    Oload = 12,
    Transfer = 13,
    Purge = 14,
    Shutdown = 15,
    String = 16,
    Reimb = 17,
    Switch = 18,
    System = 19,
    Freeze = 20,
    Absolve = 21,
    Stealth = 22,
    Show = 23,
    Player = 24,
    Ban = 25,
    Stat = 26,
    Advance = 27,
    Judge = 28,
    Echo = 29,
    High = 30,
    Wizset = 31,
}

/// The groups that a character has, as the save has them (`cmdset`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Groups(pub i64);

impl Groups {
    /// One bit for each [`Group`].
    pub const ALL: Groups = Groups(u32::MAX as i64);

    pub const fn with(self, group: Group) -> Groups {
        Groups(self.0 | 1 << group as u8)
    }

    pub const fn without(self, group: Group) -> Groups {
        Groups(self.0 & !(1 << group as u8))
    }

    /// The C++ server asks with an `int`, in which the bit of [`Group::Wizset`] is the sign: so
    /// whoever has any bit from 31 up has that group.
    pub fn has(self, group: Group) -> bool {
        self.0 & i64::from(1i32 << group as u8) != 0
    }
}

impl Command {
    /// The command that a word selects: the first one that begins with it.
    pub fn find(word: &[u8]) -> Option<Command> {
        if word.is_empty() {
            return None;
        }
        Command::all().find(|command| command.name().as_bytes().starts_with(word))
    }

    /// Every command, in the order of the table.
    pub fn all() -> impl Iterator<Item = Command> {
        (0..TOTAL as u16).map(Command)
    }

    /// Whether this row is one that can be compared with the C++ server.
    pub fn is_original(&self) -> bool {
        usize::from(self.0) < COMMANDS.len()
    }

    /// No two commands have the same one.
    pub fn name(self) -> &'static str {
        self.registration().name
    }

    pub fn number(self) -> CommandNumber {
        self.registration().number
    }

    pub fn handler(self) -> Handler {
        self.registration().handler
    }

    /// What somebody must be like to use it.
    pub fn needs(self) -> Needs {
        self.registration().needs
    }

    fn registration(self) -> &'static Registration {
        registered(OURS, usize::from(self.0))
    }
}

impl fmt::Debug for Command {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Command({})", self.name())
    }
}

struct Registration {
    name: &'static str,
    number: CommandNumber,
    handler: Handler,
    needs: Needs,
}

const fn command(
    name: &'static str,
    number: u16,
    handler: Handler,
    position: Position,
) -> Registration {
    Registration {
        name,
        number: CommandNumber(number),
        handler,
        needs: Needs {
            position,
            level: 0,
            group: None,
        },
    }
}

impl Registration {
    const fn at_level(mut self, level: u8) -> Registration {
        self.needs.level = level;
        self
    }

    const fn of(mut self, group: Group) -> Registration {
        self.needs.group = Some(group);
        self
    }
}

/// What does the work of a command: the functions of the C++ server, without their `do_`. One
/// can serve many commands, as [`Handler::Action`] does the socials, and tells them apart by
/// their [`CommandNumber`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Handler {
    Absolve,
    Action,
    Adrenalize,
    Advance,
    Affect,
    Afk,
    Alias,
    Allow,
    AnimalFriendship,
    Appraise,
    Ask,
    Assist,
    At,
    Attribute,
    Auction,
    Aura,
    Auth,
    Awe,
    Backstab,
    Ban,
    Bash,
    Beep,
    Berserk,
    Bet,
    Bind,
    Blessing,
    Brainstorm,
    Breath,
    Brew,
    Bug,
    Calculate,
    Canibalize,
    Cast,
    Chameleon,
    Channels,
    ChargeElements,
    Close,
    Cls,
    Cocoon,
    Color,
    Comm,
    Commands,
    Compare,
    Consider,
    Contract,
    Create,
    Credits,
    Csocket,
    Deafen,
    Debug,
    Deny,
    Disarm,
    Dispel,
    Divert,
    Donate,
    Doorbash,
    DrainMana,
    Drink,
    Drop,
    Dup,
    Eat,
    Echo,
    Edit,
    EgoWhip,
    Emote,
    Enter,
    Equipment,
    Events,
    Examine,
    Exits,
    Explode,
    Expset,
    Farlook,
    Fedit,
    Feint,
    Fiddle,
    Find,
    Fire,
    Flags,
    Flail,
    Flee,
    Follow,
    Force,
    Forge,
    Form,
    Freeze,
    Fsave,
    Fury,
    Gain,
    Gateway,
    Generate,
    Get,
    Gills,
    Give,
    Gold,
    Goto,
    Gouge,
    Grab,
    GreatSight,
    Group,
    GroupAttack,
    Guard,
    Guild,
    Help,
    Helptopics,
    HeroicRescue,
    Herolist,
    Hi,
    Hide,
    Highfive,
    Hit,
    HolyWarcry,
    Home,
    Hunt,
    Hypnosis,
    Idea,
    Ident,
    IllusionaryShroud,
    Info,
    InscribeSpellbook,
    Instazone,
    Insult,
    Inventory,
    Invis,
    Invisibility,
    Judge,
    Junk,
    Kick,
    Kil,
    Kill,
    Laston,
    LayOnHands,
    Leave,
    Levels,
    Levitate,
    Limb,
    Load,
    Lock,
    Logall,
    Look,
    Lose,
    MailCheck,
    MailReceive,
    MailSend,
    Make,
    Mask,
    Meditation,
    Melt,
    Mkick,
    More,
    Mount,
    Move,
    Mpat,
    Mpforce,
    Mpgoto,
    Mpjunk,
    Mpkill,
    Mpload,
    Mppurge,
    Mpquestup,
    Mpsend,
    Mpset,
    Mpstat,
    Mptrackgo,
    Mptransfer,
    Mysongs,
    Myspells,
    Name,
    News,
    Nohassle,
    Nominate,
    Noshout,
    NotHere,
    OngoingMana,
    Open,
    Opstat,
    Order,
    Page,
    Palm,
    Passwd,
    Path,
    Peek,
    PhantasmalKiller,
    Pick,
    Pinch,
    Pkill,
    Plate,
    Player,
    Plrtog,
    Points,
    Policy,
    Poofin,
    Poofout,
    Pose,
    Pour,
    Practice,
    Probe,
    PsiAttack,
    PulseSkill,
    Purge,
    Push,
    Put,
    Qcontrol,
    Qfunction,
    Quaff,
    Questup,
    Qui,
    QuickDraw,
    Quit,
    Ration,
    Read,
    ReadImotd,
    ReadMotd,
    Recite,
    Reimburse,
    Remort,
    Remove,
    Reply,
    Report,
    Reroll,
    Rescue,
    Rest,
    Restore,
    Restring,
    Retreat,
    Return,
    Rewiz,
    Rload,
    Rpsay,
    Rpstat,
    Rsave,
    Run,
    Sample,
    Save,
    Say,
    Scan,
    Scatter,
    Score,
    Scry,
    Search,
    Set,
    SetTrap,
    Setlog,
    ShieldPunch,
    Shift,
    Show,
    Shutdow,
    Shutdown,
    Sing,
    Sip,
    Sit,
    Sleep,
    Slownames,
    Sneak,
    Snoop,
    SpellShield,
    Spells,
    Split,
    Stand,
    Stat,
    Stats,
    Stay,
    Steal,
    Stealth,
    String,
    Stun,
    Suggestion,
    Swapzone,
    Switch,
    System,
    Tag,
    Tan,
    Taste,
    Taunt,
    Teleport,
    Tell,
    TellGroup,
    Temple,
    Terrain,
    Throw,
    Thrust,
    Time,
    Title,
    Tolerance,
    Track,
    Trans,
    Trip,
    Twstory,
    Typo,
    Unalias,
    Unban,
    Unlock,
    Use,
    Users,
    Viewfile,
    Vote,
    Vprint,
    Wake,
    Wear,
    Weather,
    Where,
    Whisper,
    Who,
    Wield,
    Wimp,
    Wings,
    Wizcomm,
    Wizhelp,
    Wizlist,
    Wizlistnew,
    Wizlock,
    Wizrep,
    Wizset,
    World,
    Write,
    Zap,
    Zexit,
    Zones,
    Zreset,
}

static COMMANDS: [Registration; 572] = [
    command("north", 1, Move, Standing),
    command("east", 2, Move, Standing),
    command("south", 3, Move, Standing),
    command("west", 4, Move, Standing),
    command("up", 5, Move, Standing),
    command("down", 6, Move, Standing),
    command("enter", 7, Enter, Fighting),
    command("exits", 8, Exits, Resting),
    command("kiss", 9, Action, Resting),
    command("get", 10, Get, Resting),
    command("drink", 11, Drink, Resting),
    command("eat", 12, Eat, Resting),
    command("wear", 13, Wear, Resting),
    command("wield", 14, Wield, Resting),
    command("look", 15, Look, Resting),
    command("score", 16, Score, Dead),
    command("say", 17, Say, Resting),
    command("shout", 18, Comm, Resting).at_level(2),
    command("tell", 19, Tell, Resting),
    command("inventory", 20, Inventory, Dead),
    command("qui", 21, Qui, Dead),
    command("bounce", 22, Action, Standing),
    command("smile", 23, Action, Resting),
    command("dance", 24, Action, Standing),
    command("kil", 25, Kil, Fighting),
    command("cackle", 26, Action, Resting),
    command("laugh", 27, Action, Resting),
    command("giggle", 28, Action, Resting),
    command("shake", 29, Action, Resting),
    command("puke", 30, Action, Resting),
    command("growl", 31, Action, Resting),
    command("scream", 32, Action, Resting),
    command("insult", 33, Insult, Resting),
    command("comfort", 34, Action, Resting),
    command("nod", 35, Action, Resting),
    command("sigh", 36, Action, Resting),
    command("sulk", 37, Action, Resting),
    command("help", 38, Help, Dead),
    command("who", 39, Who, Dead),
    command("emote", 40, Emote, Resting).at_level(1),
    command("echo", 41, Echo, Sleeping).at_level(1),
    command("stand", 42, Stand, Resting),
    command("sit", 43, Sit, Resting),
    command("rest", 44, Rest, Resting),
    command("sleep", 45, Sleep, Sleeping),
    command("wake", 46, Wake, Sleeping),
    command("force", 47, Force, Sleeping).of(Group::Force),
    command("transfer", 48, Trans, Sleeping).of(Group::Transfer),
    command("hug", 49, Action, Resting),
    command("snuggle", 50, Action, Resting),
    command("cuddle", 51, Action, Resting),
    command("nuzzle", 52, Action, Resting),
    command("cry", 53, Action, Resting),
    command("news", 54, News, Sleeping),
    command("equipment", 55, Equipment, Sleeping),
    command("buy", 56, NotHere, Standing),
    command("sell", 57, NotHere, Standing),
    command("value", 58, NotHere, Standing),
    command("list", 59, NotHere, Standing),
    command("drop", 60, Drop, Resting),
    command("goto", 61, Goto, Sleeping).of(Group::General),
    command("weather", 62, Weather, Resting),
    command("read", 63, Read, Resting),
    command("pour", 64, Pour, Standing),
    command("grab", 65, Grab, Resting),
    command("remove", 66, Remove, Resting),
    command("put", 67, Put, Resting),
    command("shutdow", 68, Shutdow, Dead),
    command("save", 69, Save, Sleeping),
    command("hi", 70, Hi, Fighting),
    command("string", 71, String, Sleeping).of(Group::String),
    command("give", 72, Give, Resting),
    command("quit", 73, Quit, Dead),
    command("stat", 74, Stat, Dead).of(Group::Stat),
    command("guard", 75, Guard, Standing).at_level(1),
    command("time", 76, Time, Dead),
    command("load", 77, Make, Dead).of(Group::Load),
    command("purge", 78, Purge, Dead).of(Group::Purge),
    command("shutdown", 79, Shutdown, Dead).of(Group::Shutdown),
    command("idea", 80, Idea, Dead),
    command("typo", 81, Typo, Dead),
    command("bug", 82, Bug, Dead),
    command("whisper", 83, Whisper, Resting),
    command("cast", 84, Cast, Sitting).at_level(1),
    command("at", 85, At, Dead).of(Group::General),
    command("ask", 86, Ask, Resting),
    command("order", 87, Order, Resting).at_level(1),
    command("sip", 88, Sip, Resting),
    command("taste", 89, Taste, Resting),
    command("snoop", 90, Snoop, Dead).of(Group::Snoop),
    command("follow", 91, Follow, Resting),
    command("rent", 92, NotHere, Standing).at_level(1),
    command("offer", 93, NotHere, Standing).at_level(1),
    command("poke", 94, Action, Resting),
    command("advance", 95, Advance, Dead).of(Group::Advance),
    command("accuse", 96, Action, Sitting),
    command("grin", 97, Action, Resting),
    command("bow", 98, Action, Standing),
    command("open", 99, Open, Sitting),
    command("close", 100, Close, Sitting),
    command("lock", 101, Lock, Sitting),
    command("unlock", 102, Unlock, Sitting),
    command("leave", 103, Leave, Standing),
    command("applaud", 104, Action, Resting),
    command("blush", 105, Action, Resting),
    command("burp", 106, Action, Resting),
    command("chuckle", 107, Action, Resting),
    command("clap", 108, Action, Resting),
    command("cough", 109, Action, Resting),
    command("curtsey", 110, Action, Standing),
    command("fart", 111, Action, Resting),
    command("flip", 112, Action, Standing),
    command("fondle", 113, Action, Resting),
    command("frown", 114, Action, Resting),
    command("gasp", 115, Action, Resting),
    command("glare", 116, Action, Resting),
    command("groan", 117, Action, Resting),
    command("grope", 118, Action, Resting),
    command("hiccup", 119, Action, Resting),
    command("lick", 120, Action, Resting),
    command("love", 121, Action, Resting),
    command("moan", 122, Action, Resting),
    command("nibble", 123, Action, Resting),
    command("pout", 124, Action, Resting),
    command("purr", 125, Action, Resting),
    command("ruffle", 126, Action, Standing),
    command("shiver", 127, Action, Resting),
    command("shrug", 128, Action, Resting),
    command("sing", 129, Sing, Resting).at_level(1),
    command("slap", 130, Action, Resting),
    command("smirk", 131, Action, Resting),
    command("snap", 132, Action, Resting),
    command("sneeze", 133, Action, Resting),
    command("snicker", 134, Action, Resting),
    command("sniff", 135, Action, Resting),
    command("snore", 136, Action, Sleeping),
    command("spit", 137, Action, Standing),
    command("squeeze", 138, Action, Resting),
    command("stare", 139, Action, Resting),
    command("strut", 140, Action, Standing),
    command("thank", 141, Action, Resting),
    command("twiddle", 142, Action, Resting),
    command("wave", 143, Action, Resting),
    command("whistle", 144, Action, Resting),
    command("wiggle", 145, Action, Standing),
    command("wink", 146, Action, Resting),
    command("yawn", 147, Action, Resting),
    command("snowball", 148, Action, Standing),
    command("write", 149, Write, Standing).at_level(1),
    command("hold", 150, Grab, Resting).at_level(1),
    command("flee", 151, Flee, Fighting).at_level(1),
    command("sneak", 152, Sneak, Standing).at_level(1),
    command("hide", 153, Hide, Resting).at_level(1),
    command("backstab", 154, Backstab, Standing).at_level(1),
    command("pick", 155, Pick, Standing).at_level(1),
    command("steal", 156, Steal, Standing).at_level(1),
    command("bash", 157, Bash, Fighting).at_level(1),
    command("rescue", 158, Rescue, Fighting).at_level(1),
    command("kick", 159, Kick, Fighting).at_level(1),
    command("french", 160, Action, Resting),
    command("comb", 161, Action, Resting),
    command("massage", 162, Action, Resting),
    command("tickle", 163, Action, Resting),
    command("practice", 164, Practice, Resting).at_level(1),
    command("pat", 165, Action, Resting),
    command("examine", 166, Examine, Sitting),
    command("take", 167, Get, Resting),
    command("info", 168, Info, Sleeping),
    command("'", 169, Say, Resting),
    command("practise", 170, Practice, Resting).at_level(1),
    command("curse", 171, Action, Resting),
    command("use", 172, Use, Sitting).at_level(1),
    command("where", 173, Where, Dead).at_level(1),
    command("levels", 174, Levels, Dead),
    command("reroll", 175, Reroll, Dead).of(Group::High),
    command("pray", 176, Action, Sitting),
    command("suggestion", 177, Suggestion, Sitting),
    command("beg", 178, Action, Resting),
    command("kill", 179, Kill, Fighting),
    command("cringe", 180, Action, Resting),
    command("daydream", 181, Action, Sleeping),
    command("fume", 182, Action, Resting),
    command("grovel", 183, Action, Resting),
    command("hit", 184, Hit, Sitting),
    command("nudge", 185, Action, Resting),
    command("peer", 186, Action, Resting),
    command("point", 187, Action, Resting),
    command("wonder", 188, Action, Resting),
    command("numberonee", 189, Action, Resting),
    command("snarl", 190, Action, Resting),
    command("prank", 191, Action, Resting),
    command("steam", 192, Action, Resting),
    command("numberfivb", 193, Action, Resting),
    command("numberfoua", 194, Action, Resting),
    command("think", 195, Comm, Resting).of(Group::General),
    command("numberthrec", 196, Action, Resting),
    command("worship", 197, Action, Resting),
    command("yodel", 198, Action, Resting),
    command("brief", 199, Plrtog, Dead),
    command("wizlist", 200, Wizlistnew, Dead),
    command("consider", 201, Consider, Resting),
    command("group", 202, Group, Resting).at_level(1),
    command("restore", 203, Restore, Dead).of(Group::Restore),
    command("return", 204, Return, Standing),
    command("switch", 205, Switch, Dead).of(Group::Switch),
    command("quaff", 206, Quaff, Resting),
    command("recite", 207, Recite, Standing),
    command("users", 208, Users, Dead).of(Group::General),
    command("pose", 209, Pose, Standing),
    command("noshout", 210, Noshout, Sleeping).of(Group::Noshout),
    command("wizhelp", 211, Wizhelp, Sleeping).of(Group::General),
    command("credits", 212, Credits, Dead),
    command("compact", 213, Plrtog, Dead),
    command(":", 214, Emote, Resting),
    command("deafen", 215, Deafen, Sleeping).at_level(1),
    command("slay", 216, Kill, Standing).of(Group::Slay),
    command("wimpy", 217, Wimp, Dead),
    command("junk", 218, Junk, Resting).at_level(1),
    command("deposit", 219, NotHere, Resting).at_level(1),
    command("withdraw", 220, NotHere, Resting).at_level(1),
    command("balance", 221, NotHere, Resting).at_level(1),
    command("nohassle", 222, Nohassle, Dead).of(Group::General),
    command("system", 223, System, Dead).of(Group::System),
    command("pull", 224, NotHere, Standing).at_level(1),
    command("stealth", 225, Stealth, Dead).of(Group::Stealth),
    command("edit", 226, Edit, Dead).of(Group::Redit),
    command("@set", 227, Set, Dead).of(Group::Set),
    command("rsave", 228, Rsave, Dead).of(Group::Redit),
    command("rload", 229, Rload, Dead).of(Group::Redit),
    command("track", 230, Track, Standing),
    command("wizlock", 231, Wizlock, Dead).of(Group::High),
    command("highfive", 232, Highfive, Dead).at_level(1),
    command("title", 233, Title, Dead).at_level(1),
    command("whozone", 234, Who, Dead),
    command("assist", 235, Assist, Fighting),
    command("attribute", 236, Attribute, Dead).at_level(1),
    command("world", 237, World, Dead),
    command("allspells", 238, Spells, Dead),
    command("breath", 239, Breath, Fighting),
    command("show", 240, Show, Dead).of(Group::Show),
    command("debug", 241, Debug, Dead).of(Group::High),
    command("invisible", 242, Invis, Dead).of(Group::General),
    command("gain", 243, Gain, Dead).at_level(1),
    command("instazone", 244, Instazone, Dead).of(Group::Redit),
    command("disarm", 245, Disarm, Fighting).at_level(1),
    command("bonk", 246, Action, Sitting).at_level(1),
    command("chpwd", 247, Passwd, Sitting).of(Group::Chpwd),
    command("fill", 248, NotHere, Sitting),
    command("quickdraw", 249, QuickDraw, Fighting).at_level(1),
    command("path", 251, Path, Dead).of(Group::High),
    command("dispel", 252, Dispel, Resting).at_level(1),
    command("leeches", 253, OngoingMana, Sleeping).at_level(1),
    command("create", 254, Create, Standing).of(Group::Redit),
    command("poofin", 255, Poofin, Standing).of(Group::Poof),
    command("poofout", 256, Poofout, Standing).of(Group::Poof),
    command("vis", 257, Invis, Resting).at_level(1),
    command("split", 258, Split, Resting).at_level(1),
    command("spells", 259, Myspells, Sleeping).at_level(1),
    command("berserk", 260, Berserk, Fighting).at_level(1),
    command("zzitre", 261, Action, Resting),
    command("flirt", 262, Action, Resting),
    command("disagree", 263, Action, Resting),
    command("duck", 264, Action, Resting),
    command("duh", 265, Action, Resting),
    command("flash", 266, Action, Resting),
    command("flex", 267, Action, Resting),
    command("flipoff", 268, Action, Resting),
    command("froth", 269, Action, Resting),
    command("gibber", 270, Action, Resting),
    command("gloat", 271, Action, Resting),
    command("grimace", 272, Action, Resting),
    command("grumble", 273, Action, Resting),
    command("grunt", 274, Action, Resting),
    command("guffaw", 275, Action, Resting),
    command("hop", 276, Action, Resting),
    command("hum", 277, Action, Resting),
    command("howl", 278, Action, Resting),
    command("bum", 279, Action, Resting),
    command("ignore", 280, Action, Resting),
    command("scratch", 281, Action, Resting),
    command("jump", 282, Action, Standing),
    command("rkick", 283, Action, Standing),
    command("mock", 284, Action, Resting),
    command("pant", 285, Action, Resting),
    command("suck", 286, Action, Resting),
    command("putz", 287, Action, Resting),
    command("puzzle", 288, Action, Resting),
    command("recoil", 289, Action, Resting),
    command("roll", 290, Action, Resting),
    command("tongue", 291, Action, Resting),
    command("spank", 292, Action, Resting),
    command("startle", 293, Action, Resting),
    command("tackle", 294, Action, Resting),
    command("tap", 295, Action, Resting),
    command("taunt", 296, Taunt, Fighting).at_level(1),
    command("whine", 297, Action, Resting),
    command("yuck", 298, Action, Resting),
    command("compose", 299, Action, Resting),
    command("piss", 301, Action, Resting),
    command("shit", 302, Action, Resting),
    command("rock", 303, Action, Resting),
    command("raise", 304, Action, Resting),
    command("drool", 305, Action, Resting),
    command("ponder", 306, Action, Resting),
    command("bleed", 307, Action, Resting),
    command("beep", 308, Action, Resting),
    command("apologize", 309, Action, Resting),
    command("melt", 310, Melt, Resting),
    command("ack", 311, Action, Resting),
    command("bite", 312, Action, Resting),
    command("boggle", 313, Action, Resting),
    command("bored", 314, Action, Resting),
    command("cheer", 315, Action, Resting),
    command("caress", 316, Action, Resting),
    command("crumple", 317, Action, Resting),
    command("die", 318, Action, Resting),
    command("punch", 319, Action, Resting),
    command("commands", 320, Commands, Sleeping),
    command("report", 321, Report, Resting),
    command("zreset", 322, Zreset, Sleeping).of(Group::Redit),
    command("gtell", 323, TellGroup, Resting),
    command("alias", 324, Alias, Dead),
    command("unalias", 325, Unalias, Dead),
    command("chameleon", 326, Chameleon, Standing),
    command("push", 327, Push, Standing),
    command("farlook", 328, Farlook, Standing),
    command("fire", 329, Fire, Standing),
    command("notch", 330, Load, Resting),
    command("form", 331, Form, Fighting),
    command("throw", 332, Throw, Standing),
    command("scan", 333, Scan, Standing),
    command("run", 334, Run, Standing),
    command("cls", 335, Cls, Dead),
    command("noise", 336, Beep, Dead),
    command("display", 337, Plrtog, Dead),
    command("aggressive", 338, Plrtog, Dead),
    command("freeze", 339, Freeze, Dead).of(Group::Freeze),
    command("exp", 340, Expset, Dead).of(Group::High),
    command("color", 341, Color, Dead),
    command("mask", 342, Mask, Dead).of(Group::Poof),
    command("bet", 343, Bet, Sitting),
    command("stay", 344, Stay, Sitting),
    command("peek", 345, Peek, Sitting),
    command("log", 346, Comm, Dead).of(Group::General),
    command("notell", 347, Plrtog, Dead),
    command("flags", 348, Flags, Dead),
    command("chomp", 349, Purge, Fighting).of(Group::Purge),
    command("autoexit", 350, Plrtog, Dead),
    command("helptopics", 351, Helptopics, Dead).at_level(1),
    command("csocket", 352, Csocket, Dead).of(Group::Transfer),
    command("tag", 353, Tag, Resting).at_level(1),
    command("viewfile", 354, Viewfile, Dead).of(Group::Show),
    command("anvil", 355, Action, Standing),
    command("bullshit", 356, Action, Resting),
    command("slurp", 357, Action, Resting),
    command("strip", 358, Action, Resting),
    command("sad", 359, Action, Resting),
    command("hunt", 360, Hunt, Standing),
    command("thrust", 361, Thrust, Fighting),
    command("ration", 362, Ration, Standing),
    command("stun", 363, Stun, Fighting),
    command("befriend", 364, AnimalFriendship, Standing),
    command("shield", 365, SpellShield, Standing),
    command("great sight", 366, GreatSight, Standing),
    command("retreat", 367, Retreat, Fighting),
    command("phantkiller", 368, PhantasmalKiller, Fighting),
    command("adrenalize", 369, Adrenalize, Standing),
    command("ggate", 370, Gateway, Standing),
    command("judge", 371, Judge, Standing).of(Group::Judge),
    command("vanish", 372, Invisibility, Standing),
    command("canibalize", 373, Canibalize, Standing),
    command("illusion", 374, IllusionaryShroud, Standing),
    command("trip", 375, Trip, Fighting),
    command("circle", 376, Backstab, Fighting),
    command("search", 377, Search, Standing),
    command("more", 378, More, Dead),
    command("levitate", 379, Levitate, Standing),
    command("cocoon", 380, Cocoon, Standing),
    command("shift", 381, Shift, Standing),
    command("drain", 382, DrainMana, Fighting),
    command("lgate", 383, Gateway, Standing),
    command("hypnotize", 384, Hypnosis, Standing),
    command("meditate", 385, Meditation, Standing),
    command("scry", 386, Scry, Standing),
    command("brew", 387, Brew, Standing),
    command("tan", 388, Tan, Standing),
    command("blast", 389, PsiAttack, Fighting),
    command("layhands", 390, LayOnHands, Fighting),
    command("warcry", 391, HolyWarcry, Fighting),
    command("bless", 392, Blessing, Standing),
    command("hrescue", 393, HeroicRescue, Fighting),
    command("mount", 394, Mount, Standing).at_level(1),
    command("dismount", 395, Mount, Mounted).at_level(1),
    command("ride", 396, Mount, Standing).at_level(1),
    command("doorbash", 397, Doorbash, Standing).at_level(1),
    command("auth", 398, Auth, Dead).of(Group::High),
    command("imp", 399, Comm, Dead).of(Group::Snoop),
    command("motd", 400, ReadMotd, Dead),
    command("whod", 401, NotHere, Dead).of(Group::High),
    command("home", 402, Home, Dead).of(Group::General),
    command("page", 404, Page, Dead).at_level(1),
    command("stats", 405, Stats, Dead).of(Group::General),
    command("policy", 406, Policy, Dead),
    command("reimb", 407, Reimburse, Standing).of(Group::Reimb),
    command("events", 409, Events, Dead).of(Group::High),
    command("salute", 410, Action, Standing),
    command("heiney", 411, Action, Standing),
    command("counsel", 412, Action, Sitting).at_level(1),
    command("yabba", 413, Action, Sitting).at_level(1),
    command("name", 414, Name, Dead).at_level(1),
    command("auction", 415, Auction, Dead).at_level(1),
    command("rumor", 416, Comm, Resting).at_level(1),
    command("channels", 417, Channels, Dead).at_level(1),
    command("terrain", 418, Terrain, Resting),
    command("donate", 419, Donate, Standing),
    command("afk", 420, Afk, Sleeping),
    command("allow", 421, Allow, Sleeping).of(Group::High),
    command("combust", 422, PsiAttack, Fighting),
    command("thought", 423, PsiAttack, Fighting),
    command("constrict", 424, PsiAttack, Fighting),
    command("bind", 425, Bind, Fighting),
    command("contract", 426, Contract, Fighting),
    command("plate", 427, Plate, Standing),
    command("herolist", 428, Herolist, Dead),
    command("logall", 429, Logall, Dead).of(Group::High),
    command("crash", 430, Action, Sitting).at_level(1),
    command("brainstorm", 431, Brainstorm, Fighting),
    command("appraise", 432, Appraise, Sitting),
    command("player", 433, Player, Sitting).of(Group::Player),
    command("feint", 434, Feint, Fighting),
    command("wizrep", 435, Wizrep, Sitting).of(Group::High),
    command("limb", 436, Limb, Standing),
    command("palm", 437, Palm, Standing),
    command("sample", 438, Sample, Standing),
    command("laston", 439, Laston, Dead).at_level(1),
    command("zonehelp", 440, Zones, Dead).at_level(1),
    command("gcomm", 441, Comm, Resting),
    command("swapzone", 442, Swapzone, Dead).of(Group::High),
    command("ident", 443, Ident, Dead).of(Group::High),
    command("autoloot", 444, Plrtog, Dead).at_level(1),
    command("slownames", 445, Slownames, Dead).of(Group::High),
    command("absolve", 446, Absolve, Dead).of(Group::Absolve),
    command("shadow", 447, Follow, Resting),
    command("ban", 448, Ban, Dead).of(Group::Ban),
    command("unban", 449, Unban, Dead).of(Group::Ban),
    command("doh", 450, Action, Resting),
    command("tango", 451, Action, Resting),
    command("zerbert", 452, Action, Resting),
    command("rofl", 453, Action, Sitting),
    command("mpstat", 454, Mpstat, Dead),
    command("mpjunk", 455, Mpjunk, Dead),
    command("mpkill", 456, Mpkill, Dead),
    command("mpload", 457, Mpload, Dead),
    command("mppurge", 458, Mppurge, Dead),
    command("mpgoto", 459, Mpgoto, Dead),
    command("mpat", 460, Mpat, Dead),
    command("mptransfer", 461, Mptransfer, Dead),
    command("mpforce", 462, Mpforce, Dead),
    command("mpsend", 463, Mpsend, Dead),
    command("mpset", 464, Mpset, Dead),
    command("autosplit", 454, Plrtog, Dead).at_level(1),
    command("autogold", 455, Plrtog, Dead).at_level(1),
    command("agree", 456, Action, Resting),
    command("hate", 457, Action, Resting),
    command("cross", 458, Action, Resting),
    command("wait", 459, Action, Resting),
    command("wipe", 460, Action, Resting),
    command("lean", 461, Action, Resting),
    command("bark", 462, Action, Resting),
    command("quack", 463, Action, Resting),
    command("faint", 464, Action, Resting),
    command("nerve", 465, Action, Resting),
    command("cool", 466, Action, Resting),
    command("lag", 467, Action, Resting),
    command("violin", 468, Action, Resting),
    command("believe", 469, Action, Resting),
    command("sneer", 470, Action, Resting),
    command("dig", 471, Action, Resting),
    command("smoke", 472, Action, Resting),
    command("party", 473, Action, Resting),
    command("catcall", 474, Action, Resting),
    command("yeehaw", 475, Action, Resting),
    command("ouch", 476, Action, Resting),
    command("clueless", 477, Action, Resting),
    command("mosh", 478, Action, Resting),
    command("temple", 479, Temple, Resting),
    command("rub", 480, Action, Resting),
    command("check", 481, MailCheck, Standing),
    command("post", 482, MailSend, Standing),
    command("receive", 483, MailReceive, Standing),
    command("checkin", 484, NotHere, Standing).at_level(1),
    command("holler", 485, Comm, Resting).at_level(1),
    command("wings", 486, Wings, Resting).at_level(1),
    command("gills", 487, Gills, Resting).at_level(1),
    command("songs", 489, Mysongs, Sleeping).at_level(1),
    command("guild", 490, Guild, Sitting).at_level(1),
    command("flail", 492, Flail, Fighting).at_level(1),
    command("divert", 493, Divert, Fighting).at_level(1),
    command("gouge", 494, Gouge, Fighting).at_level(1),
    command("tolerance", 495, Tolerance, Standing).at_level(1),
    command("ego", 496, EgoWhip, Standing).at_level(1),
    command("awe", 497, Awe, Fighting).at_level(1),
    command("spunch", 498, ShieldPunch, Fighting).at_level(1),
    command("listwiz", 499, Wizlist, Dead).of(Group::High),
    command(";", 500, Comm, Resting).of(Group::General),
    command("wizset", 501, Wizset, Resting).of(Group::Wizset),
    command("wizcomm", 502, Wizcomm, Resting).of(Group::Wizset),
    command("quest", 503, Comm, Resting).at_level(1),
    command("swear", 504, Comm, Resting).at_level(1),
    command("trivia", 505, Comm, Resting).at_level(1),
    command("qcontrol", 506, Qcontrol, Dead).of(Group::General),
    command("rpsay", 507, Rpsay, Resting),
    command("teleport", 508, Teleport, Sleeping).of(Group::Transfer),
    command("twstory", 509, Twstory, Sleeping),
    command("setlog", 510, Setlog, Sleeping).of(Group::General),
    command("reincarnate", 511, Remort, Sleeping).of(Group::Set),
    command("pkill", 512, Pkill, Sleeping),
    command("questup", 513, Questup, Standing).of(Group::Redit),
    command("duplicate", 514, Dup, Standing).of(Group::Redit),
    command("explode", 515, Explode, Fighting).at_level(1),
    command("fedit", 516, Fedit, Sleeping).of(Group::Redit),
    command("fsave", 517, Fsave, Sleeping).of(Group::Redit),
    command("qfunc", 519, Qfunction, Sleeping),
    command("rop", 520, Action, Resting),
    command("cad", 521, Action, Resting),
    command("scatter", 522, Scatter, Standing).of(Group::Transfer),
    command("reply", 523, Reply, Resting),
    command("greet", 524, Action, Resting),
    command("restring", 525, Restring, Standing),
    command("fiddle", 526, Fiddle, Dead).of(Group::Redit),
    command("deny", 527, Deny, Dead).of(Group::Transfer),
    command("meteor", 528, Zap, Dead).of(Group::High),
    command("compare", 529, Compare, Resting),
    command("make", 530, Generate, Dead).of(Group::General),
    command("vprint", 531, Vprint, Dead),
    command("mptrack", 532, Mptrackgo, Standing),
    command("mpotrack", 533, Mptrackgo, Standing),
    command("mpquestup", 534, Mpquestup, Dead),
    command("inscribe", 535, InscribeSpellbook, Standing).of(Group::High),
    command("pulse", 536, PulseSkill, Fighting),
    command("aura", 537, Aura, Fighting),
    command("trap", 538, SetTrap, Standing),
    command("calculate", 540, Calculate, Dead),
    command("rewiz", 541, Rewiz, Dead).of(Group::High),
    command("rprumor", 542, Comm, Resting).at_level(1),
    command("probe", 543, Probe, Sitting),
    command("imotd", 544, ReadImotd, Dead).of(Group::General),
    command("neck", 545, Action, Standing),
    command("brujah", 546, Comm, Sleeping).at_level(1),
    command("pinch", 547, Pinch, Fighting),
    command("newbie", 548, Comm, Resting).at_level(1),
    command("gattack", 549, GroupAttack, Fighting),
    command("allskills", 550, Spells, Dead),
    command("charge", 551, ChargeElements, Standing),
    command("mkick", 552, Mkick, Fighting),
    command("lose", 553, Lose, Standing),
    command("opstat", 554, Opstat, Dead),
    command("rpstat", 555, Rpstat, Dead),
    command("gold", 556, Gold, Sleeping),
    command("affects", 557, Affect, Dead),
    command("summon", 558, Plrtog, Dead),
    command("find", 559, Find, Dead).of(Group::General),
    command("autoassist", 560, Plrtog, Dead).at_level(1),
    command("pet", 561, Action, Standing),
    command("bungee", 562, Action, Standing),
    command("spy", 563, Action, Standing),
    command("zexit", 564, Zexit, Dead).of(Group::General),
    command("vote", 565, Vote, Dead).at_level(1),
    command("nominate", 566, Nominate, Dead).of(Group::General),
    command("points", 567, Points, Dead).at_level(1),
    command("fury", 568, Fury, Fighting),
    command("forge", 570, Forge, Standing),
];

// These follow every command of the original game, so no short word changes hands.
static OURS: &[Registration] = &[];
const TOTAL: usize = COMMANDS.len() + OURS.len();

const fn registered(ours: &[Registration], at: usize) -> &Registration {
    if at < COMMANDS.len() {
        &COMMANDS[at]
    } else {
        &ours[at - COMMANDS.len()]
    }
}

/// Each of ours has a new number and can be typed in full. An earlier row that
/// begins with its whole name would get even that word.
const fn fits(ours: &[Registration]) -> bool {
    let mut at = 0;
    let mut highest = 0;
    while at < COMMANDS.len() + ours.len() {
        let row = registered(ours, at);
        if at >= COMMANDS.len() {
            // The comparison with the bard's list covers numbers below its end marker.
            if row.number.0 <= highest
                || row.number.0 >= 10_000
                || !super::line::can_be_typed(row.name.as_bytes())
            {
                return false;
            }
            let mut earlier = 0;
            while earlier < at {
                if starts_with(registered(ours, earlier).name, row.name) {
                    return false;
                }
                earlier += 1;
            }
        }
        if row.number.0 > highest {
            highest = row.number.0;
        }
        at += 1;
    }
    true
}

const _: () = {
    assert!(TOTAL <= u16::MAX as usize);
    assert!(fits(OURS));
    // A trial registration, visible only here. `ki` still belongs to kiss.
    let trial = command("kimono", 571, Look, Standing);
    assert!(fits(&[trial]));
    assert!(!fits(&[command("!", 571, Look, Standing)]));
    assert!(!fits(&[command("^old^new", 571, Look, Standing)]));
    assert!(!fits(&[command("':", 571, Look, Standing)]));
    assert!(!fits(&[command("kím", 571, Look, Standing)]));
    assert!(!fits(&[command("ki", 571, Look, Standing)]));
    assert!(!fits(&[command("kimono", 570, Look, Standing)]));
    assert!(!fits(&[command("kimono", 10_000, Look, Standing)]));
    assert!(!fits(&[
        command("kimono", 571, Look, Standing),
        command("kimo", 572, Look, Standing)
    ]));
};
