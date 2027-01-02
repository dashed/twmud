//! Stories told to both servers, the one in C++ and the one in Rust, which have to be the same.
//!
//! A [`History`] says who types what, and in which pulse. The time, the seed and what each pulse
//! hears are the same on both sides. After each pulse all that somebody reads is compared, and between
//! which bounds each number is drawn and what comes of it; after each step the saves, and at the end
//! every file.
//!
//! The draw bounds are left out where the C++ server supplies none, as in
//! `random() % 3`. Each story lists which other parts have yet to be ported.
//!
//! In stories with gods their choice of subjects decides which lines of the log they read. We compare
//! those lines as they arrive. The server in Rust says more in the file, which we leave out.
//!
//! A command that the server in Rust does now gets an entry in [`COMMANDS`], where its name stands in the
//! alphabet, or in [`OF_GODS`]:
//!
//! ```text
//! ("eat", &[(ANN, "eat bread"), (ANN, "eat sword")]),
//! ```
//!
//! Until somebody adds it, [`commands_do_the_same`] fails. It is not enough that the server knows the
//! word: the command has to be done, and not refused because of their level or because they lie there.
//! A skill gets a line in [`SKILLS`], or in [`ATTACKS`] if it is one of a fight. A word by which a line means somebody or something, and that is no player,
//! is in [`NAMES`]: such lines are typed in six more ways ([`named_otherwise`]).
//! What needs a world or people of its own is a story of its own, as [`trade`], and so is a procedure.
//! What only programs can type is in [`programs`].
//!
//! The first number that is drawn differently changes all that are drawn later. So a failure says what
//! differs in the first pulse in which anything does, and what was typed last. Everything that was
//! observed is in the files that it names.

#![cfg(any(target_os = "linux", target_os = "macos"))]

pub(super) mod browser;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use conformance::compare::{History, Record, START, Side, Value, findings, record};
use conformance::compile::Build;
use conformance::lockstep::{FINDS, FINDS_NOBODY, PULSES_PER_SECOND, SAYS_WHOM, Seen, TYPES};
use conformance::playable::{PASSWORD, item, plain_character};
use conformance::save::{Affect, Object, Save};
use conformance::server::World;
use ephyra::Source;
use game::calendar::UnixTime;
use game::class::Class;
use game::commands::{Command, Handler};
use game::posture::{self, Own, Posture};
use game::pulse::{Heart, PULSES_IN_AN_HOUR};
use game::skills::Skill;
use game::slot::Slot;
use game::world::code::{Code, ItemKind};
use game::world::flags::{AffectFlags, MoreAffectFlags, PlayerFlags, WearFlags};
use rules::experience;
use rules::position::Position;
use server::game::Called;
use server::specials::Procedure;

use crate::sweep::{DUMMY, edit, toughen, with_ways};
use crate::two_at_once;

/// Both servers find somebody by whole words alone: who types "look ann" does not find her.
const ANN: &str = "propann";
const BOB: &str = "propbob";
const CID: &str = "propcid";
const GOD: &str = "propgod";
/// A god as well, but in the bank of the guilds.
const DEE: &str = "propdee";
/// A god of little trust.
const EVE: &str = "propeve";
/// Another one of the highest.
const FAY: &str = "propfay";
/// Somebody who has never played.
const GUS: &str = "propgus";
/// Somebody who sleeps in the inn.
const HAL: &str = "prophal";
/// Two druids, who make a forest where they are.
const IDA: &str = "propida";
const JAN: &str = "propjan";
/// The hero of the land, in [`HERO`].
const IVY: &str = "propivy";

const SEEDS: [u64; 2] = [1, 2];

/// Linux watches the usual C++ server. The Mac uses the same sources
/// with the game calling the observer itself.
const REFERENCE: Build = if cfg!(target_os = "macos") {
    Build::Observed
} else {
    Build::Normal
};

/// Which line of a story names a player and does not find them, because that is what it is for: nobody looks
/// for them, or they are not there. Each other line that names one has to find them, or it compares two
/// servers that say "nobody is here", or "in your dreams".
const NOBODY_THERE: &[(&str, &str)] = &[
    // Mallune's avatar takes the offer before Give looks for a recipient.
    ("mallune", "give 2.comb propgod"),
    // Whoever types it says something, or reads that this is not how to do it.
    ("commands", "hey propbob"),
    ("commands", "hi propbob"),
    ("commands", "kil propbob"),
    ("favors", "exp propann"),
    ("favors", "reincarnate propbob thief"),
    ("gods", "force propann"),
    ("gods", "force propann !"),
    // It is not for them: Ann is no god, and Eve may load no players.
    ("gods", "force propbob smile"),
    ("gods", "load player propann"),
    // A lower god is turned away before the server looks up the name.
    ("gods", "wizset all propeve"),
    // Cid cannot give himself the commands, or freeze anyone after losing them.
    ("by-hand", "wizset all propcid"),
    ("by-hand", "freeze propann"),
    // The game knows them in another way: by their file, by their connection, by who is in the room.
    ("commands", "post thing propbob"),
    ("commands", "post thing propdee"),
    // Bob is offline. Both packages must wait for him.
    ("two of a number", "post redbell propbob"),
    ("two of a number", "post bluebell propbob"),
    ("ends", "post thing propcid"),
    ("the log", "post clasp propjan"),
    ("the log", "post ribbon propbob"),
    ("gods", "auth propgus wait  a bit"),
    ("gods", "auth propgus yes"),
    ("gods", "scatter propann"),
    ("gods", "csocket propann"),
    ("gods", "users propann"),
    ("gods", "users propgus"),
    ("gods", "chpwd propann secret"),
    ("gods", "chpwd propcid"),
    ("gods", "chpwd propcid eleven-long"),
    ("gods", "chpwd propcid !"),
    ("gods", "chpwd propcid ^a^b"),
    ("gods", "chpwd propcid in the inn"),
    ("gods", "chpwd propcid the"),
    ("gods", "chpwd propcid Another.1"),
    ("an old wound", "load player propfay"),
    ("purged", "load player propann"),
    ("purged", "load player propbob"),
    ("purged", "load player prophal"),
    ("purged", "load player propida"),
    // Not even by two words of which one is a name.
    ("fights", "assist propcid now"),
    ("fights", "assist the propcid"),
    ("favors", "restore the propcid"),
    ("skills", "ggate the propann"),
    ("skills", "scry the propann"),
    // Whoever sleeps looks for nobody.
    ("positions", "wake propbob"),
    // It is for a corpse that is called after them.
    ("returns", "cast 'resurrection' propann"),
    ("returns", "cast 'resurrection' propdee"),
    // Bob is at the menu, and they can still win.
    ("vote", "vote propbob"),
];

/// A line that begins with one of these finds somebody in its own way. Its story says who reads what of it.
const FIND_BY_THEMSELVES: [&str; 5] = ["laston ", "nominate ", "page ", "path ", "vote "];

/// Here the C++ server takes a number without `number` or `dice`, and nothing knows its bounds.
const BARE: [&str; 2] = ["bj_shuffle", "do_insult"];

/// Who types what.
type Lines = &'static [(&'static str, &'static str)];

/// What a command does that is in no other step of [`commands`]: each by its name, in the order of the
/// alphabet, so that two who add one do not meet. Ann, Bob and Cid are with the guards, and a god is. Each
/// entry is a step of its own, and whatever it changes is so for those after it.
const COMMANDS: &[(&str, Lines)] = &[
    (
        "alias",
        &[
            (ANN, "alias hey say hello"),
            (ANN, "hey propbob"),
            (ANN, "alias"),
            (ANN, "unalias hey"),
            (ANN, "hey"),
        ],
    ),
    ("assist", &[(BOB, "assist propcid")]),
    ("auction", &[(ANN, "auction"), (BOB, "auction bid 100")]),
    ("bet", &[(ANN, "bet 100")]),
    ("breath", &[(ANN, "breath fire")]),
    ("brief", &[(ANN, "brief"), (ANN, "look"), (ANN, "brief")]),
    ("bug", &[(ANN, "bug the door squeaks"), (BOB, "bug")]),
    ("calculate", &[(ANN, "calculate 2*(3+4)")]),
    (
        "cast",
        &[
            (ANN, "cast armor"),
            (ANN, "cast 'armor' propbob"),
            (BOB, "affects"),
        ],
    ),
    ("check", &[(BOB, "check")]),
    ("cls", &[(ANN, "cls")]),
    ("color", &[(BOB, "color"), (BOB, "look"), (BOB, "color")]),
    (
        "compare",
        &[(ANN, "compare torch"), (ANN, "compare torch bread")],
    ),
    (
        "dispel",
        &[
            (ANN, "dispel nobody"),
            (ANN, "dispel propbob unknown"),
            (ANN, "dispel propbob armor"),
            (BOB, "affects"),
        ],
    ),
    // The door of the guards is locked.
    (
        "enter",
        &[(ANN, "enter"), (ANN, "enter the Door"), (ANN, "enter sofa")],
    ),
    (
        "flags",
        &[(ANN, "display"), (ANN, "flags"), (ANN, "display")],
    ),
    ("flee", &[(CID, "flee")]),
    ("forge", &[(ANN, "forge")]),
    ("gain", &[(ANN, "gain")]),
    (
        "give",
        &[
            (ANN, "give torch propbob"),
            (BOB, "give jug propann"),
            (ANN, "give 10 coins propbob"),
            (BOB, "give 10 coins propann"),
        ],
    ),
    ("grab", &[(ANN, "grab key"), (ANN, "grab nothing")]),
    ("guard", &[(ANN, "guard"), (ANN, "guard on")]),
    (
        // The guilds are switched off, so there is no place for one.
        "guild",
        &[
            (GOD, "guild add foo"),
            (GOD, "guild list"),
            (GOD, "guild gm propann 2"),
            (ANN, "guild last"),
            (BOB, "guild help"),
            (BOB, ENOUGH),
        ],
    ),
    ("herolist", &[(ANN, "herolist"), (GOD, "herolist")]),
    ("hi", &[(ANN, "hi propbob")]),
    // Without anything on, which would suffer from it. This fight goes on to the end of the story.
    ("hit", &[(CID, "hit dummy")]),
    ("hold", &[(ANN, "hold torch"), (ANN, "equipment")]),
    ("idea", &[(BOB, "idea more doors")]),
    ("kil", &[(ANN, "kil propbob")]),
    // It is another word for a god alone: see [`slayings`].
    ("kill", &[(CID, "kill dummy")]),
    (
        "laston",
        &[
            (ANN, "laston"),
            (ANN, "laston nobody"),
            (ANN, "laston the PrOpBoB please"),
            (ANN, "laston propgod"),
            (BOB, "laston propdee"),
            (BOB, "laston propb"),
            (GOD, "laston propann"),
            (GOD, "laston propdee"),
        ],
    ),
    ("leave", &[(ANN, "leave")]),
    ("leeches", &[(BOB, "sing 'blur'"), (BOB, "leeches")]),
    ("mask", &[(GOD, "mask")]),
    ("more", &[(BOB, "more"), (BOB, "flags"), (BOB, "more")]),
    ("noise", &[(ANN, "noise")]),
    ("peek", &[(ANN, "peek")]),
    // Bob is there, and Dee is not.
    (
        "post",
        &[
            (ANN, "post thing propbob"),
            (ANN, "post thing propdee"),
            (ANN, "post thing propbob"),
        ],
    ),
    (
        "practice",
        &[
            (ANN, "practice"),
            (ANN, "practice warrior"),
            (ANN, "practise b"),
        ],
    ),
    ("quaff", &[(ANN, "quaff potion")]),
    (
        "quickdraw",
        &[(ANN, "quickdraw thing"), (ANN, "quickdraw bread")],
    ),
    (
        "read",
        &[
            (ANN, "read"),
            (ANN, "read the torch"),
            (BOB, "read grimoire"),
            (BOB, "read parchment"),
            (GOD, "read 1.grimoire again"),
            (GOD, "read the grimoire"),
        ],
    ),
    ("receive", &[(BOB, "receive")]),
    ("recite", &[(ANN, "recite scroll propbob")]),
    (
        "remove",
        &[
            (ANN, "remove 2.torch"),
            (ANN, "remove torch"),
            (ANN, "remove all"),
            // For `use`.
            (ANN, "hold wand"),
        ],
    ),
    ("report", &[(ANN, "report"), (BOB, "report I am $n")]),
    ("restring", &[(ANN, "restring key"), (GOD, "restring key")]),
    // Who can does so in [`fights`].
    ("retreat", &[(ANN, "retreat north")]),
    ("return", &[(ANN, "return")]),
    ("sing", &[(BOB, "sing 'blur'"), (BOB, "affects")]),
    ("songs", &[(ANN, "songs"), (BOB, "songs")]),
    (
        "spells",
        &[(ANN, "spells"), (BOB, "spells"), (GOD, "spells")],
    ),
    ("stay", &[(ANN, "stay")]),
    (
        "tag",
        &[
            (ANN, "tag dummy"),
            (GOD, "tag propbob"),
            (BOB, "score"),
            (BOB, "tag propann"),
        ],
    ),
    ("temple", &[(ANN, "temple")]),
    (
        "title",
        &[(ANN, "title of the guards"), (BOB, "look propann")],
    ),
    ("track", &[(ANN, "track nobody")]),
    ("typo", &[(GOD, "typo dore"), (ANN, "typo two words")]),
    ("use", &[(ANN, "use wand propbob"), (ANN, "affects")]),
    ("vote", &[(ANN, "vote"), (ANN, "vote propbob")]),
    (
        "vprint",
        &[(ANN, "vprint say ~~ ~missing."), (BOB, "vprint look")],
    ),
    (
        "wear",
        &[
            (ANN, "wear torch"),
            (ANN, "wear all"),
            (ANN, "equipment"),
            (ANN, "remove all"),
            (BOB, "wear all"),
        ],
    ),
    ("who", &[(ANN, "who"), (BOB, "whozone"), (GOD, "who")]),
    ("wield", &[(ANN, "wield thing"), (ANN, "equipment")]),
    // A number of 64 bits, of which the server keeps 32, and one that has no place in 16.
    (
        "wimpy",
        &[
            (ANN, "wimpy"),
            (ANN, "score"),
            (ANN, "wimpy"),
            (ANN, "wimpy 20 of all"),
            (ANN, "score"),
            (BOB, "wimpy -5"),
            (BOB, "wimpy coward"),
            (BOB, "wimpy 4294967297"),
            (BOB, "wimpy 40000"),
            (BOB, "score"),
            (BOB, "wimpy"),
        ],
    ),
    ("wizlist", &[(ANN, "wizlist")]),
    ("world", &[(ANN, "world"), (GOD, "world")]),
];

/// Who types what, and what they read of it if it was not refused: one of these texts.
type Uses = &'static [(&'static str, &'static str, &'static [&'static str])];

// Whoever has it already ends it with the same word.
const CHAMELEON: &[&str] = &[
    "Your skin takes on chameleon properties",
    "You try to meld into the background but fail.",
    "your skin returns to normal.",
];
const LIMB: &[&str] = &[
    "Two extra arms protrude from your body.",
    "You try to grow two extra arms, but fail.",
    "You reabsorb all your limbs.",
];
const MELT: &[&str] = &[
    "melts into a formless pool!",
    "You attempt to liquify but lose your concentration.",
];
const COCOON: &[&str] = &[
    "You liquify and withdraw into an opaque cocoon!",
    "You attempt to cocoon but lose your concentration.",
];
const SHIFT: &[&str] = &[
    "You liquify and flow over a sample of",
    "You attempt to shift but lose your concentration.",
];
const SNEAK: &[&str] = &[
    "You begin to sneak about.",
    "You think you are being sneaky.",
    "You stop sneaking about.",
];

const HYPNOSIS: &[&str] = &[
    "You hypnotize ",
    "You fail to hypnotize ",
    "Your attempt at hypnosis was laughable.",
];

const TAKES_THEIR_PLACE: &[&str] = &[
    "To the rescue...",
    "but fail utterly.",
    "But nobody is fighting",
];

/// The same for whoever uses a skill, after which they get no other command for a while. Ann is a
/// psionicist, Bob a thief, Cid a shifter, Dee a mage, and Eve a warrior who is also a paladin,
/// monk, druid and psionicist.
/// Nobody is let into the game with more than 90 percent of a skill, so each use fails once in ten, and
/// either text will do. That each of them also works is asked of `skills_do_what_they_do_in_the_server`, in
/// `feats.rs`. Each entry is a step.
const SKILLS: &[Uses] = &[
    // Keep the short requests together on the first turn. Another turn before
    // the hypnosis would put its message at a different time.
    &[
        (
            ANN,
            "canibalize a5",
            &["Please include a number after the command."],
        ),
        (
            ANN,
            "scry the propann",
            &["You can't sense that person anywhere."],
        ),
        (ANN, "lgate propann", &["That would be a waste of energy"]),
        (ANN, "ggate the propann", &["You cannot open a gateway"]),
        (
            CID,
            "hunt propbob",
            &["You are unable to find traces of one."],
        ),
        (EVE, "charge help", &["To start absorbing elemental spells"]),
    ],
    // Both need somebody who is standing. A bad potion can stun the brewer.
    &[(EVE, "brew help", &["30 coldshield  A druidic cold shield"])],
    &[(
        EVE,
        "brew healing",
        &[
            "You mix some reagents together and brew a blue vial marked by druids!",
            "In fact, it blows up right in your face!",
        ],
    )],
    &[
        (
            ANN,
            "great sight",
            &["Your eyes flare brightly", "great sight but fail."],
        ),
        (BOB, "sneak", SNEAK),
        (CID, "chameleon", CHAMELEON),
        (EVE, "pick door", UNTRAINED),
        (
            DEE,
            "cast 'polymorph self' wolf",
            &["You polymorph into", "You lost your concentration!"],
        ),
    ],
    &[
        (
            ANN,
            // Bob hides in the same step.
            "levitate propeve",
            &["You concentrate intensely", "You try to levitate but fail."],
        ),
        (
            BOB,
            "hide",
            &["You hide in the shadows.", "You think you are hidden"],
        ),
        (CID, "chameleon", CHAMELEON),
        (
            DEE,
            "wimpy 37",
            &["your wimpy level is set to 37 hit points."],
        ),
        (DEE, "score", &["You are a coward and will flee at"]),
    ],
    &[
        (
            ANN,
            "adrenalize",
            &[
                "You adrenalize yourself!",
                "You try to adrenalize but fail.",
            ],
        ),
        (BOB, "affects", &[]),
        (BOB, "steal coins nobody", &["Nobody here by that name."]),
        (
            CID,
            "plate",
            &[
                "You form your skin into defensive armor",
                "You try to form your skin into armor plating but lose",
            ],
        ),
        // It takes three pulses until the wolf says it.
        (DEE, "scan", &[]),
        (DEE, "say I am a wolf", &[]),
    ],
    &[
        (
            ANN,
            "shield",
            &[
                "You erect a transparent anti-magic sphere",
                "You failed to errect a spell barrier!",
            ],
        ),
        (BOB, "sneak", SNEAK),
        (
            CID,
            "form claws",
            &[
                "reforming as deadly claws!",
                "You try to form your arms and hands but lose",
            ],
        ),
        (
            DEE,
            "return",
            &["You return to your original form.", "Arglebargle"],
        ),
        // If the spell worked, the wolf's threshold stays behind.
        (DEE, "score", &["You are a coward"]),
        (EVE, "layhands propann", HANDS),
    ],
    &[
        (
            ANN,
            "tolerance",
            &[
                "You are encased in a psi particle shield!",
                "A psi particle shield of tolerance appears, but collapses.",
            ],
        ),
        (BOB, "palm 2.bag", &["You do not see that item here."]),
        (
            CID,
            "form",
            &["Your arms and hands melt and shift, returning"],
        ),
    ],
    &[
        (
            ANN,
            "illusion",
            &[
                "You are enveloped in an illusionary shroud!",
                "You failed and blur for a moment.",
            ],
        ),
        (BOB, "search up", &["You find a teleporter to the up."]),
        (
            CID,
            "wings",
            &[
                "Powerful wings sprout from your back.",
                "You try to form wings, but can't",
            ],
        ),
    ],
    &[
        (
            ANN,
            "vanish",
            &[
                "You fade from everyone's sight.",
                "You try to vanish but only fade for a moment.",
            ],
        ),
        (
            CID,
            "gills",
            &[
                "You form scaly gills on your neck.",
                "You try to form gills, but can't",
            ],
        ),
    ],
    // It is there until the end, and costs her mana.
    &[(
        ANN,
        "phantkiller",
        &[
            "You've summoned a ghost.",
            "You attempt to summon a ghost but you fail.",
        ],
    )],
    &[
        (ANN, "affects", &[]),
        (BOB, "look", &[]),
        (CID, "limb", LIMB),
        (EVE, "trap sleep", &["You carefully lay a sleep trap"]),
    ],
    // A second psi can join without naming the monster.
    &[(
        ANN,
        "probe dummy",
        &["Waiting for another psi to probe", "You try to probe"],
    )],
    &[(
        EVE,
        "probe",
        &["Probing ", "You try to probe", "Syntax is: probe"],
    )],
    // Whoever meditates sits.
    &[
        (
            ANN,
            "meditate",
            &[
                "You sit down and start resting",
                "You can't clear your mind at this time.",
            ],
        ),
        (CID, "affects", &[]),
    ],
    &[(ANN, "score", &[]), (CID, "limb", LIMB)],
    // What this is like is in the story [`in_other_bodies`]. Of the two samples each is used once.
    &[(CID, "drop all", &[]), (CID, "melt", MELT)],
    &[(DEE, "say it splashes", &[]), (CID, "return", &[])],
    &[(CID, "cocoon", COCOON)],
    &[(DEE, "say it moves", &[]), (CID, "return", &[])],
    &[(CID, "shift 2.sample", SHIFT)],
    &[(BOB, "look propcid", &[]), (CID, "say I am a wolf", &[])],
    &[(CID, "shift sample", SHIFT)],
    &[(BOB, "examine propcid", &[]), (CID, "return", &[])],
    // The corpse was nobody's. What comes of a tanned hide comes last, as it takes four rounds.
    &[(
        CID,
        "ration corpse",
        &["You carve up a fat ration.", "can't seem to locate"],
    )],
    &[(CID, "sample corpse", &["no more good samples"])],
    &[(
        CID,
        "tan boots",
        &["You ply your trade", "You botch the effort"],
    )],
    &[(
        EVE,
        "bless propdee",
        &["You bless ", "You fail in the bestowal"],
    )],
    &[(DEE, "affect", &[])],
    // Eve helps Bob, who has begun a fight. That goes on to the end of the story. Whoever is rescued has to
    // begin it again, and can come from behind then.
    &[
        (
            BOB,
            "divert dummy",
            &["You have to be fighting someone to divert them!"],
        ),
        (EVE, "hrescue", &["But there is no battle here!?!?"]),
    ],
    &[
        (BOB, "backstab dummy", &["turns to face you!"]),
        (EVE, "rescue propbob", TAKES_THEIR_PLACE),
    ],
    &[(BOB, "hit dummy", &[])],
    &[(EVE, "look", &[])],
    &[(
        BOB,
        "circle dummy",
        &[
            "You circle around behind",
            "paying far too much attention to you",
        ],
    )],
    &[
        (EVE, "taunt propbob", TAKES_THEIR_PLACE),
        (
            BOB,
            "divert dummy",
            &[
                "You can't make someone fight themselves!",
                "You have to be fighting someone to divert them!",
            ],
        ),
    ],
    // What dies in the fight falls apart then.
    &[(
        EVE,
        "aura decompose",
        &["You create a decompose aura around your body."],
    )],
    &[(
        EVE,
        "aura fire",
        &["You may not have multiple auras on yourself."],
    )],
    // Nobody can do this in a fight, and the dummy may well strike back.
    &[
        (ANN, "stand", &[]),
        (
            ANN,
            "hypnotize propcid",
            &["You can't cast offensive spells on this person"],
        ),
        (ANN, "hypnotize dummy", HYPNOSIS),
    ],
    // Ann carries the key. It takes ten rounds, so this is her last command.
    &[(ANN, "appraise thing", &["You examine the object closely"])],
];

/// The same for the commands of gods, in the story of [`gods`]. Ann is with the guards, and so are a god and
/// one above them, Dee, who came last. Bob is in the park with Eve, a god who may do little.
const OF_GODS: &[(&str, Lines)] = &[
    (
        "@set",
        &[
            (GOD, "@set"),
            (GOD, "@set help"),
            (GOD, "@set fortune propann"),
            (GOD, "@set gold nobody 5"),
            (GOD, "@set gold dummy 5"),
            (GOD, "@set gold propann 1000001"),
        ],
    ),
    (
        "absolve",
        &[
            (GOD, "absolve"),
            (GOD, "absolve nobody"),
            (GOD, "absolve dummy"),
            (GOD, "absolve propann"),
        ],
    ),
    (
        "advance",
        &[
            (GOD, "advance"),
            (GOD, "advance nobody mage 22"),
            (GOD, "advance dummy mage 22"),
            (GOD, "advance propann mage 22"),
        ],
    ),
    (
        "allow",
        &[
            (GOD, "allow"),
            (GOD, "allow nobody build"),
            (GOD, "allow dummy build"),
            (GOD, "allow propann"),
            (GOD, "allow propann build"),
            (GOD, "allow propann site"),
            (GOD, "allow propann nosite"),
            (GOD, "allow propann no"),
        ],
    ),
    (
        "at",
        &[
            (GOD, "at"),
            (GOD, "at propbob say hello"),
            (GOD, "at 2638 look"),
            (GOD, "at nobody look"),
            (GOD, "at 49998 look"),
            // Whoever carries one is somewhere, but the key is not.
            (GOD, "at thing look"),
        ],
    ),
    (
        "auth",
        &[
            (GOD, "auth"),
            (EVE, "auth"),
            (GOD, "auth list"),
            (GOD, "auth propgus yes"),
            (GOD, "auth all maybe"),
            (EVE, "auth all yes"),
            (GOD, "auth all yes"),
        ],
    ),
    (
        "ban",
        &[
            (GOD, "ban"),
            (GOD, "ban all"),
            (GOD, "ban no evil.example.org"),
            (GOD, "ban ALL Evil.Example.org"),
            (GOD, "ban new evil.example.org"),
            (GOD, "ban"),
            // The list has 50 letters of it.
            (
                GOD,
                "ban new a-host-with-a-name-that-goes-on-and-on.and-on.example.org",
            ),
            (
                GOD,
                "ban new a-host-with-a-name-that-goes-on-and-on.and-on.example.org",
            ),
            (
                GOD,
                "unban a-host-with-a-name-that-goes-on-and-on.and-on.example.org",
            ),
        ],
    ),
    (
        "chomp",
        &[
            (GOD, "chomp nobody"),
            (GOD, "load o 3022"),
            (GOD, "drop sword"),
            (GOD, "chomp sword"),
            (GOD, "load m secretary"),
            (GOD, "chomp secretary"),
            (GOD, "chomp propdee"),
        ],
    ),
    (
        "chpwd",
        &[
            (GOD, "chpwd"),
            (GOD, "chpwd propcid"),
            (GOD, "chpwd nobody secret"),
            (GOD, "chpwd propann secret"),
            (GOD, "chpwd propcid eleven-long"),
            (GOD, "chpwd propcid !"),
            (GOD, "chpwd propcid ^a^b"),
            (GOD, "chpwd propcid in the inn"),
            (GOD, "chpwd propcid the"),
            (GOD, "chpwd propcid Another.1"),
        ],
    ),
    (
        "create",
        &[
            (ANN, "create 40000 40000"),
            (GOD, "create"),
            (GOD, "create 5"),
            (GOD, "create 6 5"),
            (GOD, "create -1 1"),
            (GOD, "create 49999 50000"),
            (GOD, "create 1 13501"),
            (GOD, "create 40000+40001"),
            (GOD, "create 40001 40001"),
            (GOD, "at 40000 look"),
            (GOD, "at 40001 look"),
        ],
    ),
    (
        "csocket",
        &[
            (GOD, "csocket"),
            (GOD, "csocket propann"),
            (GOD, "csocket -1"),
            (GOD, "csocket 99"),
            // Themselves, and the one above them.
            (GOD, "csocket 44"),
            (GOD, "csocket 45"),
        ],
    ),
    (
        "debug",
        &[(GOD, "debug"), (GOD, "debug 1"), (GOD, "debug 2")],
    ),
    (
        "deny",
        &[
            (GOD, "deny nobody"),
            (GOD, "deny dummy now"),
            // They are asked for their levels, and not for their trust.
            (GOD, "deny dummy"),
            (GOD, "deny dummy"),
        ],
    ),
    (
        "duplicate",
        &[
            (GOD, "duplicate"),
            (GOD, "duplicate nobody"),
            (GOD, "duplicate propann"),
            (GOD, "duplicate dummy 0"),
            // The newest is the first that is found, so the old one stays.
            (GOD, "duplicate dummy 2"),
            (GOD, "look"),
            (GOD, "chomp dummy"),
            (GOD, "chomp dummy"),
            // It is one, if it is no number.
            (GOD, "duplicate dummy two"),
            (GOD, "chomp dummy"),
        ],
    ),
    (
        "echo",
        &[
            (GOD, "echo"),
            (GOD, "echo $CRred$CN and a $n"),
            (GOD, "say here"),
            (GOD, "echo"),
            (GOD, "echo without me"),
            // Whoever is no god changes only how they read themselves.
            (ANN, "echo hello"),
            (ANN, "echo"),
            (ANN, "say here"),
            (ANN, "echo"),
        ],
    ),
    (
        "edit",
        &[
            (ANN, "edit name Morning"),
            (GOD, "edit"),
            (GOD, "edit nowhere"),
            (GOD, "edit 40006 name lamp"),
            (GOD, "edit 50000 50000 fs 0 none"),
            (GOD, "edit 36401 49901 fs 0 none"),
            (GOD, "edit 40006 40008 fs 12 none"),
            (GOD, "at 40006 look"),
            (GOD, "edit 40006a 40008b fs 0 none"),
            (GOD, "at 40006 edit name Lamp Room"),
            (GOD, "at 40006 edit description"),
            (GOD, "look at the lamp.@"),
            (GOD, "at 40006 edit exdsc west"),
            (GOD, "at 40006 edit exit east 40007 5 -1"),
            (GOD, "hold latch@"),
            (GOD, "at 40006 edit exdsc east"),
            (GOD, "look through.@"),
        ],
    ),
    (
        "events",
        &[
            (GOD, "events"),
            (GOD, "events not-a-clock"),
            (GOD, "events the P the AfF ignored"),
            (GOD, "events real"),
        ],
    ),
    (
        "exp",
        &[
            (GOD, "exp"),
            (GOD, "exp amount"),
            (GOD, "exp nobody 500"),
            (GOD, "exp dummy 500"),
            (GOD, "exp propbob 500"),
        ],
    ),
    (
        "fiddle",
        &[
            (GOD, "fiddle"),
            (GOD, "load o 3022"),
            (GOD, "fiddle nothing level 3"),
            (GOD, "fiddle sword"),
            (GOD, "fiddle sword edge 3"),
            (GOD, "fiddle sword list edge"),
            (GOD, "fiddle the sword with level 3"),
            (GOD, "fiddle sword level"),
            (GOD, "fiddle sword lev 3x"),
            (GOD, "fiddle sword li level"),
            // It is too much for whoever has it, until it is gone.
            (GOD, "load o danish"),
            (GOD, "drop danish"),
            (GOD, "fiddle sword weight 100000"),
            (GOD, "get danish"),
            (GOD, "junk sword"),
            (GOD, "get danish"),
            (GOD, "junk danish"),
        ],
    ),
    (
        "find",
        &[
            (GOD, "find"),
            (GOD, "find nobody"),
            (GOD, "find all"),
            (GOD, "find !update"),
            (GOD, "color"),
            (GOD, "find"),
            (GOD, "find 1"),
            (GOD, "color"),
        ],
    ),
    (
        "force",
        &[
            (GOD, "force"),
            (GOD, "force propann"),
            (GOD, "force propann !"),
            (GOD, "force propann say I pay $10"),
            (GOD, "force propdee say no"),
            (GOD, "force propgod say no"),
            (GOD, "force dummy smile"),
            // Dee is asked first, and may not be touched.
            (GOD, "force room smile"),
            (GOD, "force all smile"),
            (ANN, "force propbob smile"),
        ],
    ),
    (
        "freeze",
        &[
            (GOD, "freeze nobody"),
            (GOD, "freeze propdee"),
            (GOD, "freeze propann"),
            (GOD, "freeze propann"),
            (ANN, "look"),
            (ANN, "look"),
            // She cannot, as the god came first in this pulse.
            (ANN, "look"),
            (ANN, "look"),
        ],
    ),
    (
        "goto",
        &[
            (GOD, "goto"),
            (GOD, "goto propbob"),
            (GOD, "goto nobody"),
            (GOD, "goto 2638"),
            (GOD, "goto 49998"),
            // Nothing was there, and now there is a room.
            (GOD, "goto 4295015296"),
            (GOD, "goto 48000east"),
            (GOD, "goto 48000"),
            (GOD, "goto 50000"),
            (EVE, "goto 363"),
            (GOD, "goto board"),
            (GOD, "goto home"),
        ],
    ),
    (
        "highfive",
        &[
            (GOD, "highfive"),
            (GOD, "highfive nobody"),
            // All the world reads of these two.
            (GOD, "highfive propdee"),
            (DEE, "highfive self"),
            (GOD, "highfive propann"),
            (ANN, "highfive propgod"),
            (ANN, "highfive self"),
            (ANN, "highfive dummy"),
        ],
    ),
    (
        "home",
        &[
            (GOD, "home"),
            (GOD, "home 2638"),
            (GOD, "home 48001"),
            (GOD, "home nowhere"),
            (GOD, "home here"),
        ],
    ),
    (
        "inscribe",
        &[
            (GOD, "inscribe"),
            (GOD, "load o 21"),
            (GOD, "inscribe book"),
            (GOD, "inscribe book nonsense"),
            (GOD, "inscribe nothing fireball"),
            (GOD, "inscribe board fireball"),
            (GOD, "inscribe book fireball"),
            (GOD, "inscribe book cure li"),
            (GOD, "inscribe book 'armor'"),
            (GOD, "inscribe book armor"),
            (GOD, "inscribe book sanctuary"),
            (GOD, "inscribe book haste"),
            (GOD, "look book"),
            (GOD, "save"),
            (GOD, "junk book"),
        ],
    ),
    (
        "instazone",
        &[
            (ANN, "instazone 2625 3111"),
            (GOD, "instazone"),
            (GOD, "instazone 4 3"),
            (GOD, "instazone 50000 50000"),
            (GOD, "instazone 2625 3111"),
            (GOD, "instazone 2625,3111,sketch"),
            (GOD, "instazone 399 399 wide"),
        ],
    ),
    (
        "invisible",
        &[
            (GOD, "invisible"),
            (GOD, "goto 2638"),
            (GOD, "goto home"),
            (GOD, "invisible"),
            (GOD, "invisible 99"),
            (GOD, "invisible 4"),
            (GOD, "vis"),
            (GOD, "say here"),
        ],
    ),
    (
        "judge",
        &[
            (GOD, "judge"),
            (GOD, "judge nobody"),
            (GOD, "judge dummy killer"),
            (GOD, "judge propdee"),
            (GOD, "judge propann"),
            (GOD, "judge propann killer"),
            (GOD, "judge propann thief"),
            (GOD, "judge propann loser"),
            (GOD, "judge propann guilty"),
            (GOD, "judge propann"),
            (GOD, "judge propann nothief"),
            (GOD, "judge propann innocent"),
        ],
    ),
    ("listwiz", &[(GOD, "listwiz")]),
    (
        "load",
        &[
            (GOD, "load"),
            (GOD, "load thing"),
            (GOD, "load mobile"),
            (GOD, "load mob 99999"),
            (GOD, "load m 3142"),
            (GOD, "load m secretary"),
            (GOD, "load object 99999"),
            (GOD, "load o 3022"),
            (GOD, "load the o sword"),
            (GOD, "load o full 3022"),
            // A flute, which is due from now on, and has nothing to be heard. Neither has this one next door.
            (GOD, "load o full 22027"),
            (GOD, "load m 7805"),
            (GOD, "load o full"),
            (GOD, "load o 3095"),
            (GOD, "look"),
            (GOD, "inventory"),
            // Eve is a lesser god, and may not load all that there is.
            (EVE, "load"),
            (EVE, "load m secretary"),
            (EVE, "load o danish"),
            (EVE, "load o danish"),
            (EVE, "load o 3022"),
            // All that is for others only, and that there is, and one that is not.
            (EVE, "load o 3095"),
            (EVE, "load o 15831"),
            (EVE, "load o 22050"),
            (EVE, "load o 24000"),
            (EVE, "load o 24010"),
            (EVE, "load o 29000"),
            (EVE, "load o 4146"),
            (EVE, "load o full danish"),
            (EVE, "load o random danish"),
            (EVE, "load file motd"),
            (EVE, "load player propann"),
            (EVE, "inventory"),
        ],
    ),
    (
        "logall",
        &[
            (GOD, "logall"),
            (GOD, "logall nobody"),
            (GOD, "logall propann"),
            (GOD, "logall propann"),
        ],
    ),
    (
        "make",
        &[
            (GOD, "make"),
            (GOD, "make a small tree"),
            (GOD, "make   Two  words "),
            (GOD, "inventory"),
            (GOD, "look tree"),
            (GOD, "hold tree"),
            (GOD, "fiddle words list weight"),
            (GOD, "save"),
            (GOD, "drop words"),
            (GOD, "look"),
            (EVE, "make $n ~N"),
            (GOD, "junk tree"),
            (GOD, "chomp words"),
        ],
    ),
    (
        "meteor",
        &[
            (GOD, "meteor"),
            (GOD, "meteor nobody"),
            (GOD, "meteor dummy"),
            (GOD, "meteor propdee"),
        ],
    ),
    (
        "mpstat",
        &[
            (GOD, "mpstat"),
            (GOD, "mpstat nobody"),
            (GOD, "mpstat 31999"),
            // Whoever is no god reads nothing.
            (ANN, "mpstat dummy"),
            (GOD, "mpstat dummy"),
            // One has programs of the older language, and the other of the newer one.
            (GOD, "mpstat 15102"),
            (GOD, ENOUGH),
            (GOD, "mpstat 1800"),
            (GOD, ENOUGH),
        ],
    ),
    (
        "nohassle",
        &[
            (DEE, "nohassle"),
            (DEE, "nohassle"),
            (DEE, "nohassle propann"),
            (DEE, "nohassle nobody"),
            (GOD, "nohassle nobody"),
            (GOD, "nohassle propdee"),
            (GOD, "nohassle propann"),
            (GOD, "nohassle"),
            // They have just set it, and the god who is above them ends it.
            (DEE, "nohassle propgod"),
            (GOD, "nohassle"),
            (GOD, "nohassle"),
            (GOD, "nohassle"),
        ],
    ),
    ("nominate", &[(GOD, "nominate"), (GOD, "nominate propann")]),
    (
        "noshout",
        &[
            (GOD, "noshout"),
            (GOD, "noshout propdee"),
            (GOD, "noshout propann"),
            (GOD, "noshout propann"),
        ],
    ),
    (
        "opstat",
        &[
            (GOD, "opstat"),
            (GOD, "opstat nothing"),
            // Whoever is no god reads nothing.
            (ANN, "opstat 4"),
            (GOD, "opstat bread"),
            (GOD, "opstat 4"),
            (GOD, ENOUGH),
        ],
    ),
    // Whom they are for is in the story [`messages`].
    (
        "page",
        &[(GOD, "page"), (GOD, "page list"), (ANN, "page help")],
    ),
    (
        "path",
        &[
            (GOD, "path"),
            (GOD, "goto 3111"),
            (GOD, "path propbob"),
            (GOD, "path propbob again"),
            (GOD, "path .Propbob"),
            (GOD, "path .propbob"),
            // One digit for each crossing, with colors off and on.
            (GOD, "path grocer"),
            (GOD, "path .grocer"),
            (GOD, "color"),
            (GOD, "path .grocer"),
            (GOD, "color"),
            (GOD, "path .Grocer"),
            (GOD, "goto home"),
        ],
    ),
    (
        "player",
        &[
            (GOD, "player list"),
            (GOD, "player score propann"),
            (EVE, "player attr propgod"),
            (FAY, "load m 6828"),
            (FAY, "player score lich"),
            (FAY, "purge lich"),
        ],
    ),
    (
        "poofin",
        &[
            (GOD, "poofin"),
            (GOD, "poofin show"),
            (GOD, "poofin ~N comes in ~H cloud of smoke"),
            (GOD, "poofin show"),
            // Nothing is behind the mark, and before it no more than there is.
            (GOD, "poofin Boo~"),
            (GOD, "poofin show"),
            (GOD, "goto 2638"),
            (GOD, "goto home"),
            (GOD, "mask"),
            (ANN, "look"),
            (GOD, "poofin def"),
            (GOD, "poofin show"),
            (GOD, "goto home"),
        ],
    ),
    (
        "poofout",
        &[
            (GOD, "poofout"),
            (GOD, "poofout ~N goes in ~H cloud, ~~N"),
            (GOD, "poofout show"),
            (GOD, "goto 2638"),
            (GOD, "goto home"),
            (GOD, "poofout def"),
            (GOD, "goto home"),
        ],
    ),
    (
        "purge",
        &[
            (GOD, "purge nobody"),
            // Nobody above them. A lesser god does not empty a room either.
            (GOD, "purge propdee"),
            (EVE, "purge propfay"),
            (EVE, "purge"),
            (EVE, "load o danish"),
            (EVE, "drop danish"),
            (EVE, "purge danish"),
            // Nor does she take one away.
            (EVE, "purge room 3111"),
            (GOD, "purge room"),
            (GOD, "purge room 0"),
        ],
    ),
    (
        "qfunc",
        &[
            (ANN, "qfunc rooms 1000"),
            (GOD, "qfunc"),
            (GOD, "qfunc rooms"),
            (GOD, "qfunc rooms 0"),
            (GOD, "qfunc rooms -1000"),
            (GOD, "qfunc rooms 1000"),
            (GOD, "qfunc r 1000x"),
            // One is as long as that, and none is a little longer.
            (GOD, "qfunc items 867"),
            (GOD, "qfunc items 868"),
            (GOD, "qfunc mobs 300"),
            (GOD, "qfunc doors 300"),
            // It counts with 64 bits.
            (GOD, "qfunc rooms 4294967297"),
        ],
    ),
    (
        "questup",
        &[
            (GOD, "questup"),
            (GOD, "questup nobody 5"),
            (GOD, "questup propann 5"),
            (GOD, "questup dummy 60"),
            (GOD, "questup dummy 0"),
            // No number at all is 1.
            (GOD, "questup dummy sixty"),
        ],
    ),
    (
        "reimb",
        &[
            (GOD, "reimb"),
            (GOD, "reimb nobody"),
            (GOD, "reimb dummy"),
            (GOD, "reimb propann"),
        ],
    ),
    (
        "reincarnate",
        &[
            (GOD, "reincarnate"),
            (GOD, "reincarnate nobody mage"),
            (GOD, "reincarnate propann mage"),
        ],
    ),
    (
        "reroll",
        &[
            (GOD, "reroll"),
            (GOD, "reroll nobody"),
            (GOD, "reroll dummy"),
            (GOD, "reroll propbob"),
        ],
    ),
    (
        "restore",
        &[
            (GOD, "restore"),
            (GOD, "restore nobody"),
            (GOD, "restore dummy"),
            (GOD, "restore propbob"),
        ],
    ),
    ("rewiz", &[(GOD, "rewiz"), (GOD, "herolist")]),
    (
        "rload",
        &[
            (ANN, "rload 40003 40004 workshop"),
            (GOD, "rload"),
            (GOD, "rload 40003"),
            (GOD, "rload 40003 40004 missing"),
            (GOD, "rload 40003 40004 workshop"),
            (GOD, "at 40003 rload 40003 40004 workshop"),
            (GOD, "rload 40003 40005 workshop"),
            (EVE, "rload 40003 40004 archive/floor"),
            (GOD, "load room 40003 40004 archive/floor"),
            (GOD, "load room 40003"),
            (GOD, "rload 40003 40004 torn"),
            (GOD, "at 40003 look"),
            (GOD, "rsave 40003 40004 retained"),
        ],
    ),
    (
        "rpstat",
        &[
            (GOD, "rpstat"),
            (GOD, "rpstat here"),
            (GOD, "rpstat 99999999"),
            (ANN, "rpstat 1820"),
            (GOD, "rpstat 3001"),
            (GOD, "rpstat 1820"),
            (GOD, ENOUGH),
        ],
    ),
    (
        "rsave",
        &[
            (ANN, "rsave 40000 40001"),
            (GOD, "rsave"),
            (GOD, "rsave 40000"),
            (GOD, "rsave 40001 40000"),
            (GOD, "rsave 40000 50000 area"),
            (GOD, "rsave 40000 40001 watch"),
            (GOD, "rsave 40000 40001 area"),
            (GOD, "rsave 399 400"),
        ],
    ),
    (
        "scatter",
        &[
            (GOD, "scatter nobody"),
            (GOD, "scatter"),
            (GOD, "transfer dummy"),
            (GOD, "scatter propann"),
            (GOD, "transfer propann"),
            (GOD, "at 2638 scatter board"),
        ],
    ),
    (
        "setlog",
        &[
            (GOD, "setlog"),
            (GOD, "setlog mprog"),
            (GOD, "setlog show"),
            (GOD, "setlog none"),
            (GOD, "setlog all"),
            (GOD, "setlog mprog"),
        ],
    ),
    (
        "show",
        &[(EVE, "show rooms 0"), (GOD, "show zones"), (GOD, "0")],
    ),
    ("shutdow", &[(GOD, "shutdow")]),
    (
        "shutdown",
        &[
            (GOD, "shutdown now"),
            (GOD, "shutdown timed"),
            (GOD, "shutdown cancel"),
            (GOD, "shutdown timed soon"),
            (GOD, "shutdown timed -5"),
            // So many seconds are more than 32 bits have.
            (GOD, "shutdown timed 40000000"),
            (GOD, "events r the AuTo"),
            (GOD, "events real nothing"),
            (GOD, "shutdown timed"),
            (GOD, "shutdown timed 3"),
            (GOD, "shutdown timed"),
            (GOD, "shutdown cancel"),
        ],
    ),
    // The next connection will ask for a name. The six here keep their numbers.
    ("slownames", &[(GOD, "slownames")]),
    (
        "snoop",
        &[
            (GOD, "snoop"),
            (GOD, "snoop nobody"),
            // Monsters read nothing.
            (GOD, "snoop dummy"),
            (GOD, "snoop propgod"),
            (GOD, "snoop propdee"),
            (GOD, "snoop propann"),
            (GOD, "snoop"),
            (EVE, "snoop propgod"),
        ],
    ),
    (
        "stat",
        &[
            (GOD, "stat"),
            (GOD, "stat nobody"),
            (GOD, "stat room"),
            (EVE, "stat room"),
            // Their next input closes the page. Both gods still have commands to give.
            (GOD, "0"),
            (EVE, "0"),
            (GOD, "stat board"),
            (GOD, "stat fountain"),
        ],
    ),
    (
        "stats",
        &[
            (GOD, "stats"),
            (GOD, "stats st"),
            (GOD, "stats nothing"),
            // A negative interval marks it running without scheduling a signal.
            (GOD, "stats sta -1"),
            (GOD, "stats"),
            (GOD, "stats start"),
            (GOD, "stats r"),
            (GOD, "stats s"),
            (GOD, "stats"),
        ],
    ),
    (
        "stealth",
        &[
            (GOD, "stealth propann"),
            (GOD, "stealth propdee"),
            (GOD, "stealth"),
            (GOD, "invisible"),
            (GOD, "goto 2638"),
            (GOD, "goto home"),
            (GOD, "vis"),
            (DEE, "stealth"),
            (DEE, "stealth propgod"),
            (DEE, "stealth propgod"),
            (DEE, "stealth"),
        ],
    ),
    (
        "string",
        &[
            (GOD, "string"),
            (GOD, "string char nobody"),
            (GOD, "string obj nothing ??"),
            (GOD, "string char nobody title"),
            (GOD, "string c self title This is me"),
            (GOD, "string c propdee title Above me"),
            (GOD, "string c dummy t"),
            (GOD, "string c dummy name"),
            (GOD, "string c dummy delete"),
            (GOD, "string c propann long No"),
            (EVE, "string c propann name Notallowed"),
            (EVE, "string c propann short Notallowed"),
        ],
    ),
    (
        "swapzone",
        &[
            (ANN, "swapzone 6"),
            (GOD, "swapzone"),
            (GOD, "swapzone the"),
            (GOD, "swapzone .5"),
            (GOD, "swapzone -1"),
            (GOD, "swapzone 3east"),
            (GOD, "swapzone 150"),
            (GOD, "swapzone 4294967302"),
            (GOD, "swapzone 3"),
            (GOD, "zreset 6"),
            (GOD, "at 500 swapzone 6"),
            (GOD, "swapzone the 6.5 now"),
            (GOD, "swapzone 6"),
        ],
    ),
    (
        "switch",
        &[
            (GOD, "switch"),
            (GOD, "switch nobody"),
            (GOD, "switch propgod"),
            (GOD, "switch propann"),
            // Not while they listen to somebody.
            (GOD, "switch dummy"),
            (DEE, "return"),
        ],
    ),
    (
        "system",
        &[
            (GOD, "system"),
            (GOD, "system $CGgreen$CN and  a $n"),
            (FAY, "system   three"),
        ],
    ),
    (
        "teleport",
        &[
            (GOD, "teleport"),
            (GOD, "teleport nobody 2638"),
            (GOD, "teleport propgod 2638"),
            (GOD, "teleport propdee 2638"),
            (GOD, "teleport propann"),
            (GOD, "teleport propann 48001"),
            (GOD, "teleport propann 10519"),
            (GOD, "teleport propann 33000"),
            (GOD, "teleport propann propgod"),
            (EVE, "teleport propann 363"),
        ],
    ),
    (
        "transfer",
        &[
            (GOD, "transfer"),
            (GOD, "transfer propdee"),
            (GOD, "transfer propbob"),
            (GOD, "transfer dummy"),
            (GOD, "goto 2638"),
            // Of these, too, Dee is the first.
            (GOD, "transfer all"),
        ],
    ),
    (
        "unban",
        &[
            (GOD, "unban"),
            (GOD, "unban good.example.org"),
            (GOD, "unban evil.example.org"),
            (GOD, "ban"),
        ],
    ),
    (
        "users",
        &[
            (GOD, "users"),
            // The extra who service is off. Even a high god gets do_not_here.
            (DEE, "whod"),
            (BOB, "whod"),
            (EVE, "users"),
            (EVE, "users PROP"),
            (EVE, "users nobody"),
            (GOD, "invisible 4"),
            (EVE, "users"),
            (GOD, "vis"),
        ],
    ),
    (
        "viewfile",
        &[
            (GOD, "viewfile"),
            (GOD, "viewfile typo"),
            // The next key ends it, and may be no command: that would be lost.
            (GOD, "viewfile twstory"),
            (GOD, "0"),
        ],
    ),
    (
        "wizcomm",
        &[
            (GOD, "wizcomm"),
            (GOD, "wizcomm the"),
            (GOD, "wizcomm h"),
            (GOD, "wizcomm list"),
            (GOD, "wizcomm nobody"),
            (GOD, "wizcomm propann"),
            (GOD, "wizcomm dummy"),
            (GOD, "wizcomm propfay"),
            (GOD, ENOUGH),
        ],
    ),
    ("wizlock", &[(GOD, "wizlock"), (GOD, "wizlock")]),
    (
        "wizrep",
        &[
            (GOD, "wizrep the dummy stands around"),
            (GOD, "wizrep"),
            (EVE, "viewfile wizreport"),
            (GOD, "viewfile wizreport"),
        ],
    ),
    (
        "wizset",
        &[
            (GOD, "wizset"),
            (EVE, "wizset all propeve"),
            (GOD, "wizset stat propann"),
            (GOD, "wizset stat the propann"),
        ],
    ),
    (
        "zexit",
        &[
            (ANN, "zexit 3"),
            (GOD, "zexit"),
            (GOD, "zexit east"),
            (GOD, "zexit -1"),
            (GOD, "zexit 0"),
            (GOD, "zexit 3x"),
            (GOD, "zexit 4294967299"),
        ],
    ),
    (
        "zreset",
        &[
            (ANN, "zreset 3"),
            (GOD, "zreset east"),
            (GOD, "zreset -2"),
            (GOD, "zreset 150"),
            (GOD, "zreset 3east"),
            (GOD, "zreset 4294967295"),
            (GOD, "zreset +149"),
            (GOD, "at 399 zreset"),
        ],
    ),
];

/// Time for all of these lines, and for what the last one takes.
fn told(story: History, name: &str, lines: Lines) -> History {
    let of = |who| lines.iter().filter(|(one, _)| *one == who).count();
    let most = lines.iter().map(|(who, _)| of(*who)).max().unwrap_or(0);
    story.step(name, lines, most + 3)
}

/// The world as it is shipped, but nobody and nothing is in it until these commands bring them, which
/// are for the zone where the guards of the city are.
fn world_with(label: &str, resets: &[&str]) -> World {
    const ZONE: &[u8] = b"Sanctuary South~\n";
    let world = World::for_client(label);
    let zones = world.lib().join("tinyworld.zon");
    let text = fs::read(&zones).unwrap();
    let is_command = |line: &[u8]| {
        // S ends a zone, and in one place a space comes after it.
        let is_letter = matches!(line, [letter, b' ', ..] if letter.is_ascii_uppercase());
        is_letter && line[0] != b'S' && !line.contains(&b'~')
    };
    let mut kept = Vec::new();
    let mut lines = text.split_inclusive(|c| *c == b'\n');
    while let Some(line) = lines.next() {
        if !is_command(line) {
            kept.extend(line);
        }
        if line == ZONE {
            kept.extend(lines.next().unwrap());
            for reset in resets {
                kept.extend(format!("{reset}\n").bytes());
            }
        }
    }
    fs::write(&zones, kept).unwrap();
    // A story can add the first program of its kind.
    for folder in [
        "progs/mobprogs",
        "progs/objprogs",
        "progs/roomprogs",
        "progs/zoneprogs",
    ] {
        fs::create_dir_all(world.lib().join(folder)).unwrap();
    }
    // These reports are compared with the files in lib. A missing folder is an error for the gods.
    for folder in ["actions", "help_request", "pkill"] {
        fs::create_dir(world.root.join("logs").join(folder)).unwrap();
    }
    world
}

fn empty_world(label: &str) -> World {
    world_with(label, &[])
}

fn berserk_charm(position: i16) -> Object {
    const APPLY_SPELL: i16 = 29;
    let mut charm = item(1, position);
    charm.affects[0] = (APPLY_SPELL, AffectFlags::BERSERK.0 as i32);
    charm
}

/// Two who come for the first time, leave and come back in every way that there is. A third one chooses the
/// temple where they are.
fn comings_and_goings(seed: u64) -> History {
    const TEMPLE: i32 = 3001;
    let cid = Save {
        home: GUARDS,
        objects: vec![berserk_charm(HELD)],
        ..in_room(TEMPLE, CID)
    };
    fn with_unfinished_saves(label: &str) -> World {
        let world = empty_world(label);
        // Their characters are complete. One missing item, one missing
        // alias, and a third character whose name does not match the file.
        for (file, owner, left) in [
            ("propgear", "propgear", 3),
            ("propalias", "propalias", 1),
            ("propother", "propnone", 1),
        ] {
            let mut save = in_room(TEMPLE, owner);
            save.objects.clear();
            save.aliases.clear();
            let mut bytes = save.encode();
            // The final three bytes are the object and alias counts.
            let at = bytes.len() - left;
            bytes[at] = 1;
            assert!(game::save::read(&bytes).is_err());
            // ReadPlayer uses the entry it found, including the folder.
            // The second name differs even on a case-insensitive disk.
            let entry = match file {
                "propgear" => world.save_path(file).with_file_name("PropGear"),
                "propalias" => world.lib().join("players.d/o/propalias"),
                _ => world.save_path(file),
            };
            fs::write(entry, bytes).unwrap();
        }
        world
    }
    // Either menu change reads the whole save before writing it.
    let edit = if seed == SEEDS[0] {
        [IDA, PASSWORD, "", "2", "Ida is here.", "@", "1"]
    } else {
        [IDA, PASSWORD, "", "4", "another", "another", "1"]
    };
    let mut story = History::new("comings", seed, with_unfinished_saves)
        .player(CID, cid, false)
        .newcomer(ANN)
        .newcomer(BOB)
        .makes(ANN)
        .step("ann comes in", &[(ANN, "1")], 4)
        .step("before bob", &[(ANN, "world")], 3)
        .makes(BOB)
        .step("bob comes in", &[(BOB, "1")], 4)
        .step("they look", &[(ANN, "look"), (BOB, "look")], 3)
        .step("ann speaks", &[(ANN, "say hello")], 3)
        .step("bob walks", &[(BOB, "down"), (BOB, "up")], 5)
        .step(
            "what they have",
            &[(ANN, "inventory"), (BOB, "equipment")],
            3,
        )
        .step("ann leaves", &[(ANN, "quit")], 3)
        .step("ann is back", &[(ANN, "1"), (ANN, "look")], 5)
        .hangs_up(BOB, 5)
        .log_in(BOB)
        .step("bob is back", &[(BOB, "say back"), (BOB, "look")], 5)
        .log_in(BOB)
        .step("bob is there twice", &[(BOB, "say again")], 5)
        .older_hangs_up(BOB, 3)
        .step(
            "bob is still there",
            &[(BOB, "say still"), (ANN, "world")],
            3,
        )
        .step("ann saves", &[(ANN, "save")], 3)
        .step("ann goes", &[(ANN, "quit"), (ANN, "0")], 5)
        // Once with a password that is not theirs.
        .connects(ANN, &[ANN, "simsim", PASSWORD, "", "1"])
        .log_in(CID)
        .step("cid has another home", &[(CID, "temple")], 3)
        .step("time passes", &[(CID, "world")], 320)
        .step("cid goes", &[(CID, "quit")], 3)
        .player(
            IDA,
            Save {
                affects: vec![
                    blessing_for(0, 0),
                    Affect {
                        kind: Skill::Armor.number() as i16,
                        ..blessing_for(0, 0)
                    },
                ],
                objects: vec![item(1, -1), item(2, -1)],
                ..in_room(TEMPLE, IDA)
            },
            false,
        )
        .player(JAN, in_room(TEMPLE, JAN), false)
        .connects(JAN, &[JAN, PASSWORD, "", "2", "Jan is here.", "@", "0"])
        .connects(IDA, &edit)
        .step("ida sees her spells", &[(IDA, "affects")], 3)
        .step("ida drops one", &[(IDA, "drop thing")], 3)
        .step("ida looks again", &[(IDA, "inventory")], 3)
        .stop();
    // Cid comes in after a rename, before a fresh save. Jan writes
    // at the menu with a name inside the file still shared by Ida.
    for (name, old) in [(CID, "propformer"), (JAN, IDA)] {
        let player = story.players.iter_mut().find(|p| p.name == name).unwrap();
        let save = player.save.take().unwrap();
        player.save = Some(conformance::playable::named(save, old));
    }
    story
}

/// Three who own something that makes sounds, and behind it a bag. The first sound of a thing comes after as
/// long as its kind says, but in the first pulse of an hour luck decides it, as whole zones come then. So it
/// does for Bob alone: Ann comes in a pulse before that one, and Cid a pulse later.
fn things_that_sound(seed: u64) -> History {
    let blessed = |name, by| Save {
        affects: vec![Affect {
            duration: 1,
            ..blessing_for(20, by)
        }],
        ..in_room(3001, name)
    };
    let story = History::new("sounds", seed, empty_world)
        .player(FAY, blessed(FAY, 3), false)
        .player(IDA, blessed(IDA, 4), false);
    let known = [Skill::Armor, Skill::MonsterSummoning];
    let god = Save {
        trust: 10,
        god_info: [1, -1],
        log_flags: 0,
        // Two at the same time. The newest comes first.
        affects: vec![blessing_for(20, 1), blessing_for(20, 2)],
        ..expert(3001, GOD, Class::Mage, &known)
    };
    let eve = Save {
        affects: vec![Affect {
            kind: Skill::MonsterSummoning.number() as i16,
            bitvector: AffectFlags::CHARM.0 as i32,
            ..blessing_for(0, 0)
        }],
        ..in_room(3001, EVE)
    };
    let story = story.player(GOD, god, false).log_in(GOD);
    let story = SOUNDING
        .iter()
        .fold(story, |story, (name, number, pulses)| {
            let sounds = Object {
                vnum: *number,
                type_flag: 23,
                wear_flags: 1,
                // An older save can differ from the kind in the world's current files. Only
                // the later sounds follow the interval in the save.
                value: [*pulses + 5, 0, 0, 0],
                action: format!("Something of {name} sounds.\n\r").into_bytes(),
                ..item(1, -1)
            };
            let save = Save {
                objects: vec![sounds, bag()],
                ..if *name == CID {
                    expert(3001, name, Class::Paladin, &[Skill::Aura])
                } else {
                    in_room(3001, name)
                }
            };
            story.player(name, save, false)
        });
    let at_the_menu = |story: History, name: &&str| story.connects(name, &[*name, PASSWORD, ""]);
    let story = [ANN, BOB, CID].iter().fold(story, at_the_menu);
    let hour = u64::from(PULSES_IN_AN_HOUR);
    let at_start = Heart::<()>::start(UnixTime((START + seed) as i64)).tick().0;
    // What somebody types is done before the pulse counts. If the menus took us past the
    // first hour, wait for the next one.
    let story = on_the_second(story, hour, hour - at_start)
        .step("ann comes in", &[(ANN, "1")], 1)
        .step("bob comes in", &[(BOB, "1")], 1)
        .step("cid comes in", &[(CID, "1")], 1)
        .step(
            "they listen",
            &[(GOD, "events p the Obj"), (GOD, "events pulse aff")],
            288,
        )
        // Cid's next sound is in the next hour, Ann's in this one. Cid's slot is listed first.
        .step("near the hour", &[(GOD, "events pulse object")], 32)
        .step("after an hour", &[(GOD, "events pulse object")], 2)
        .step("ann leaves", &[(ANN, "quit")], 5)
        .step("one sound is gone", &[(GOD, "events pulse object")], 2)
        // The trap waits ten seconds. The aura would act after twenty pulses, but Cid ends it.
        .step(
            "two clocks",
            &[(CID, "trap sleep"), (CID, "aura decompose")],
            3,
        )
        .step("a trap", &[(GOD, "events r spevent")], 2)
        .step("an aura", &[(GOD, "events p spevent")], 2)
        .step("cid ends the aura", &[(CID, "aura decompose")], 2)
        .step("no aura", &[(GOD, "events p spevent")], 44)
        .step("no trap", &[(GOD, "events r spevent")], 2)
        // The first read begins an hour even while Fay chooses. Her body gets
        // a fresh copy on entry. The menu after quitting has none.
        .connects(FAY, &[FAY, PASSWORD, ""])
        .step("while fay chooses", &[(GOD, "events p aff")], 2)
        .hangs_up(FAY, 2)
        .step("fay hangs up", &[(GOD, "events p aff")], 2)
        .connects(FAY, &[FAY, PASSWORD, ""])
        // Ida is still reading the news when the game closes for repairs.
        .connects(IDA, &[IDA, PASSWORD])
        .step("closed for repairs", &[(GOD, "wizlock")], 2)
        .step("ida reads of the closure", &[(IDA, "")], 2);
    // Keep Eve's wait exactly one hour. Bob leaves at the same point in
    // the hour as he entered. Counting his things makes the bell briefly.
    let since = story.next_pulse() - story.pulse_of("bob comes in");
    let wait = (hour - since % hour) % hour;
    let story = story
        .step("before bob leaves", &[], wait as usize)
        .step("bob leaves", &[(BOB, "quit")], 1)
        .step("a menu hour", &[], (hour - wait - 1) as usize)
        .step("still choosing", &[(GOD, "events p aff")], 2)
        // The next hour begins wait - 2 pulses from here. Bob finishes
        // his description just then. Read his bell once for the edit
        // and once for the new count, but never give it a turn.
        .step("the spell wears off", &[], (wait - 3) as usize)
        .step("bob writes", &[(BOB, "2")], 1)
        .step("the bell answers", &[(BOB, "Polished brass.@")], 1)
        .step("the spell wears off", &[], (hour - wait + 1) as usize)
        .step("nothing left here", &[(GOD, "events p aff")], 2)
        .hangs_up(IDA, 2)
        .step("open again", &[(GOD, "wizlock")], 2)
        .step("fay comes in", &[(FAY, "1")], 4)
        .step("fay plays", &[(GOD, "events p aff")], 2)
        .step("fay leaves", &[(FAY, "quit")], 5)
        .step("back at the menu", &[(GOD, "events p aff")], 2)
        // The same charm from a save has an ordinary timer, as does a spell paid for by the hour.
        .player(EVE, eve, false)
        .log_in(EVE)
        .step(
            "ordinary timers",
            &[
                (GOD, "cast 'armor'"),
                (GOD, "events p aff"),
                (GOD, "events p charm"),
            ],
            4,
        )
        .step(
            "a goblin follows",
            &[(GOD, "cast 'monsum' goblin"), (GOD, "events p charm")],
            4,
        )
        .step(
            "the payment ends",
            &[(GOD, "dispel goblin"), (GOD, "events p charm")],
            4,
        );
    // Extracting a player reads their last save before deleting it. At the
    // same point of the hour the first sound of Cid's item needs a draw.
    let since = story.next_pulse() - story.pulse_of("bob comes in");
    let wait = (hour - since % hour) % hour;
    story
        .deletes(CID)
        .step("before the meteor", &[], wait as usize)
        .step("the last sound", &[(GOD, "meteor propcid")], 3)
        .stop()
}

/// Bags that can be heard. Ann buys one from a keeper who always has another, and Eve makes one. Each hears
/// only her own, as nobody else is near.
fn new_things_that_sound(seed: u64) -> History {
    fn world(label: &str) -> World {
        let world = city(label);
        edit(&world, "tinyworld.obj", BAG, |bag| {
            let own = "A small bag.~\n~\n15 0 16385\n8 0 0 0\n";
            assert!(bag.contains(own), "{bag}");
            bag.replace(
                own,
                "A small bag.~\nThe bag sounds.\n~\n23 0 16385\n5 0 0 0\n",
            )
        });
        world
    }
    let mut ann = in_room(GROCER, ANN);
    ann.points.gold = 1000;
    ann.objects = vec![key()];
    let eve = expert(GUARDS, EVE, Class::Mage, &[Skill::MinorCreation]);
    History::new("new-sounds", seed, world)
        .player(ANN, ann, false)
        .player(EVE, eve, false)
        .log_in(ANN)
        .log_in(EVE)
        .step("ann goes to the bank", &[(ANN, "up"), (ANN, "up")], 5)
        .step("nothing is heard there", &[], 100)
        .step(
            "ann buys a bag",
            &[
                (ANN, "down"),
                (ANN, "down"),
                (ANN, "buy bag"),
                (ANN, "up"),
                (ANN, "up"),
            ],
            8,
        )
        .step(
            "eve makes a bag",
            &[(EVE, "cast 'minor creation' bag"); 3],
            3 * 27,
        )
        .step(
            "they listen",
            &[(ANN, "inventory"), (EVE, "inventory")],
            320,
        )
        .stop()
}

const BAG: i32 = 3032;

/// Whose thing is of which kind, and how long its kind waits for the first sound.
const SOUNDING: [(&str, i16, i32); 3] = [(ANN, 22_027, 45), (BOB, 22_012, 90), (CID, 7_827, 105)];

/// The guards of the city, where a door with a lock leads to the road, and the road to the park.
const GUARDS: i32 = 3110;
const KEY: i16 = 3120;
const ROAD: i32 = 3111;
const PARK: i32 = 3112;
const BANK: i32 = 2638;
/// Where the guilds have theirs. Nobody comes there but who left there.
const VAULT: i32 = 2637;
const GROCER: i32 = 3010;
const CAFE: i32 = 3106;
const RING: i16 = 1597;
const DONATIONS: i32 = 2625;
const FOUNTAIN: i32 = 3005;
const PAWNSHOP: i32 = 2633;
const MORGUE: i32 = 3031;
const DUMP: i32 = 13_547;

/// The city, where somebody has rooms.
fn city_with_an_inn(label: &str) -> World {
    let receptionist = format!("M 0 {RECEPTIONIST} 1 {INN}");
    let emperor = format!("M 0 {EMPEROR} 1 {THRONE}");
    let wraith = format!("M 0 {WRAITH} 1 {CELL}");
    let world = city_with(label, &[&receptionist, &emperor, &wraith]);
    // The usual cup is worth two coins. The pawnshop rounds that down to nothing.
    edit(&world, "tinyworld.obj", 3102, |cup| {
        assert!(cup.contains("\n1 2 1\n"));
        cup.replace("\n1 2 1\n", "\n1 1000 1\n")
    });
    world
}

/// Where the emperor looks for the hero of the land, to give them his ring.
const THRONE: i32 = 3224;
const EMPEROR: i32 = 3206;
/// Who fetches it from everybody else, and where it waits.
const WRAITH: i32 = 3207;
const CELL: i32 = 3214;

/// What the hero of the land types there.
const HERO: Lines = &[
    (IVY, "bow"),
    (IVY, "bow"),
    (IVY, "use ring"),
    (IVY, "hold ring"),
    (IVY, "use ring"),
    (IVY, "use ring"),
    (IVY, "remove ring"),
    (IVY, "drop ring"),
    (IVY, "get ring"),
    (IVY, "look"),
    (IVY, "bow"),
];

/// Who is where a clan has its altar, where somebody gives a thing other words, and where the forger is,
/// and what they type there. Nobody else comes there.
const KEEPS: [(&str, i32, Lines); 4] = [
    (
        "propeve",
        10_620,
        &[("propeve", "list"), ("propeve", "bow evil")],
    ),
    (
        "propfay",
        10_621,
        &[("propfay", "list"), ("propfay", "restring")],
    ),
    ("propgil", 9, &[("propgil", "list"), ("propgil", "forge")]),
    (
        "propkim",
        10_622,
        &[
            ("propkim", "list"),
            ("propkim", "buy"),
            ("propkim", "donate key"),
        ],
    ),
];

/// The inn, and who has the rooms there.
const INN: i32 = 3008;
const RECEPTIONIST: i32 = 3005;

/// The board where players write to each other. One hangs in the bank of this city.
const BOARD: i32 = 3096;

/// The first of those whom the bank sends after somebody.
const HUNTER: i32 = 12_010;

/// Any word ends a long text that somebody reads page by page. This one does no harm if they read none.
const ENOUGH: &str = "look";

/// The chests for weapons, armor and everything else that somebody donates.
const CHESTS: [i32; 3] = [553, 554, 555];

/// A small city that nobody can leave. From the park it goes up to the bank and down to the grocer, and
/// from there down to the chests, the fountain, the pawnshop, the morgue and the dump.
/// A monster and a hunter stand idle with the guards.
fn city(label: &str) -> World {
    city_with(label, &[])
}

/// The same with more monsters in it.
fn city_with(label: &str, more: &[&str]) -> World {
    let board = format!("O 0 {BOARD} 1 {BANK}");
    let [weapons, armor, rest] = CHESTS.map(|chest| format!("O 0 {chest} 1 {DONATIONS}"));
    let monsters = ["M 0 545 1 3110", "M 0 3002 1 3010"];
    let things = [&*board, &weapons, &armor, &rest];
    let world = world_with(label, &[&monsters[..], more, &things].concat());
    assert!(
        !world
            .lib()
            .join(format!("{BOARD}.messages"))
            .try_exists()
            .unwrap()
    );
    fs::create_dir_all(world.lib().join("mail/p")).unwrap();
    edit(&world, "tinyworld.mob", DUMMY, toughen);
    edit(&world, "tinyworld.mob", HUNTER, toughen);
    let leads = |room, closed, ways: &[(char, i32)]| {
        edit(&world, "tinyworld.wld", room, |room| {
            with_ways(room, closed, ways)
        });
    };
    // West is the door of the guards.
    leads(ROAD, "01245", &[('1', PARK)]);
    let park = [('3', ROAD), ('4', BANK), ('5', GROCER)];
    leads(PARK, "012345", &park);
    leads(BANK, "012345", &[('5', PARK)]);
    leads(GROCER, "012345", &[('4', PARK), ('5', DONATIONS)]);
    leads(DONATIONS, "012345", &[('4', GROCER), ('5', FOUNTAIN)]);
    leads(FOUNTAIN, "012345", &[('4', DONATIONS), ('5', PAWNSHOP)]);
    leads(PAWNSHOP, "012345", &[('4', FOUNTAIN), ('5', MORGUE)]);
    leads(MORGUE, "012345", &[('4', PAWNSHOP), ('5', DUMP)]);
    leads(DUMP, "012345", &[('4', MORGUE)]);
    world
}

/// Of the door of the guards.
fn key() -> Object {
    Object {
        vnum: KEY,
        type_flag: 18,
        ..item(0, -1)
    }
}

/// What a shifter has cut out of the corpse of a monster of this kind, as `do_sample` makes it.
fn sample(number: i16, whose: &str, kind: i32) -> Object {
    const OF_A_CORPSE: i32 = 4;
    Object {
        vnum: 544,
        type_flag: ItemKind::Other as u8,
        wear_flags: 1,
        value: [0, 0, kind, OF_A_CORPSE],
        name: b"sample".to_vec(),
        short: format!("a sample of {whose}").into_bytes(),
        description: b"A small wafer of a dried hide lies here.".to_vec(),
        ..item(number, -1)
    }
}

/// A human who has this class alone, and these spells and skills as well as anybody may. The game cuts them
/// to 90 or 95 percent when they come in.
fn knows(save: Save, class: Class, known: &[Skill]) -> Save {
    let mut skills = Vec::new();
    for skill in known {
        let place = usize::from(skill.number());
        skills.resize(skills.len().max(place + 1), (0, 0));
        skills[place].0 = 101;
    }
    Save {
        race: 1,
        class: 1 << class as i32,
        skills,
        ..save
    }
}

/// One for each command that lets out the spell of a thing, which has level 20.
fn magic_things() -> Vec<Object> {
    let thing = |number, position, kind: ItemKind, value| Object {
        type_flag: kind.number() as u8,
        value,
        name: format!("{kind:?}").to_lowercase().into_bytes(),
        ..item(number, position)
    };
    // The wand has five charges.
    let wand = [20, 5, 5, Skill::Strength.number().into()];
    let [potion, scroll] =
        [Skill::CureLight, Skill::Bless].map(|spell| [20, spell.number().into(), -1, -1]);
    vec![
        thing(1, HELD, ItemKind::Wand, wand),
        {
            let mut bottle = thing(2, -1, ItemKind::Potion, potion);
            bottle.value[2] = Skill::LocateObject.number().into();
            bottle.name.extend(b" green".repeat(50));
            bottle
        },
        thing(3, -1, ItemKind::Scroll, scroll),
    ]
}

const HELD: i16 = Slot::Held as i16;

/// Something to play on.
fn saxophone() -> Object {
    Object {
        vnum: 32_312,
        ..item(0, HELD)
    }
}

/// It is as large as the one that every newcomer has.
fn bag() -> Object {
    Object {
        vnum: 3_032,
        type_flag: 15,
        name: b"bag".to_vec(),
        value: [8, 0, 0, 0],
        ..item(4, -1)
    }
}

/// A large torch, as it was saved before there was a flag for the place of lights.
fn torch() -> Object {
    Object {
        vnum: 3882,
        type_flag: 1,
        wear_flags: 1 | 16_384,
        value: [0, 0, 24, 0],
        name: b"torch".to_vec(),
        ..item(5, -1)
    }
}

/// `APPLY_*` in structs.h, for a spell that goes off when a weapon strikes, and when somebody eats this.
const WEAPON_SPELL: i16 = 30;
const EAT_SPELL: i16 = 31;
/// The same, for flags of [`MoreAffectFlags`], and for all saving throws.
const MORE: u8 = 48;
const SAVING_THROWS: u8 = 25;

/// Whoever eats it can breathe under water.
fn berry(number: i16) -> Object {
    let mut berry = Object {
        name: b"berry".to_vec(),
        value: [1, 0, 0, 0],
        ..bread(number)
    };
    berry.affects[0] = (EAT_SPELL, Skill::WaterBreath.number().into());
    berry
}

fn bread(number: i16) -> Object {
    Object {
        vnum: 3_010,
        type_flag: 19,
        name: b"bread loaf".to_vec(),
        value: [8, 0, 0, 0],
        ..item(number, -1)
    }
}

/// It takes whoever eats it to the astral plane.
fn astral_berry(number: i16) -> Object {
    Object {
        vnum: 552,
        name: b"berry".to_vec(),
        ..bread(number)
    }
}

/// It has room for 16 units, and has so many of this liquid.
fn cup(number: i16, name: &str, has: i32, liquid: i32) -> Object {
    Object {
        vnum: 3_102,
        type_flag: 17,
        name: name.into(),
        value: [16, has, liquid, 0],
        ..item(number, -1)
    }
}

/// All subjects except `LOG_MPROG`. Each server describes faults in the older language in its own words.
const ALL_OF_THE_LOG: i32 = 0b11_1110;

/// Three mortals and a god who slept in these rooms for an hour. One has the key of the guards, and one
/// had more of everything than they can have.
fn people(rooms: [i32; 4]) -> [Save; 4] {
    let someone = |name, room| Save {
        in_room: room,
        ..in_room(GUARDS, name)
    };
    let [of_ann, of_bob, of_cid, of_god] = rooms;
    let mut ann = someone(ANN, of_ann);
    ann.objects = vec![key()];
    let mut bob = someone(BOB, of_bob);
    (bob.points.hit, bob.points.mana, bob.points.moves) = (9_000, 9_000, 9_000);
    let mut cid = someone(CID, of_cid);
    // Enough to live until each story ends.
    (cid.points.hit, cid.points.max_hit) = (9_000, 9_000);
    let god = Save {
        trust: 9,
        god_info: [1, -1],
        log_flags: ALL_OF_THE_LOG,
        ..someone(GOD, of_god)
    };
    [ann, bob, cid, god]
}

fn with(story: History, [ann, bob, cid, god]: [Save; 4]) -> History {
    story
        .player(ANN, ann, false)
        .player(BOB, bob, false)
        .player(CID, cid, false)
        .player(GOD, god, false)
}

/// Rooms where nobody can sleep: one that is gone from the world, and 0, which means none.
const GONE: i32 = 31_999;
const NONE: i32 = 0;

/// Every command that the server in Rust does, by two mortals and a god. A monster stands by that does
/// nothing.
fn commands(seed: u64) -> History {
    let dee = Save {
        trust: 9,
        ..in_room(GUARDS, DEE)
    };
    let [ann, bob, cid, god] = people([GUARDS, GUARDS, GONE, NONE]);
    let mut ann = knows(ann, Class::Cleric, &[Skill::Armor]);
    ann.points.gold = 2000;
    ann.objects = [
        magic_things(),
        ann.objects,
        vec![item(1, -1), item(2, -1), bag(), torch(), item(6, -1)],
    ]
    .concat();
    let mut bob = knows(bob, Class::Bard, &[Skill::Blur]);
    bob.objects = vec![
        Object {
            type_flag: ItemKind::SpellBook.number() as u8,
            name: b"grimoire".to_vec(),
            short: b"A worn book".to_vec(),
            wear_flags: 1,
            value: [0; 4],
            affects: [
                (51, Skill::Armor.number().into()),
                (51, 0),
                (12, Skill::Bless.number().into()),
                (51, -7),
                (51, Skill::Strength.number().into()),
            ],
            ..item(20, -1)
        },
        saxophone(),
        bread(1),
        bread(2),
        berry(5),
        cup(3, "water cup", 9, 0),
        cup(4, "jug", 0, 0),
        Object {
            type_flag: ItemKind::Note.number() as u8,
            name: b"parchment".to_vec(),
            short: b"a sheet of parchment".to_vec(),
            wear_flags: 1,
            ..item(31, -1)
        },
        Object {
            type_flag: ItemKind::Pen.number() as u8,
            name: b"quill".to_vec(),
            short: b"a quill".to_vec(),
            wear_flags: 1,
            ..item(32, -1)
        },
    ];
    bob.conditions = [0, 5, 5];
    // Even when a guild is there on disk, an ordinary start leaves every guild closed.
    let story = History::new("commands", seed, |label| {
        let world = city(label);
        let guild = "2\n2\nCOYOTE\nFrom the hills\n5\n0\n1\n7\n69\n";
        fs::write(world.lib().join("guilds.dat"), guild).unwrap();
        fs::write(world.lib().join("guilds.log"), "Somebody\n2\n5\n2\n69\n").unwrap();
        world
    });
    let mut story = with(story, [ann, bob, cid, god]).player(DEE, dee, false);
    // History::player normally puts their last visit an hour before this story.
    let saved = story.players.last_mut().unwrap().save.as_mut().unwrap();
    long_ago(saved);
    saved.hostname = b"inn.example".to_vec();
    let story = story
        .log_in(ANN)
        .log_in(BOB)
        .log_in(CID)
        .log_in(GOD)
        // Dee only looks at the menu.
        .connects(DEE, &[DEE, PASSWORD, "", "0"])
        .step(
            "what is there",
            &[
                (ANN, "look"),
                (ANN, "look dummy"),
                (ANN, "examine propbob"),
                (ANN, "exits"),
                (BOB, "scan"),
                (BOB, "farlook dummy"),
                (GOD, "where"),
                (GOD, "where dummy"),
            ],
            12,
        )
        .step(
            "what they are and have",
            &[
                (ANN, "inventory"),
                (ANN, "equipment"),
                (ANN, "gold"),
                (ANN, "score"),
                (ANN, "affects"),
                (BOB, "attribute"),
                (BOB, "points"),
                (BOB, "levels"),
                (BOB, "allspells"),
                (BOB, "q"),
                (CID, "allskills"),
                (CID, "q"),
                (GOD, "wizhelp"),
                (GOD, "name"),
            ],
            14,
        )
        .step(
            "they size each other up",
            &[
                (ANN, "consider propbob"),
                (ANN, "consider self"),
                (ANN, "consider nobody"),
                (ANN, "consider dummy"),
                (ANN, "pkill on"),
                (ANN, "pkill stat"),
                // Nobody is meant by what somebody types.
                (BOB, "emote waves at $N"),
                (BOB, ": bows"),
                (BOB, "score"),
            ],
            9,
        )
        .step(
            "the door",
            &[(ANN, "open door"), (ANN, "unlock door"), (ANN, "open door")],
            5,
        )
        .step(
            "bob is behind it",
            &[
                (BOB, "east"),
                (ANN, "farlook propbob"),
                (BOB, "run"),
                (BOB, "run about"),
                (BOB, "run up"),
            ],
            6,
        )
        .step(
            "they lock it",
            &[
                (BOB, "run west"),
                (ANN, "look"),
                (ANN, "close door"),
                (ANN, "lock door"),
            ],
            6,
        )
        .step(
            "ann lets things go",
            &[(ANN, "drop thing"), (ANN, "drop 10 coins")],
            4,
        )
        .step(
            "bob has them",
            &[(BOB, "take thing"), (BOB, "get coins"), (BOB, "drop thing")],
            5,
        )
        .step(
            "ann puts one away",
            &[
                (ANN, "get all"),
                (ANN, "put thing bag"),
                (ANN, "put thing bag"),
                (ANN, "get thing bag"),
            ],
            6,
        )
        .step(
            "ann has enough of them",
            &[
                (ANN, "donate bag"),
                (ANN, "donate bag"),
                (ANN, "junk thing"),
                (ANN, "junk thing"),
            ],
            6,
        )
        .step(
            "bob has a meal",
            &[
                (BOB, "eat berry"),
                (BOB, "taste bread"),
                (BOB, "eat bread"),
                (BOB, "eat bread"),
                (BOB, "eat bread"),
                (BOB, "sip water"),
                (BOB, "pour water jug"),
                (BOB, "drink jug"),
                (BOB, "drink jug"),
                (BOB, "drink cup"),
            ],
            12,
        )
        .step(
            "they talk",
            &[
                (ANN, "say hello all"),
                (ANN, "rpsay hello"),
                (ANN, "ask propbob why"),
                (ANN, "whisper propbob psst"),
                (ANN, "tell propbob where"),
                (BOB, "yawn"),
                (BOB, "smile propann"),
                (BOB, "insult propann"),
                (BOB, "pose"),
                (GOD, "write"),
            ],
            14,
        )
        .step("bob replies", &[(BOB, "reply here")], 3)
        .step(
            "the first line",
            &[
                (BOB, "look at parchment"),
                (BOB, "write on parchment with quill"),
                (BOB, "look at the rain"),
            ],
            5,
        )
        .step(
            "while writing",
            &[
                (ANN, "tell propbob keep dry"),
                (GOD, "force propbob look at parchment"),
                (GOD, "force propbob save"),
            ],
            4,
        )
        .step(
            "the last line",
            &[
                (BOB, "take shelter.@"),
                (BOB, "look at parchment"),
                (BOB, "write parchment quill"),
                (BOB, "save"),
                (GOD, "look at parchment"),
                (GOD, "read parchment"),
            ],
            6,
        )
        .step(
            "the channels",
            &[
                (ANN, "channels"),
                (ANN, "rumor hear me"),
                (ANN, "shout hear me"),
                (BOB, "deafen"),
                (ANN, "rumor they are deaf"),
                (BOB, "rumor I am not"),
                (BOB, "deafen"),
                (GOD, "qcontrol"),
                // Both listen before Ann's second rumor, whatever they had blocked.
                (CID, "rumor who"),
                (GOD, "rumor who"),
            ],
            10,
        )
        .step(
            "they are a group",
            &[
                (BOB, "follow propann"),
                (ANN, "group"),
                (ANN, "group propbob"),
                (ANN, "gtell now"),
                (ANN, "split 10"),
                // It obeys nobody. Nobody can charm yet.
                (ANN, "order dummy smile"),
                (ANN, "order followers smile"),
                (BOB, "group"),
            ],
            12,
        )
        .step("bob is lost", &[(ANN, "lose propbob")], 4)
        .step(
            "bob goes his own way",
            &[(BOB, "follow propann"), (BOB, "follow propbob")],
            5,
        )
        .step(
            "a god writes the news",
            &[
                (ANN, "fedit motd"),
                (BOB, "fsave"),
                (GOD, "fsave"),
                (GOD, "fedit news"),
                (GOD, "look out, it rains.@"),
                (GOD, "fedit report"),
                (GOD, "fsave"),
            ],
            7,
        )
        .step(
            "the files again",
            &[
                (GOD, "load file"),
                (GOD, "load file the news"),
                (GOD, "load file ac"),
                (GOD, "load file socials"),
                (GOD, "load file m"),
                (GOD, "load file i"),
                (GOD, "load file h"),
                (GOD, "load file helpt"),
                (GOD, "load file cred"),
                (GOD, "load file info"),
                (GOD, "load file me"),
                (GOD, "load file news"),
                (GOD, "load file p"),
                (GOD, "load file pos"),
                (GOD, "load file twstory"),
            ],
            18,
        )
        .step(
            "they read",
            &[
                (ANN, "help"),
                (ANN, ENOUGH),
                (ANN, "help   No Such topic here"),
                (ANN, "help look"),
                (ANN, ENOUGH),
                (ANN, "commands"),
                (ANN, ENOUGH),
                (ANN, "time"),
                (ANN, "weather"),
                (ANN, "terrain"),
                (BOB, "helptopics"),
                (BOB, ENOUGH),
                (BOB, "news"),
                (BOB, ENOUGH),
                (BOB, "motd"),
                (BOB, ENOUGH),
                (GOD, "imotd"),
                (GOD, ENOUGH),
            ],
            12,
        )
        .step(
            "they read on",
            &[
                (ANN, "info"),
                (ANN, ENOUGH),
                (ANN, "credits"),
                (ANN, ENOUGH),
                (BOB, "policy"),
                (BOB, ENOUGH),
                (BOB, "zonehelp"),
                (BOB, ENOUGH),
                (BOB, "twstory"),
                (BOB, ENOUGH),
            ],
            8,
        );
    let each = COMMANDS.iter();
    let story = each.fold(story, |story, (name, lines)| match *name {
        // Ann must finish drinking before her next two commands.
        "quaff" => story.step(name, lines, game::pulse::ROUND as usize),
        _ => told(story, name, lines),
    });
    story
        .step(
            "they stay or go",
            &[
                (ANN, "afk"),
                (ANN, "say back"),
                (BOB, "qui"),
                (BOB, "buy"),
                (BOB, "save"),
                (GOD, "quit"),
            ],
            8,
        )
        .step("time passes", &[], 320)
        .stop()
}

const BERSERK: &[&str] = &[
    "You go BERSERK!",
    "You try to go berserk but fail.",
    "You are already berserk!",
];
const STARES: &[&str] = &["You stare at "];
const THRUST: &[&str] = &[
    "You take a wild lunge",
    "You've botched the thrust, and run past your target!",
];

const SUGGESTION: &[&str] = &[
    " is persuaded.",
    " is not persuaded.",
    " does not like your attempt at persuasion!",
];

/// The same for the skills of a fight. Ann is a psionicist, Bob a warrior and bard, Cid a ranger, and Fay has learned
/// to hurt all around. Whoever names nobody does it to the one whom they fight.
const ATTACKS: &[Uses] = &[
    &[(BOB, "suggestion dummy say hello there", SUGGESTION)],
    &[
        (
            BOB,
            "berserk",
            &["That would be a waste since you are not fighting."],
        ),
        (ANN, "blast nobody", &["Nobody here"]),
        (CID, "befriend propbob", &["Sorry, that's not an animal."]),
        (CID, "thrust", &["What should this be done to?"]),
        (
            FAY,
            "warcry ALL",
            &["Your lungs are way too small for that kind of attack."],
        ),
    ],
    &[
        (BOB, "hit dummy", &[]),
        (ANN, "blast dummy", STARES),
        (CID, "thrust dummy", THRUST),
    ],
    &[
        (ANN, "combust", STARES),
        (BOB, "berserk", BERSERK),
        (CID, "thrust", THRUST),
    ],
    &[(ANN, "constrict", STARES), (BOB, "berserk", BERSERK)],
    // Fay needs a fight for her second cry even when the first is only a squeak.
    &[
        (ANN, "thought", STARES),
        (BOB, "berserk", BERSERK),
        (FAY, "hit dummy", &[]),
    ],
    &[
        (CID, "score", &[]),
        (BOB, "berserk", BERSERK),
        (FAY, "warcry dummy", WARCRY),
    ],
    &[(ANN, "drain dummy", DRAINS), (FAY, "warcry", WARCRY)],
    // Whoever sits in a fight can leave the game, and does not leave it berserk.
    &[
        (ANN, "thought propbob", STARES),
        (BOB, "look", &[]),
        (
            BOB,
            "quit",
            &["Goodbye, friend.. Come back soon!\n\rYou come to your senses."],
        ),
    ],
    // From here on everybody fights everybody.
    &[
        (CID, "flail", UNTRAINED),
        (FAY, "flail", &["tickle, tickle"]),
        (FAY, "wield sword", &[" and wield it."]),
    ],
    &[(FAY, "flail about", &["You stretch out your arms"])],
    &[(FAY, "brainstorm", &["You close your eyes and muster"])],
    &[(FAY, "explode", &["You are hurt from the effort"])],
    // Fay has four rounds to recover before the next fight.
    &[(
        FAY,
        "pulse",
        &[
            "You let off a rather large pulse",
            "You fail to create a pulse",
        ],
    )],
];

/// The paladin joins the fight only after Fay has used the skills that hurt everybody.
const FIRE_AURA: &[Uses] = &[&[
    (GUS, "aura fire", &["You create a fire aura"]),
    (ANN, "look", &["suddenly fades into existence."]),
]];

/// Harmful touch hurts even someone who saves. In the arena they come back.
const THE_DUEL: &[Uses] = &[&[
    (HAL, "use wand propida", &["You point "]),
    (IDA, "look", &["A man in black appears"]),
]];

/// A temple where the gods give back players up to level 100: `res_altar_rooms`.
const ALTAR: i32 = 1083;

/// Two priests bring back two players: one who is at the menu, and one who plays again. Both have died once
/// before, and what that took is in their saves. A death by a god takes nothing more, and leaves the corpse
/// of somebody above level 90 where it is.
fn returns_from_the_dead(seed: u64) -> History {
    let soul = |name| {
        let mut save = in_room(ALTAR, name);
        (save.level, save.max_level) = ([95; 16], [96; 16]);
        save.reserve = Some((Class::Cleric as u8, 96, 123_456_789));
        save.objects = vec![key()];
        save
    };
    let priest = |name| {
        let mut save = expert(ALTAR, name, Class::Cleric, &[Skill::Resurrection]);
        save.points.gold = 100_000;
        save
    };
    let god = Save {
        trust: 9,
        god_info: [1, -1],
        log_flags: 0,
        ..in_room(ALTAR, GOD)
    };
    let casts = |who, line| [(who, line); 6];
    History::new("returns", seed, city)
        .player(ANN, soul(ANN), false)
        .player(DEE, soul(DEE), false)
        .player(BOB, priest(BOB), false)
        .player(CID, priest(CID), false)
        .player(GOD, god, false)
        .log_in(ANN)
        .log_in(DEE)
        .log_in(BOB)
        .log_in(CID)
        .log_in(GOD)
        .step(
            "a god kills them",
            &[
                (GOD, "snoop propann"),
                (GOD, "kill propann"),
                (GOD, "snoop"),
                (GOD, "kill propdee"),
                (GOD, "look"),
                (GOD, "events p pc"),
            ],
            9,
        )
        .step("dee plays again", &[(DEE, "1"), (DEE, "look")], 9)
        // The altar can also be the room where Dee reappears. Start somewhere else
        // so the words of somebody who stayed there tell us whether the spell moved her.
        .step("away from the altar", &[(GOD, "teleport propdee 3110")], 9)
        .step("before the bell", &[(GOD, "say before the bell")], 4)
        // After it they lie there without any mana, so the others of these lines do nothing.
        .step(
            "one is away",
            &casts(BOB, "cast 'resurrection' propann"),
            200,
        )
        .step("one plays", &casts(CID, "cast 'resurrection' propdee"), 200)
        .step("after the bell", &[(GOD, "say after the bell")], 4)
        .step(
            "they are back",
            &[(ANN, "1"), (ANN, "score"), (DEE, "look"), (DEE, "score")],
            9,
        )
        .step(
            "what is left",
            &[(GOD, "look"), (BOB, "score"), (GOD, "events p pc")],
            9,
        )
        .stop()
}

/// They have a class and know these skills of it as well as anybody can, and they do not tire soon.
fn expert(room: i32, name: &str, class: Class, known: &[Skill]) -> Save {
    let mut save = knows(in_room(room, name), class, known);
    (save.level, save.max_level) = ([60; 16], [60; 16]);
    (save.points.hit, save.points.mana, save.points.moves) = (9_000, 9_000, 9_000);
    save
}

/// Each entry is a step, with the name of its first line.
fn use_all(story: History, all: &[Uses]) -> History {
    let names: BTreeSet<_> = all.iter().map(|uses| uses[0].1).collect();
    assert!(
        names.len() == all.len(),
        "two steps begin with the same line"
    );
    all.iter().fold(story, |story, uses| {
        let lines: Vec<_> = uses.iter().map(|(who, line, _)| (*who, *line)).collect();
        story.step(lines[0].1, &lines, 27)
    })
}

const WARCRY: &[&str] = &[
    "with your cry of holy fury!",
    "isn't affected at all by your warcry!",
    "emerges from your throat as a tiny squeak.",
];
const DRAINS: &[&str] = &["You drain precious mana", "You try to drain mana"];
const HANDS: &[&str] = &[
    "You lay hands on ",
    "You never did get your First Aid Merit Badge",
];
const BASHES: &[&str] = &["You bash ", "avoids your bash"];
const TRIPS: &[&str] = &["You trip ", "avoids your foot"];
const UNTRAINED: &[&str] = &["You lack the training to do it."];
const DISARMS: &[&str] = &["You try to disarm", "You send "];
const MONK_KICKS: &[&str] = &["You attempt to kick ", "a swift kick to the face!"];
const DOORBASHES: &[&str] = &["and it bursts open!", "with no effect"];
const KICKS: &[&str] = &["You kick ", "You fail your kick."];
const READY: &[&str] = &["You are now ready to group attack", FAILS];
const AMBUSHES: &[&str] = &["You rush out to ambush ", FAILS];
const FAILS: &str = "You try to execute an ambush, but fail utterly.";

/// The same for what throws somebody down. Dee is a warrior, Eve a monk, and both have a sword. Whoever fails
/// may sit there themselves then, and is not asked for anything more.
const THROWS: &[Uses] = &[
    &[(DEE, "push propann east", &["You throw yourself against "])],
    &[
        (EVE, "gattack", READY),
        (EVE, "disarm dummy", UNTRAINED),
        (ANN, "look", &["Old Tower General Store"]),
        (DEE, "bash nobody", &["Nobody here"]),
        (DEE, "trip dummy", UNTRAINED),
        (DEE, "bash", &["What should this be done to?"]),
        (DEE, "mkick dummy", UNTRAINED),
        (FAY, "doorbash nobody", &["I see no nobody here."]),
        (FAY, "close hatch", &["Ok."]),
        (DEE, "doorbash hatch", UNTRAINED),
    ],
    &[
        (FAY, "doorbash hatch", DOORBASHES),
        (EVE, "gattack dummy", AMBUSHES),
    ],
    &[
        (CID, "bash dummy", BASHES),
        (EVE, "mkick nobody", &["Nobody here by that name."]),
        (EVE, "kick dummy", KICKS),
        (DEE, "kick dummy", KICKS),
    ],
    &[
        (EVE, "mkick self", &["It would be very unwise"]),
        (EVE, "mkick all dummy", MONK_KICKS),
        (DEE, "disarm propeve", DISARMS),
    ],
    &[(EVE, "trip propdee", TRIPS)],
    &[
        (EVE, "look", &[]),
        (DEE, "look", &[]),
        (CID, "look", &[]),
        (FAY, "look", &[]),
    ],
];

const NOBODY_HERE: &[&str] = &["Nobody here"];
const EGO: &[&str] = &["You demoralize ", "You try to whip "];
const AWES: &[&str] = &["You subdue ", "You try to subdue "];
const GOUGES: &[&str] = &["You gouge ", "You tried to gouge ", "have any eyes"];
const STUNS: &[&str] = &["You stun ", "You fail to stun "];
const BINDS: &[&str] = &["You pounce on ", "You try to bind ", "You release "];
const CONTRACTS: &[&str] = &["You contract...", "You need to be binding"];
const FEINTS: &[&str] = &["You try to make a feinting", "You make a feinting"];
const FURIES: &[&str] = &["You enter the state of fury"];
const PUNCHES: &[&str] = &["What a ", "You tried to punch "];

/// The same for what holds somebody, or takes from them what they fight with. Cid is a shifter, Bob a thief
/// with a dagger, Dee a ranger with the shield of a paladin and Eve a monk without a weapon.
const HOLDS: &[Uses] = &[
    &[
        (CID, "contract", &["You need to be binding"]),
        (ANN, "awe dummy", &["You must be fighting someone!"]),
        (BOB, "gouge nobody", NOBODY_HERE),
        (DEE, "stun nobody", NOBODY_HERE),
        // Nobody gets away through it.
        (EVE, "close hatch", &["Ok."]),
        (EVE, "pinch nobody", NOBODY_HERE),
    ],
    &[
        (BOB, "feint nobody", NOBODY_HERE),
        (DEE, "spunch nobody", NOBODY_HERE),
        (EVE, "fury nobody", NOBODY_HERE),
    ],
    &[
        (CID, "bind dummy", BINDS),
        (ANN, "ego dummy", EGO),
        (BOB, "gouge dummy", GOUGES),
    ],
    &[
        (DEE, "stun dummy", STUNS),
        (EVE, "pinch dummy", STUNS),
        // Whoever is thrown off sits there. Whoever holds somebody lets go of them by the same word.
        (CID, "stand", &[]),
        (CID, "contract", CONTRACTS),
        (ANN, "awe", AWES),
    ],
    &[(BOB, "feint dummy", FEINTS)],
    &[(DEE, "spunch dummy", PUNCHES), (EVE, "fury dummy", FURIES)],
    &[(CID, "bind propeve", BINDS), (DEE, "look", &[])],
    &[
        (EVE, "flee", &[]),
        (CID, "stand", &[]),
        (CID, "contract", CONTRACTS),
    ],
    &[(BOB, "gouge propann", GOUGES)],
    &[(ANN, "look", &[]), (CID, "bind propeve", BINDS)],
    &[(DEE, "stun propbob", STUNS), (EVE, "look", &[])],
    &[(CID, "stand", &[]), (BOB, "look", &[])],
];

const SHOTS: &[&str] = &["You fire ", "You try to fire but clumsily drop "];
const FLIGHTS: &[&str] = &["You throw ", "You try to throw "];

/// The same for what flies. Bob is a ranger with a bow and Eve a monk with a dagger, and in the park beside
/// them, where Ann is, a monster lasts.
const AFAR: &[Uses] = &[
    &[
        (BOB, "fire", &["Fire at whom?"]),
        (EVE, "throw dagger", &["Throw what at whom?"]),
        (CID, "throw dagger dummy", UNTRAINED),
        (
            EVE,
            "notch arrow",
            &["You must wield the projectile weapon"],
        ),
    ],
    &[
        (BOB, "fire dummy", &[" is not loaded."]),
        (
            EVE,
            "throw sword dummy",
            &["You can't throw what you don't have."],
        ),
        (CID, "fire dummy", UNTRAINED),
    ],
    &[(BOB, "notch arrow", &["You load "]), (EVE, "look", &[])],
    // Both at once, before it charges.
    &[
        (BOB, "fire dummy east", SHOTS),
        (EVE, "throw dagger dummy", FLIGHTS),
    ],
    &[
        (BOB, "notch 2.arrow", &["You don't seem to have that."]),
        (ANN, "look", &[]),
        (BOB, "look", &[]),
    ],
];

/// A city in which players may strike each other in the cafe, which has a hatch.
fn city_with_an_arena(label: &str) -> World {
    let world = city_of_fights(label);
    edit(&world, "tinyworld.mob", HUNTER, |monster| {
        monster.replace("2 20 20 20 1d4+0", "50 20 -30 30000 1d1+0")
    });
    edit(&world, "tinyworld.wld", CAFE, |room| {
        assert!(room.contains("\n134 8 0\n"), "{room}");
        let room = room.replace("\n134 8 0\n", &format!("\n134 {} 0\n", 8 | 1 << 15));
        let rest = room.strip_suffix("S\n").expect("a room ends with S");
        format!("{rest}D1\n~\nhatch~\n1 -1 {GROCER}\nS\n")
    });
    world
}

fn dagger() -> Object {
    Object {
        type_flag: ItemKind::Weapon.number() as u8,
        value: [0, 1, 6, 8],
        name: b"dagger".to_vec(),
        ..item(7, Slot::Wielded as i16)
    }
}

/// Three who throw down a monster that lasts, and each other. Another one takes a door.
fn throws(seed: u64) -> History {
    let sword = || Object {
        type_flag: ItemKind::Weapon.number() as u8,
        value: [0, 1, 6, 3],
        name: b"sword".to_vec(),
        ..item(7, Slot::Wielded as i16)
    };
    let mut dee = expert(
        CAFE,
        DEE,
        Class::Warrior,
        &[Skill::Bash, Skill::Disarm, Skill::Kick, Skill::Push],
    );
    dee.objects = vec![sword()];
    // Even the largest roll sends Ann through the open hatch.
    dee.abilities[0] = 18;
    let mut ann = expert(CAFE, ANN, Class::Warrior, &[]);
    ann.weight = 20;
    let mut eve = expert(
        CAFE,
        EVE,
        Class::Monk,
        &[
            Skill::Kick,
            Skill::MonkKick,
            Skill::Trip,
            Skill::GroupAttack,
        ],
    );
    eve.objects = vec![sword()];
    let cid = expert(CAFE, CID, Class::Warrior, &[Skill::Bash]);
    let fay = expert(CAFE, FAY, Class::Warrior, &[Skill::DoorBash]);
    let story = History::new("throws", seed, city_with_an_arena)
        .player(ANN, ann, false)
        .player(FAY, fay, false)
        .player(CID, cid, false)
        .player(DEE, dee, false)
        .player(EVE, eve, false)
        .log_in(ANN)
        .log_in(FAY)
        .log_in(CID)
        .log_in(DEE)
        .log_in(EVE);
    use_all(story, THROWS).step("time passes", &[], 150).stop()
}

/// Two who shoot and throw at a monster in the next room, which comes to them for it.
fn afar(seed: u64) -> History {
    let thing = |vnum, position, kind: ItemKind, value, name: &str| Object {
        vnum,
        type_flag: kind.number() as u8,
        value,
        name: name.into(),
        ..item(7, position)
    };
    let mut bob = expert(ROAD, BOB, Class::Ranger, &[Skill::Archery]);
    let bow = Slot::Wielded as i16;
    bob.objects = vec![
        thing(55, bow, ItemKind::FireWeapon, [10, 2, 3, 1], "bow"),
        thing(57, -1, ItemKind::Missile, [25, 3, 3, 1], "arrow"),
    ];
    let mut eve = expert(ROAD, EVE, Class::Monk, &[Skill::Throw]);
    eve.objects = vec![Object {
        wear_flags: WearFlags::TAKE.with(WearFlags::THROW).0,
        ..thing(58, -1, ItemKind::Missile, [0, 3, 3, 1], "dagger")
    }];
    let story = History::new("afar", seed, |label| city_with(label, &["M 0 545 2 3112"]))
        .player(ANN, in_room(PARK, ANN), false)
        .player(BOB, bob, false)
        .player(CID, in_room(ROAD, CID), false)
        .player(EVE, eve, false)
        .log_in(ANN)
        .log_in(BOB)
        .log_in(CID)
        .log_in(EVE);
    use_all(story, AFAR).step("time passes", &[], 150).stop()
}

/// Five who hold, blind, stun, shame and confuse a monster that lasts, and then each other.
fn holds(seed: u64) -> History {
    let mut ann = expert(CAFE, ANN, Class::Psionicist, &[Skill::Awe, Skill::Ego]);
    let mut bob = expert(CAFE, BOB, Class::Thief, &[Skill::Feint, Skill::Gouge]);
    // Nobody learns to awe below level 80, or to gouge below level 70.
    for one in [&mut ann, &mut bob] {
        (one.level, one.max_level) = ([85; 16], [85; 16]);
    }
    bob.objects = vec![dagger()];
    let cid = [Skill::Bind, Skill::Contract];
    let mut dee = expert(CAFE, DEE, Class::Ranger, &[Skill::Stun, Skill::ShieldPunch]);
    dee.class |= 1 << Class::Paladin as i32;
    dee.objects = vec![Object {
        type_flag: ItemKind::Armor.number() as u8,
        weight: 7,
        name: b"shield".to_vec(),
        ..item(8, Slot::Shield as i16)
    }];
    let story = History::new("holds", seed, city_with_an_arena)
        .player(ANN, ann, false)
        .player(BOB, bob, false)
        .player(CID, expert(CAFE, CID, Class::Shifter, &cid), false)
        .player(DEE, dee, false)
        .player(
            EVE,
            expert(CAFE, EVE, Class::Monk, &[Skill::Fury, Skill::Pinch]),
            false,
        )
        .log_in(ANN)
        .log_in(BOB)
        .log_in(CID)
        .log_in(DEE)
        .log_in(EVE);
    use_all(story, HOLDS).step("time passes", &[], 150).stop()
}

const SAVES_WORSE: u8 = 24;

fn blessing_for(location: u8, modifier: i32) -> Affect {
    Affect {
        kind: Skill::Bless.number() as i16,
        duration: 100,
        modifier,
        location,
        bitvector: 0,
    }
}

/// Four who fight a monster that lasts, in an arena, where they may strike each other. Two things do not
/// hang on what is drawn: Ann always throws down whom she wants to, and Bob never saves himself.
fn attacks(seed: u64) -> History {
    const THROWS_BETTER: u8 = 75;
    let ann = [
        Skill::Blast,
        Skill::Combustion,
        Skill::Constrict,
        Skill::DrainMana,
        Skill::ThoughtThrow,
    ];
    let mut ann = expert(CAFE, ANN, Class::Psionicist, &ann);
    // The log of what whoever is read has is only written if somebody has something.
    ann.objects = vec![key()];
    ann.affects = vec![blessing_for(THROWS_BETTER, 20)];
    let mut bob = expert(
        CAFE,
        BOB,
        Class::Warrior,
        &[Skill::Berserk, Skill::Suggestion],
    );
    bob.class |= 1 << Class::Bard as i32;
    bob.objects = vec![saxophone()];
    bob.affects = vec![blessing_for(SAVES_WORSE, 50)];
    let cid = expert(CAFE, CID, Class::Ranger, &[Skill::Befriend, Skill::Thrust]);
    let around = [
        Skill::Brainstorm,
        Skill::Explode,
        Skill::Flail,
        Skill::WarCry,
        Skill::Pulse,
    ];
    let mut fay = expert(CAFE, FAY, Class::Warrior, &around);
    // Nobody whirls around below level 75.
    (fay.level, fay.max_level) = ([80; 16], [80; 16]);
    for class in [Class::Paladin, Class::Psionicist, Class::Shifter] {
        fay.class |= 1 << class as i32;
    }
    fay.objects = vec![Object {
        type_flag: ItemKind::Weapon.number() as u8,
        value: [0, 1, 6, 3],
        name: b"sword".to_vec(),
        ..item(7, -1)
    }];
    let mut gus = expert(CAFE, GUS, Class::Paladin, &[Skill::Aura]);
    gus.affects = vec![Affect {
        kind: Skill::Invisibility.number() as i16,
        duration: 100,
        modifier: 0,
        location: 0,
        bitvector: AffectFlags::INVISIBLE.0 as i32,
    }];
    let mut hal = expert(CAFE, HAL, Class::Cleric, &[]);
    hal.objects = vec![Object {
        type_flag: ItemKind::Wand.number() as u8,
        value: [120, 1, 1, Skill::HarmfulTouch.number().into()],
        name: b"wand".to_vec(),
        ..item(1, HELD)
    }];
    let mut ida = knows(in_room(CAFE, IDA), Class::Warrior, &[]);
    (ida.points.hit, ida.points.max_hit) = (1, 1);
    let story = History::new("attacks", seed, city_with_an_arena)
        .player(HAL, hal, false)
        .player(IDA, ida, false)
        .player(ANN, ann, false)
        .player(BOB, bob, false)
        .player(CID, cid, false)
        .player(FAY, fay, false)
        .player(GUS, gus, false)
        .log_in(ANN)
        .log_in(BOB)
        .log_in(CID)
        .log_in(FAY);
    let story = use_all(story, ATTACKS)
        .step("time passes", &[], 150)
        .log_in(GUS);
    let story = use_all(story, FIRE_AURA).log_in(HAL).log_in(IDA);
    use_all(story, THE_DUEL).stop()
}

/// Five who use all skills that the server in Rust can do, and stay for four hours of the game.
fn skills(seed: u64) -> History {
    let someone = |name, class, known: &[Skill]| expert(GUARDS, name, class, known);
    let ann = [
        Skill::Adrenalize,
        Skill::Appraise,
        Skill::Cannibalize,
        Skill::GreaterGate,
        Skill::LesserGate,
        Skill::GreatSight,
        Skill::Hypnosis,
        Skill::IllusionaryShroud,
        Skill::Levitate,
        Skill::Meditate,
        Skill::PhantasmalKiller,
        Skill::Probe,
        Skill::Scry,
        Skill::SpellShield,
        Skill::Tolerance,
        Skill::Vanish,
    ];
    let bob = [
        Skill::Backstab,
        Skill::Circle,
        Skill::Divert,
        Skill::Hide,
        Skill::Palm,
        Skill::Search,
        Skill::Sneak,
        Skill::Steal,
    ];
    let eve = [
        Skill::Aura,
        Skill::Brew,
        Skill::ChargeElements,
        Skill::HeroicRescue,
        Skill::Blessing,
        Skill::LayHands,
        Skill::Probe,
        Skill::Rescue,
        Skill::Taunt,
    ];
    let cid = [
        Skill::ChameleonSkin,
        Skill::Cocoon,
        Skill::Form,
        Skill::Gills,
        Skill::Limb,
        Skill::Melt,
        Skill::Plate,
        Skill::Ration,
        Skill::Sample,
        Skill::Shift,
        Skill::Tan,
        Skill::Track,
        Skill::Wings,
    ];
    // The log of what whoever is read has is only written if somebody has something.
    let mut psionicist = someone(ANN, Class::Psionicist, &ann);
    psionicist.objects = vec![key()];
    let mut shifter = someone(CID, Class::Shifter, &cid);
    // Only a ranger carves and tans.
    shifter.class |= 1 << Class::Ranger as i32;
    let corpse = Object {
        vnum: 9490,
        type_flag: ItemKind::Container as u8,
        value: [200, 0, 1, 0],
        weight: 200,
        name: b"corpse frost giant".to_vec(),
        short: b"The corpse of a frost giant".to_vec(),
        ..item(2, -1)
    };
    shifter.objects = vec![sample(0, "a goblin", 55), sample(1, "a wolf", 60), corpse];
    let mut thief = someone(BOB, Class::Thief, &bob);
    // Nobody diverts a fight below level 73.
    (thief.level, thief.max_level) = ([80; 16], [80; 16]);
    thief.objects = vec![dagger()];
    // No single class has all of what she does.
    let mut fighter = someone(EVE, Class::Warrior, &eve);
    for class in [Class::Paladin, Class::Monk, Class::Druid, Class::Psionicist] {
        fighter.class |= 1 << class as i32;
    }
    fighter.objects = vec![Object {
        vnum: 8718,
        name: b"reagent".to_vec(),
        ..item(0, -1)
    }];
    // Nobody else heals by their hands.
    fighter.alignment = 1_000;
    // Upstairs lies the stage of the magician, where a teleport leads to the trapdoor.
    let city_with_a_stage = |label: &str| {
        let world = city(label);
        edit(&world, "tinyworld.wld", GUARDS, |room| {
            with_ways(room, "4", &[('4', 33)])
        });
        world
    };
    let story = History::new("skills", seed, city_with_a_stage)
        .player(ANN, psionicist, false)
        .player(BOB, thief, false)
        .player(CID, shifter, false)
        .player(
            DEE,
            someone(DEE, Class::Mage, &[Skill::PolymorphSelf]),
            false,
        )
        .player(EVE, fighter, false)
        .log_in(ANN)
        .log_in(BOB)
        .log_in(CID)
        .log_in(DEE)
        .log_in(EVE);
    use_all(story, SKILLS)
        .step("time passes", &[], 1_300)
        .stop()
}

/// The command for each, and what somebody types to come there from any other position that they chose.
const POSTURES: [(Posture, &str); 5] = [
    (Posture::Stand, "stand"),
    (Posture::Sit, "sit"),
    (Posture::Rest, "rest"),
    (Posture::Sleep, "sleep"),
    (Posture::Wake, "wake"),
];

/// What a god does for players: levels, experience, health, things that are lent, and a second life. Ann has a
/// few levels and cursed things, Bob the highest level of mortals and a spell on his strength, Hal one level
/// less, Cid is nearly dead, Dee may create things, and Eve is a wolf. Fay is a god whom nobody trusts with
/// levels.
fn favors(seed: u64) -> History {
    const STRENGTH: u8 = 1;
    const NODROP: i32 = 1 << 7;
    let god = |name, trust| Save {
        trust,
        god_info: [1, -1],
        log_flags: 0,
        ..in_room(GUARDS, name)
    };
    let of = |name, class: Class, level, highest| {
        let mut save = knows(in_room(GUARDS, name), class, &[]);
        (save.level, save.max_level) = ([0; 16], [0; 16]);
        (save.level[class as usize], save.max_level[class as usize]) = (level, highest);
        save
    };
    let cursed = |number, position| Object {
        extra_flags: NODROP,
        ..item(number, position)
    };
    let stronger = |modifier| Affect {
        kind: Skill::Strength.number() as i16,
        duration: 100,
        modifier,
        location: STRENGTH,
        bitvector: 0,
    };
    // Three levels were lost by dying, and bring nothing for the second time.
    let mut ann = of(ANN, Class::Mage, 5, 8);
    ann.points.exp = 1_000;
    ann.objects = vec![cursed(1, HELD), item(2, -1), cursed(3, -1)];
    let mut bob = of(BOB, Class::Warrior, 125, 125);
    (bob.points.hit, bob.points.max_hit) = (1_005, 1_234);
    (bob.points.mana, bob.points.max_mana, bob.practices) = (77, 33, 9);
    (bob.affects, bob.objects) = (vec![stronger(2)], vec![item(4, HELD)]);
    let mut cid = of(CID, Class::Thief, 9, 9);
    (cid.points.hit, cid.points.max_hit) = (1, 90);
    (cid.points.mana, cid.points.moves, cid.conditions) = (0, 0, [7, 1, 2]);
    let mut dee = god(DEE, 3);
    (dee.affects, dee.points.hit) = (vec![stronger(-3)], 1);
    let mut eve = knows(in_room(GUARDS, EVE), Class::Mage, &[Skill::PolymorphSelf]);
    (eve.level, eve.max_level) = ([60; 16], [60; 16]);
    (eve.points.mana, eve.points.max_mana) = (9_000, 9_000);
    let shape = &[(EVE, "cast 'polymorph self' wolf"); 3];
    let hal = of(HAL, Class::Cleric, 124, 124);
    let everybody = [ANN, BOB, CID, DEE, EVE, HAL, FAY, GOD];
    let saves = [ann, bob, cid, dee, eve, hal, god(FAY, 7), god(GOD, 10)];
    let story = History::new("favors", seed, city);
    let story = (everybody.into_iter().zip(saves))
        .fold(story, |story, (name, save)| story.player(name, save, false));
    let story = everybody.into_iter().fold(story, History::log_in);
    let steps: &[(&str, Lines)] = &[
        ("eve is a wolf", shape),
        (
            "experience",
            &[
                (GOD, "exp"),
                (GOD, "exp help"),
                (GOD, "exp propann"),
                (GOD, "exp amount"),
                (GOD, "exp nobody 5"),
                (GOD, "exp dummy 5"),
                (GOD, "exp propann some"),
                (GOD, "exp propann 100001"),
                (GOD, "exp propann 5000"),
                (GOD, "exp propann -3000"),
                (GOD, "exp propann -99999999"),
                (GOD, "exp wolf 500"),
                (FAY, "exp auth 5"),
                (GOD, "exp auth -5"),
                (GOD, "exp auth 200000000"),
                (GOD, "exp propcid 149000000"),
                (GOD, "exp propcid 149000000"),
                (GOD, "exp propcid -100000000"),
                (GOD, "exp auth 100000"),
                (GOD, "exp amount"),
                (ANN, "score"),
                (CID, "score"),
            ],
        ),
        (
            "levels",
            &[
                (GOD, "advance"),
                (GOD, "advance nobody m 5"),
                (GOD, "advance dummy m 5"),
                (GOD, "advance wolf m 61"),
                (GOD, "advance propann"),
                (GOD, "advance propann x 6"),
                (GOD, "advance propann warrior 6"),
                (GOD, "advance propann mage"),
                (GOD, "advance propann mage more"),
                (GOD, "advance propann mage 5"),
                (GOD, "advance propann mage 256"),
                (FAY, "advance propann mage 11"),
                (GOD, "advance propann mage 11"),
                (GOD, "advance the propcid in thief 10 levels"),
                (GOD, "advance propdee cleric 23"),
            ],
        ),
        (
            "what they are now",
            &[(ANN, "score"), (ANN, "attribute"), (ANN, "save")],
        ),
        (
            "health",
            &[
                (GOD, "restore"),
                (GOD, "restore nobody"),
                (GOD, "restore the propcid"),
                (GOD, "restore propcid"),
                (GOD, "restore dummy"),
                (GOD, "restore wolf"),
                (GOD, "restore propdee"),
                (GOD, "reroll"),
                (GOD, "reroll nobody"),
                (GOD, "reroll dummy"),
                (GOD, "reroll propann"),
            ],
        ),
        (
            "how they are now",
            &[
                (CID, "score"),
                (CID, "save"),
                (DEE, "score"),
                (DEE, "attribute"),
                (DEE, "save"),
            ],
        ),
        (
            "curses",
            &[
                (ANN, "drop 2.thing"),
                (GOD, "absolve"),
                (GOD, "absolve nobody"),
                (GOD, "absolve propann"),
                (GOD, "absolve propann"),
                (ANN, "remove thing"),
                (ANN, "drop thing"),
                (ANN, "drop thing"),
                (ANN, "drop thing"),
            ],
        ),
        (
            "nobody begins again",
            &[
                (GOD, "reincarnate"),
                (FAY, "reincarnate propbob thief"),
                (GOD, "reincarnate nobody thief"),
                (GOD, "reincarnate dummy thief"),
                (GOD, "reincarnate wolf thief"),
                (GOD, "reincarnate propdee thief"),
                (GOD, "reincarnate propbob"),
                (GOD, "reincarnate propbob nothing"),
                (GOD, "reincarnate propbob warrior"),
                (GOD, "reincarnate prophal thief"),
                (HAL, "score"),
                (HAL, "save"),
                (BOB, "score"),
                (BOB, "save"),
            ],
        ),
        (
            "bob begins again",
            &[
                (GOD, "reincarnate propbob t"),
                (GOD, "reincarnate propbob mage"),
                (BOB, "score"),
                (BOB, "attribute"),
                (BOB, "inventory"),
                (BOB, "save"),
            ],
        ),
        (
            "things",
            &[
                (GOD, "reimb"),
                (GOD, "reimb nobody"),
                (GOD, "reimb dummy"),
                (GOD, "reimb wolf"),
                (GOD, "reimb propdee"),
                (GOD, "reimb propbob"),
                (GOD, "reimb propann"),
                (GOD, "reimb prophal"),
                (BOB, "inventory"),
                (HAL, "inventory"),
            ],
        ),
    ];
    let story = (steps.iter()).fold(story, |story, (name, lines)| told(story, name, lines));
    story.step("time passes", &[], 150).stop()
}

/// One order before the hour, one outdoors, one indoors, and one who has just lost
/// the connection. The two servers must agree on every draw as well as what they read.
fn an_eruption(seed: u64) -> History {
    let young = |name, room| Save {
        level: [15; 16],
        max_level: [15; 16],
        ..in_room(room, name)
    };
    let god = Save {
        trust: 10,
        god_info: [1, -1],
        log_flags: 0,
        ..in_room(PARK, GOD)
    };
    History::new("an eruption", seed, empty_world)
        .player(ANN, young(ANN, PARK), false)
        .player(BOB, young(BOB, BANK), false)
        .player(CID, young(CID, PARK), false)
        .player(GOD, god, false)
        .log_in(ANN)
        .log_in(BOB)
        .log_in(CID)
        .log_in(GOD)
        .hangs_up(CID, 3)
        .step("the order", &[(GOD, "@set disaster 2")], 3)
        .step("two in the morning", &[], usize::from(PULSES_IN_AN_HOUR))
        .stop()
}

/// A god sets what there is to set, for everybody and for one. Ann wears a thing that makes her quicker, stronger
/// and warm, and has a spell on her strength. Bob wears nothing. Eve is a wolf. Cid is nearly dead. Fay is a god
/// who makes nobody one, and Dee one of the highest. Gus begs at the fountain, before a night of chaos and in it.
/// Hal lets a storm loose in the park, where Ida is, before a god makes it deadly, meanwhile and after that. In the
/// end they all leave and come back.
fn by_hand(seed: u64) -> History {
    const STRENGTH: i16 = 1;
    const DEXTERITY: i16 = 2;
    const GIVES: i16 = 29;
    let god = |name, trust| Save {
        trust,
        god_info: [1, -1],
        log_flags: 0,
        ..in_room(GUARDS, name)
    };
    let fighter = |name| {
        let mut save = knows(in_room(GUARDS, name), Class::Warrior, &[]);
        (save.level, save.max_level) = ([0; 16], [0; 16]);
        (save.level[2], save.max_level[2]) = (20, 20);
        (save.points.hit, save.points.max_hit) = (200, 200);
        save.abilities = [16, 0, 12, 12, 14, 13, 11];
        save
    };
    let mut ann = fighter(ANN);
    let fire = AffectFlags::FIRESHIELD.0 as i32;
    let mut ring = item(1, HELD);
    (ring.affects[0], ring.affects[1]) = ((DEXTERITY, 2), (STRENGTH, 1));
    ring.affects[2] = (GIVES, fire);
    ann.objects = vec![ring];
    ann.affects = vec![Affect {
        kind: Skill::Strength.number() as i16,
        duration: 100,
        modifier: 2,
        location: STRENGTH as u8,
        bitvector: 0,
    }];
    let mut cid = fighter(CID);
    cid.points.hit = 1;
    let mage = |name, room, spell| {
        let mut save = knows(in_room(room, name), Class::Mage, &[spell]);
        (save.level, save.max_level) = ([60; 16], [60; 16]);
        (save.points.mana, save.points.max_mana) = (9_000, 9_000);
        save
    };
    let eve = mage(EVE, GUARDS, Skill::PolymorphSelf);
    let hal = mage(HAL, PARK, Skill::IceStorm);
    let shape = &[(EVE, "cast 'polymorph self' wolf"); 3];
    // The god reads what the world says about each storm as Hal casts it.
    const ICE: (&str, &str) = (HAL, "cast 'ice storm'");
    let storm = &[(GOD, "world"), ICE, ICE, ICE];
    let mut ida = fighter(IDA);
    ida.in_room = PARK;
    (ida.points.hit, ida.points.max_hit) = (9_000, 9_000);
    let mut gus = in_room(FOUNTAIN, GUS);
    (gus.level, gus.points.exp) = ([1; 16], 0);
    let everybody = [ANN, BOB, CID, DEE, EVE, FAY, GOD, GUS, HAL, IDA];
    let saves = [
        ann,
        fighter(BOB),
        cid,
        god(DEE, 10),
        eve,
        god(FAY, 9),
        god(GOD, 10),
        gus,
        hal,
        ida,
    ];
    let story = History::new("by-hand", seed, city);
    let story = (everybody.into_iter().zip(saves))
        .fold(story, |story, (name, save)| story.player(name, save, false));
    let story = everybody.into_iter().fold(story, History::log_in);
    let steps: &[(&str, Lines)] = &[
        ("eve is a wolf", shape),
        (
            "for everybody",
            &[
                (GOD, "@set chaos x"),
                (GOD, "@set chaos 1"),
                (GOD, "@set chaos 0"),
                (GOD, "@set pkill 1"),
                (GOD, "@set pkill 2"),
                (GOD, "@set pkill 0"),
                (GOD, "@set fountlev 12"),
                (GOD, "@set fountgold 500"),
                (GOD, "@set group"),
                (GOD, "@set group 1"),
                (GOD, "@set group 2"),
                (GOD, "@set areafx 3"),
                (GOD, "@set areafx 2"),
                (GOD, "@set areafx 1"),
                (GOD, "@set casino -1"),
                (GOD, "@set casino 5"),
            ],
        ),
        (
            "before the night",
            &[(GUS, "beg"), (GUS, "score"), (GUS, "beg")],
        ),
        ("a night of chaos", &[(GOD, "@set chaos 1")]),
        (
            "gus begs in the night",
            &[
                (GUS, "beg"),
                (GUS, "inventory"),
                (GUS, "save"),
                (GOD, "world"),
            ],
        ),
        ("the night is over", &[(GOD, "@set chaos 0")]),
        ("a storm that spares", storm),
        ("the gods make storms deadly", &[(GOD, "@set areafx 2")]),
        ("a deadly storm", storm),
        ("and as they were", &[(GOD, "@set areafx 1")]),
        ("another that spares", storm),
        // The bank is peaceful. With the ban lifted the spell looks for somebody and finds nobody.
        (
            "peace in the bank",
            &[(GOD, "goto 2638"), (GOD, "cast 'fireball' nobody")],
        ),
        (
            "peace is lifted",
            &[
                (GOD, "@set peaceful propgod 0"),
                (GOD, "cast 'fireball' nobody"),
            ],
        ),
        (
            "peace is back",
            &[
                (GOD, "@set peaceful propgod 1"),
                (GOD, "cast 'fireball' nobody"),
                (GOD, "goto 3110"),
            ],
        ),
        (
            "what is to come",
            &[
                (GOD, "@set disaster 6"),
                (GOD, "@set disaster 1"),
                (GOD, "@set disaster 2"),
                (GOD, "@set disaster 3"),
                (GOD, "@set disaster 4"),
                (GOD, "@set disaster 5"),
                (GOD, "@set disaster 0"),
                (GOD, "@set pirate 1"),
                (GOD, "@set pirate 2"),
                (GOD, "@set pirate 3"),
                (GOD, "@set pirate 0"),
            ],
        ),
        (
            "guilds of a monster and a shape",
            &[
                // Read the whole report, including the lines below the first page.
                (GOD, "more"),
                (GOD, "@set glevel dummy 3"),
                (GOD, "@set gnumber dummy 5"),
                (GOD, "@set gflags dummy 6"),
                (GOD, "stat dummy"),
                (GOD, "@set glevel wolf 4"),
                (GOD, "@set gnumber wolf 7"),
                (GOD, "stat wolf"),
                (GOD, "stat grocer"),
                (GOD, "more"),
            ],
        ),
        (
            "numbers of ann",
            &[
                (GOD, "@set seeinvis propann 9"),
                (GOD, "@set glevel propann 3"),
                (GOD, "@set guild propann 5"),
                (GOD, "@set gflags propann 6"),
                (GOD, "@set timer propann -3"),
                (GOD, "@set alignment propann -2000"),
                (GOD, "@set experience propann 123456"),
                (GOD, "@set sex propann 0"),
                (GOD, "@set tohit propann 7"),
                (GOD, "@set todam propann 8"),
                (GOD, "@set armorclass propann -33"),
                (GOD, "@set bank propann 77"),
                (GOD, "@set gold propann 66"),
                (GOD, "@set gold propann 55"),
                (GOD, "@set practice propann 12"),
                (GOD, "@set age propann 6000"),
                (GOD, "@set age propann 10"),
                (GOD, "@set age propann -4"),
                (GOD, "@set int propann 21"),
                (GOD, "@set wis propann 20"),
                (GOD, "@set dex propann 19"),
                (GOD, "@set con propann 17"),
                (GOD, "@set chr propann 9"),
                (GOD, "@set mana propann 321"),
                (GOD, "@set maxmove propann 432"),
                (GOD, "@set move propann 210"),
                (GOD, "@set bhdice propann 4"),
                (GOD, "@set bhsize propann 5"),
                (GOD, "@set thirst propann 3"),
                (GOD, "@set hunger propann 2"),
                (GOD, "@set drunk propann 1"),
                (GOD, "@set home propann 3005"),
                (GOD, "@set class propann 6"),
                (ANN, "score"),
                (ANN, "attribute"),
                (ANN, "save"),
            ],
        ),
        (
            "strength",
            &[
                (GOD, "@set stradd propann 50"),
                (GOD, "@set str propann 18"),
                (GOD, "@set stradd propann 50"),
                (GOD, "@set stradd propbob 50"),
                (GOD, "@set str propbob 18+101"),
                (GOD, "@set str propbob 18+60"),
                (GOD, "@set str propcid 17+60"),
                (GOD, "@set str propcid +5"),
                (GOD, "@set str dummy 18+5"),
            ],
        ),
        (
            "the ring is off",
            &[
                (ANN, "attribute"),
                (ANN, "remove thing"),
                (ANN, "attribute"),
                (BOB, "attribute"),
                (CID, "attribute"),
            ],
        ),
        (
            "races",
            &[
                (GOD, "@set race propann 60"),
                (GOD, "@set race propann 24"),
                (GOD, "@set race propann 55"),
                (GOD, "@set race propbob 55"),
                (DEE, "look"),
                (ANN, "hold thing"),
                (GOD, "@set race propann 58"),
                (GOD, "@set race propbob 58"),
                (GOD, "@set race propgod 24"),
                (GOD, "@set race dummy 55"),
                (GOD, "@set race wolf 55"),
                (DEE, "look"),
                (ANN, "remove thing"),
                (DEE, "look"),
            ],
        ),
        (
            "laid low",
            &[
                (GOD, "@set hitpts propcid 50000"),
                (GOD, "restore propcid"),
                (GOD, "player score propcid"),
                (GOD, "@set hitpts propcid -11"),
                // Each blow by the dummy does one point. No blow against it does any until it gets up.
                (GOD, "@set todam dummy -100"),
                (GOD, "@set hitpts dummy -11"),
                (GOD, "consider dummy"),
            ],
        ),
        (
            "down without dying",
            &[
                (CID, "score"),
                (CID, "stand"),
                (DEE, "look"),
                (BOB, "hit dummy"),
            ],
        ),
        ("restored from there", &[(GOD, "restore propcid")]),
        ("cid is back up", &[(CID, "score")]),
        (
            "hit points",
            &[
                (GOD, "@set hitpts propcid -50"),
                (GOD, "@set hitpts propcid 50000"),
                (GOD, "@set mhitpts propcid 5000"),
                (GOD, "@set hitpts propcid 4000"),
                (GOD, "@set hitpts dummy 12"),
                (GOD, "consider dummy"),
                (GOD, "@set todam dummy 0"),
                (GOD, "@set hitpts wolf 13"),
                (GOD, "@set mhitpts wolf 50"),
                (CID, "score"),
                (EVE, "score"),
                (DEE, "look"),
            ],
        ),
        (
            "levels",
            &[
                (GOD, "@set level propbob 30"),
                (GOD, "@set level propbob 30 nothing"),
                (GOD, "@set level propbob 256 warrior"),
                (GOD, "@set level propbob 30 warrior"),
                (GOD, "@set level propbob 4 thief"),
                (GOD, "@set level propcid 11 all"),
                (GOD, "@set level dummy 5 mage"),
                (GOD, "@set level wolf 5 mage"),
                (FAY, "@set level propgod 1 mage"),
                (GOD, "@set level propgod 200 mage"),
                (BOB, "score"),
                (CID, "score"),
            ],
        ),
        // A warrior sees the extra percent. The mage gets no warrior class when she returns.
        (
            "a wolf becomes a warrior",
            &[(GOD, "@set str wolf 18+60"), (GOD, "@set class wolf 4")],
        ),
        ("a warrior wolf", &[(EVE, "attribute")]),
        (
            "who may what",
            &[
                (GOD, "@set nowiz propdee"),
                (GOD, "@set nowiz propdee off"),
                (GOD, "@set nowiz dummy"),
                (GOD, "@set deny dummy"),
                (GOD, "@set deny wolf"),
                (GOD, "@set deny propcid"),
                (GOD, "@set deny propcid"),
                (GOD, "@set brujah propcid"),
                (GOD, "@set brujah propcid"),
                (GOD, "@set summon propcid"),
                (GOD, "@set showdam propcid"),
                (GOD, "@set notrack propcid"),
                (GOD, "@set notrack dummy"),
                (GOD, "@set delete dummy delete"),
                (GOD, "@set delete propcid"),
                (GOD, "@set delete propcid delete"),
                (GOD, "@set delete propcid protect"),
                (GOD, "@set delete propcid delete"),
                (GOD, "@set delete propcid protect"),
                (GOD, "@set delete propcid housed"),
                (GOD, "@set delete propcid housed"),
                (GOD, "@set delete propcid delete"),
                (GOD, "@set delete propcid delete"),
            ],
        ),
        (
            "cid is a god",
            &[
                (FAY, "@set trust propcid 5"),
                (GOD, "@set trust propcid 11"),
                (GOD, "@set trust dummy 5"),
                (GOD, "@set trust wolf 5"),
                (GOD, "@set trust propcid 5"),
                (GOD, "wizset"),
                (GOD, "wizset help"),
                (GOD, "wizset commands"),
                (GOD, "wizset all"),
                (GOD, "wizset off"),
                (GOD, "wizset stat"),
                (GOD, "wizset all nobody"),
                (GOD, "wizset all dummy"),
                (GOD, "wizset all wolf"),
                (GOD, "wizset stat propcid"),
                (GOD, "wizset freeze propcid"),
                (GOD, "wizset stat propcid"),
                (GOD, "wizset nothing propcid"),
                (GOD, "wizset position"),
                (GOD, "wizset position propcid"),
                (GOD, "wizset position propcid nothing"),
                (GOD, "wizset position propcid builder"),
                (GOD, "wizset position propcid damned"),
                (GOD, "wizset position propcid builder"),
                (GOD, "wizcomm propcid"),
                (GOD, "wizset al propcid"),
            ],
        ),
        // Commands from two different players in one step run side by side.
        (
            "cid has the commands",
            &[
                (CID, "wizset all propcid"),
                (CID, "freeze propbob"),
                (CID, "freeze propbob"),
            ],
        ),
        ("cid loses the commands", &[(GOD, "wizset off propcid")]),
        (
            "cid tries again",
            &[(CID, "freeze propann"), (FAY, "snoop propcid")],
        ),
        (
            "others begin as gods",
            &[
                (FAY, "snoop"),
                (GOD, "wizset init"),
                (GOD, "wizset init propbob"),
                (GOD, "wizset init propbob nothing"),
                (GOD, "wizset init propbob questor"),
                (GOD, "wizcomm propbob"),
                (GOD, "wizset init propcid project"),
                (GOD, "wizcomm propcid"),
            ],
        ),
        (
            "they see their new rank",
            &[
                (FAY, "snoop"),
                (BOB, "attribute"),
                (CID, "save"),
                (EVE, "return"),
                (EVE, "score"),
                (EVE, "save"),
            ],
        ),
    ];
    let story = steps.iter().fold(story, |story, (name, lines)| {
        if lines.contains(&ICE) {
            // All three casts must finish before the god changes the rules for the room.
            let wait = usize::from(Skill::IceStorm.terms().wait);
            story.step(name, lines, 3 * wait + 3)
        } else {
            told(story, name, lines)
        }
    });
    let who = [ANN, BOB, CID, EVE, GUS];
    let quits = who.map(|who| (who, "quit"));
    let story = who
        .into_iter()
        .fold(story.step("they leave", &quits, 5), |story, who| {
            story.hangs_up(who, 1).log_in(who)
        });
    let asks = who.map(|who| (who, "attribute"));
    let story = story.step("they are as they were", &asks, 5);
    story.step("time passes", &[], 150).stop()
}

/// Each command about a position from each position that it can be typed in. One does it on their feet and
/// in the saddle, one in a fight, and one is kept asleep by a spell. One looks on, and one is blind. A god
/// does it in monsters that float: the position in their file, 10, means nothing.
fn positions(seed: u64) -> History {
    fn world(label: &str) -> World {
        const BEARDOG: i32 = 9518;
        const SMALL_HORSE: i32 = 3012;
        let comes = format!("M 0 {BEARDOG} 3 {GUARDS}");
        let horse = format!("M 0 {SMALL_HORSE} 1 {GUARDS}");
        let world = city_with(label, &[&comes, &comes, &comes, &horse]);
        edit(&world, "tinyworld.mob", BEARDOG, |monster| {
            toughen(monster).replace("dummy~", "beardog~")
        });
        world
    }
    let mut god = Save {
        trust: 10,
        god_info: [1, -1],
        log_flags: 0,
        ..in_room(GUARDS, GOD)
    };
    god.flags |= PlayerFlags::CONTINUOUS.0 as i32;
    let someone = |name, class, known: &[Skill]| {
        let mut save = knows(in_room(GUARDS, name), class, known);
        (save.level, save.max_level) = ([60; 16], [60; 16]);
        (save.points.hit, save.points.mana, save.points.moves) = (9_000, 9_000, 9_000);
        save.points.max_hit = 9_000;
        save
    };
    let under = |save, spell: Skill, flag: AffectFlags| Save {
        affects: vec![Affect {
            kind: spell.number() as i16,
            duration: 100,
            modifier: 0,
            location: 0,
            bitvector: flag.0 as i32,
        }],
        ..save
    };
    // A psionicist who is a ranger as well.
    let mut ann = someone(
        ANN,
        Class::Ranger,
        &[Skill::Meditate, Skill::Mount, Skill::Ride],
    );
    ann.class |= 1 << Class::Psionicist as i32;
    ann.objects = vec![key()];
    let cid = someone(CID, Class::Thief, &[]);
    let dee = someone(DEE, Class::Warrior, &[]);
    let fay = someone(FAY, Class::Thief, &[]);
    let story = History::new("positions", seed, world)
        .player(ANN, ann, false)
        .player(BOB, someone(BOB, Class::Thief, &[]), false)
        .player(CID, under(cid, Skill::Blindness, AffectFlags::BLIND), false)
        .player(DEE, dee, false)
        .player(FAY, under(fay, Skill::Sleep, AffectFlags::SLEEP), false)
        .player(GOD, god, false)
        .log_in(ANN)
        .log_in(BOB)
        .log_in(CID)
        .log_in(DEE)
        .log_in(FAY);
    let from_each = |story: History, (_, first): (Posture, &str)| {
        let lines =
            POSTURES.map(|(_, then)| ["wake", "stand", first, then].map(|does| (ANN, does)));
        story.step(first, lines.as_flattened(), 24)
    };
    let in_a_fight = POSTURES.map(|(_, does)| (DEE, does));
    let in_the_saddle = POSTURES.map(|(_, does)| (ANN, does));
    // It can fail, and nothing comes of it for whoever does it already.
    let meditates = |story: History, name, first: Lines| {
        story.step(name, &[first, &[(ANN, "meditate"); 3]].concat(), 80)
    };
    let story = POSTURES
        .into_iter()
        .fold(story, from_each)
        .step(
            "they wake each other",
            &[
                (BOB, "wake nobody"),
                (BOB, "wake me"),
                (BOB, "wake propann"),
                (BOB, "wake dummy"),
                (ANN, "wake"),
                (ANN, "stand"),
                (ANN, "sleep"),
                (ANN, "wake propbob"),
            ],
            6,
        )
        .step("ann is woken", &[(BOB, "wake propann"), (ANN, "stand")], 4)
        .step(
            "a spell keeps fay asleep",
            &[
                (FAY, "wake"),
                (FAY, "sleep"),
                (FAY, "wake"),
                (BOB, "wake propfay"),
                (FAY, "stand"),
            ],
            6,
        );
    let story = meditates(story, "ann meditates", &[]);
    let story = meditates(
        story,
        "ann ends it",
        &[(BOB, "look"), (ANN, "sit"), (ANN, "stand")],
    );
    let story = story
        .step("and at once", &[(ANN, "stand")], 2)
        .step("dee fights", &[(DEE, "hit dummy")], 15)
        .step("in a fight", &in_a_fight, 60)
        .step("ann rides", &[(ANN, "cast 'mount'"), (BOB, "look")], 27)
        .step("in the saddle", &in_the_saddle, 7);
    let story = meditates(story, "ann meditates in the saddle", &[]);
    // Back in the saddle, and on their feet without 0356.
    let up = [(BOB, "look"), (ANN, "stand"), (ANN, "sit"), (BOB, "look")];
    let story = meditates(story.step("up", &up, 4), "ann sleeps there", &[]);
    story
        .step(
            "and wakes",
            &[
                (ANN, "sleep"),
                (BOB, "look"),
                (BOB, "wake propann"),
                (ANN, "stand"),
                (ANN, "rest"),
            ],
            8,
        )
        .step(
            "another mount",
            &[
                (ANN, "mount small"),
                (ANN, "dismount"),
                (ANN, "dismount"),
                (ANN, "mount small"),
                (BOB, "mount"),
                (BOB, "ride propcid"),
                (BOB, "ride small"),
                (ANN, "dismount"),
                (BOB, "ride small"),
                (ANN, "look"),
            ],
            15,
        )
        .log_in(GOD)
        .step(
            "one floats",
            &[
                (GOD, "switch beardog"),
                (GOD, "wake"),
                (GOD, "stand"),
                (GOD, "sit"),
                (GOD, "sit"),
                (GOD, "stand"),
                (GOD, "wimpy 31"),
                (GOD, "score"),
                (GOD, "return"),
                (GOD, "stat beardog"),
            ],
            13,
        )
        .step(
            "another one floats",
            &[
                (GOD, "switch 2.beardog"),
                (GOD, "rest"),
                (GOD, "sit"),
                (GOD, "stand"),
                (GOD, "return"),
            ],
            7,
        )
        .step(
            "and the last one",
            &[
                (GOD, "switch 3.beardog"),
                (GOD, "sleep"),
                (GOD, "wake"),
                (GOD, "stand"),
                (GOD, "return"),
            ],
            7,
        )
        .step(
            "three follow ann",
            &[
                (ANN, "stand"),
                (ANN, "unlock door"),
                (ANN, "open door"),
                (GOD, "switch beardog"),
                (GOD, "follow propann"),
                (GOD, "return"),
                (GOD, "switch 2.beardog"),
                (GOD, "follow propann"),
                (GOD, "return"),
                (GOD, "switch 3.beardog"),
                (GOD, "follow propann"),
            ],
            14,
        )
        .step("ann leads them east", &[(ANN, "east")], 4)
        .step("the third is on its own", &[(GOD, "return")], 3)
        .stop()
}

/// Whoever is in a pool or in a cocoon can do little, and others see what that is. A cocoon heals. Each skill
/// is used twice, as it may fail once.
fn in_other_bodies(seed: u64) -> History {
    let mut shifter = knows(
        in_room(GUARDS, CID),
        Class::Shifter,
        &[Skill::Cocoon, Skill::Melt],
    );
    (shifter.level, shifter.max_level) = ([60; 16], [60; 16]);
    (shifter.points.hit, shifter.points.mana) = (50, 900);
    shifter.points.gold = 4_600;
    let token = Object {
        name: b"token".to_vec(),
        description: b"A copper token lies here.".to_vec(),
        ..item(1, -1)
    };
    shifter.objects = vec![key(), token];
    // Put the store in a zone of its own that sleeps until the player takes a shape.
    fn asleep(label: &str) -> World {
        let world = city(label);
        let zones = world.lib().join("tinyworld.zon");
        // A leader and follower appear where the shifter just left.
        let reset = format!("M 0 {DUMMY} 2 {GUARDS}\nC 1 {DUMMY} 3 0");
        let mut files = format!("#0\nStore~\n3 99 0\n{reset}\nS\n").into_bytes();
        files.extend(fs::read(&zones).unwrap());
        fs::write(zones, files).unwrap();
        world
    }
    let mut ann = in_room(GUARDS, ANN);
    ann.points.gold = 9_999;
    let mut bob = in_room(GUARDS, BOB);
    bob.abilities = [9, 0, 10, 11, 12, 13, 14];
    bob.points.gold = 240_000;
    let [_, _, _, mut god] = people([GUARDS; 4]);
    // A reading and the expert's repair of the five-coin cap.
    god.points.gold = 10_010;
    god.objects = vec![Object {
        vnum: 3076,
        type_flag: ItemKind::Armor as u8,
        value: [0, 1, 0, 0],
        name: b"cap leather".to_vec(),
        short: b"a leather cap".to_vec(),
        ..item(0, -1)
    }];
    History::new("bodies", seed, asleep)
        .player(CID, shifter, true)
        .player(BOB, bob, false)
        .player(ANN, ann, false)
        .player(GOD, god, false)
        .log_in(CID)
        .log_in(BOB)
        .step("a threshold", &[(CID, "wimpy 40"), (CID, "score")], 9)
        .step("melt", &[(CID, "melt"), (CID, "melt")], 60)
        .step(
            "in a pool",
            &[
                (CID, "say I am wet"),
                (CID, "look"),
                (CID, "score"),
                (CID, "attribute"),
                (CID, "save"),
                (BOB, "look propcid"),
                (BOB, "examine propbob"),
                (BOB, "look"),
            ],
            20,
        )
        .step("out of it", &[(CID, "return")], 5)
        .step("cocoon", &[(CID, "cocoon"), (CID, "cocoon")], 60)
        .step(
            "in a cocoon",
            &[
                (CID, "look"),
                (CID, "north"),
                (CID, "score"),
                (CID, "attribute"),
                (BOB, "examine propcid"),
                (BOB, "look"),
            ],
            100,
        )
        // The cocoon refuses wimpy. They can still ask for their score.
        .step(
            "out again",
            &[
                (CID, "wimpy 30"),
                (CID, "score"),
                (CID, "wimpy"),
                (CID, "return"),
                (CID, "score"),
                (CID, "wimpy"),
                (CID, "score"),
            ],
            60,
        )
        .log_in(ANN)
        .log_in(GOD)
        .step("the reader", &[(GOD, "load m 16105")], 4)
        .step("one coin short", &[(ANN, "buy a reading"), (GOD, "buy")], 4)
        .step("the readings", &[(BOB, "buy my palm"); 24], 28)
        .step("all spent", &[(BOB, "buy"), (BOB, "save")], 5)
        .step("the mender", &[(GOD, "load m 3071")], 4)
        .step("repair", &[(GOD, "give cap super"), (GOD, "save")], 5)
        .step("as new", &[(GOD, "give cap super")], 4)
        .step("no store", &[(GOD, "purge room 3"), (GOD, "goto 0")], 5)
        .step("another pool", &[(CID, "melt"), (CID, "melt")], 60)
        .step("the body waits", &[(GOD, "look room")], 3)
        .step("solid again", &[(CID, "return")], 4)
        .step("the body has left", &[(GOD, "look room")], 3)
        .stop()
}

/// The bounds of every other number are known, or nothing would compare them.
fn names_its_bounds(there: &Record) {
    let drawn = there.observed.iter().filter_map(|(_, seen)| match seen {
        Ok(Value::Draws(drawn)) => Some(drawn),
        _ => None,
    });
    let (bounded, bare): (Vec<_>, Vec<_>) = drawn.flatten().partition(|one| one.between.is_some());
    assert!(!bounded.is_empty(), "no number has bounds");
    let places: BTreeSet<_> = bare.iter().map(|one| one.place.function.as_str()).collect();
    let new: Vec<_> = places.iter().filter(|it| !BARE.contains(it)).collect();
    assert!(new.is_empty(), "nobody knows between what {new:?} draws");
}

/// A name is found by whole words alone, so nobody is found by half of one.
fn names_nobody_by_half(history: &History) {
    let is_half = |word: &str| {
        let mut names = history.players.iter().map(|player| &player.name);
        names.any(|name| name.strip_prefix("prop") == Some(word))
    };
    let by_half: Vec<_> = history
        .commands()
        .filter(|line| line.split(' ').any(is_half))
        .collect();
    assert_eq!(by_half, [""; 0], "{}: names a player by half", history.name);
}

/// Each of the `lines` that names one of the `players` and does not find them, and what comes of it. The
/// server in C++ says itself in its `log` whom it finds: `interpose/asked.cc`.
fn finds_nobody<'a>(
    players: &[&str],
    lines: impl Iterator<Item = &'a str>,
    log: &'a str,
) -> BTreeMap<&'a str, &'static str> {
    // Some commands look for all that stands behind them, with the space before it.
    let is_player = |word: &str| players.contains(&word.trim_start());
    let mut wrong = BTreeMap::new();
    let mut found: BTreeMap<&str, usize> = BTreeMap::new();
    let (mut line, mut is_found) = ("", false);
    for said in log.lines() {
        if let Some(typed) = said.strip_prefix(TYPES) {
            (line, is_found) = (typed, false);
        } else if said.strip_prefix(FINDS_NOBODY).is_some_and(is_player) {
            wrong.insert(line, "they are not there");
        } else if said.strip_prefix(FINDS).is_some_and(is_player) && !is_found {
            is_found = true;
            *found.entry(line).or_default() += 1;
        }
    }
    for line in lines.filter(|line| line.split(' ').any(is_player)) {
        match found.get_mut(line) {
            Some(left) if *left > 0 => *left -= 1,
            _ => {
                wrong.entry(line).or_insert("nobody looks for them");
            }
        }
    }
    wrong
}

/// Whoever is named by a line is found in the server in C++, but for [`NOBODY_THERE`].
fn finds_whom_it_names(history: &History, there: &Record) {
    // Only the extra versions deliberately miss the people and things of a story.
    if let Some(first) = history.first_name_trial() {
        let mut typed = there
            .log
            .lines()
            .filter_map(|line| line.strip_prefix(TYPES));
        assert!(typed.any(|line| line == first), "never typed {first}");
        return;
    }
    let players = history.players.iter().map(|player| player.name.as_str());
    let players: Vec<_> = players.collect();
    let lines = history.commands();
    let by_itself = |line: &str| FIND_BY_THEMSELVES.iter().any(|one| line.starts_with(one));
    let lines = lines.filter(|line| !by_itself(line));
    let mut wrong = finds_nobody(&players, lines, &there.log);
    let name = history.name;
    let of_it = NOBODY_THERE.iter().filter(|(story, _)| *story == name);
    let not_needed: Vec<_> = of_it
        .filter(|(_, line)| wrong.remove(line).is_none())
        .collect();
    assert!(
        wrong.is_empty() && not_needed.is_empty(),
        "{name}: name a player, and do not find them: {wrong:#?}. If that is what a line is for, it is in \
         NOBODY_THERE. In there, and find them: {not_needed:?}"
    );
}

/// Nobody is there for the first name, nobody listens to the second line, and it is typed twice. Whoever
/// is not found after a line is over was named by none.
#[test]
fn a_name_that_finds_nobody_is_refused() {
    let (types, finds, nobody) = (TYPES, FINDS, FINDS_NOBODY);
    let log = format!(
        "{finds}propbob\n{types}tell propdee hello\n{nobody}propdee\n{types}hit propbob\nIn your dreams\n\
         {types}hit propbob\n{finds}propbob\n{finds}propbob\n{types}look propann\n{finds}propann\n\
         {types}\n{nobody}propann\n\
         {types}look dummy\n{nobody}dummy\n{types}say propbob"
    );
    let lines = [
        "tell propdee hello",
        "hit propbob",
        "hit propbob",
        "look propann",
        "look dummy",
    ];
    let wrong = finds_nobody(&["propann", "propbob", "propdee"], lines.into_iter(), &log);
    let expected = [
        ("tell propdee hello", "they are not there"),
        ("hit propbob", "nobody looks for them"),
        ("", "they are not there"),
    ];
    assert_eq!(wrong, BTreeMap::from(expected));
}

/// What is known of the server in Rust after a story in which nothing differs.
#[derive(Default)]
struct Told {
    /// In all tellings together.
    seen: Seen,
    /// One per seed used in this comparison.
    tellings: Vec<Telling>,
}

struct Telling {
    seed: u64,
    paired: BTreeSet<String>,
    log: String,
    /// What somebody read in the steps of a name.
    read: BTreeMap<(String, String), String>,
    /// All messages for each client that asked for them, in order.
    panels: BTreeMap<String, Vec<String>>,
    /// In which step a number between these bounds was drawn.
    drawn: BTreeSet<(String, (i32, i32))>,
}

/// Spellings seen in both games with each seed of at least one history.
#[derive(Default)]
struct Paired(BTreeSet<String>);

fn paired<'a>(all: impl IntoIterator<Item = &'a Told>) -> Paired {
    let mut same = Paired::default();
    for story in all {
        let first = &story.tellings.first().expect("at least one telling").paired;
        let always = |word: &&String| story.tellings.iter().all(|one| one.paired.contains(*word));
        same.0.extend(first.iter().filter(always).cloned());
    }
    same
}

impl Paired {
    fn shows_paired_commands(&self, test: &str) {
        conformance::inventory::check_commands(test, &self.0);
        // --show-output reports registered names only, never player input.
        let words: Vec<_> = self.0.iter().collect();
        println!("paired\t{test}\t{words:?}");
    }
}

impl Telling {
    fn is_read(&self, text: &str) -> bool {
        self.read.values().any(|all| all.contains(text))
    }
}

/// What a story is there for has to come in each telling. What came with one seed alone came by its dice, and
/// goes with the next change in front of it.
impl Told {
    fn are_read(&self, texts: &[&str]) {
        self.has_each(texts, "are never read", Telling::is_read);
    }

    fn are_logged(&self, texts: &[&str]) {
        self.has_each(texts, "are never in the log", |one, text| {
            one.log.contains(text)
        });
    }

    /// Who reads in which step what more depends on than that both servers say the same, and who does not.
    fn are_read_in(&self, reads: &[(&str, &str, &str)], reads_not: &[(&str, &str, &str)]) {
        let mut wrong = Vec::new();
        for one in &self.tellings {
            for (all, is_wanted) in [(reads, true), (reads_not, false)] {
                for (step, who, text) in all {
                    let read = &one.read[&(step.to_string(), who.to_string())];
                    if read.contains(text) != is_wanted {
                        wrong.push((one.seed, step, who, is_wanted, text, read));
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    fn has_each(&self, texts: &[&str], or: &str, has: impl Fn(&Telling, &str) -> bool) {
        let mut never = Vec::new();
        for one in &self.tellings {
            let missing = texts.iter().filter(|text| !has(one, text));
            let before = never.len();
            never.extend(missing.map(|text| (one.seed, *text)));
            if never.len() > before {
                println!("With seed {} they read {:#?}", one.seed, one.read);
                println!("Its log: {}", one.log);
            }
        }
        assert!(never.is_empty(), "{never:?} {or}");
    }
}

/// Check the exact input of this telling, even when a test runs only the second seed.
fn known_words(history: &History) {
    let aliases: BTreeSet<_> = history
        .commands()
        .filter_map(|line| line.strip_prefix("alias ")?.split(' ').next())
        .collect();
    let unknown: Vec<_> = history
        .commands()
        // These three lines in the flag rooms belong to the shipped programs.
        .filter(|line| {
            history.name != ORDERS || !matches!(*line, "settask 1 defend" | "tasks" | "reset state")
        })
        // A bare return turns the page. It has no command word.
        .filter(|line| !line.is_empty())
        .map(|line| line.split(' ').next().unwrap_or_default())
        // A number is for the menu, and `!` is the last line again.
        .filter(|word| word.parse::<u32>().is_err() && *word != "!")
        .filter(|word| Command::find(word.as_bytes()).is_none())
        .filter(|word| !ONLY_FOR_A_PROGRAM.contains(word) && !aliases.contains(word))
        .collect();
    assert!(
        unknown.is_empty(),
        "{} {}: {unknown:?} are no commands",
        history.name,
        history.seed
    );
}

/// Tells it to both servers, and says what differs and nobody knows of.
fn tell(history: &History) -> (Seen, Telling) {
    known_words(history);
    names_nobody_by_half(history);
    let [(there, old_page), (here, new_page)] = std::thread::scope(|scope| {
        let there = scope.spawn(|| browser::record(history, &Side::of(REFERENCE)));
        let here = browser::record(history, &Side::of(Build::Port));
        [there.join().expect("the server in C++ failed"), here]
    });
    // A copy read for the lists has never stood in the room of its last save.
    assert!(
        !there.log.contains("was not in people list of his room"),
        "{}: the server tried to remove somebody who was never there",
        history.name
    );
    let new = findings(&there, &here);
    if let Some(first) = new.first().map(|one| one.at()) {
        if let Some((pulse, typed)) = history.typed_before(first) {
            println!("In pulse {pulse} {typed}.");
        }
        let in_the_same = new.iter().filter(|one| one.at().pulse == first.pulse);
        for finding in in_the_same.take(12) {
            println!("{finding}");
        }
        for (side, record) in [("C++", &there), ("Rust", &here)] {
            let file = record.world.root.join("record");
            fs::write(&file, record.dump()).unwrap();
            println!("{side}: {}", file.display());
        }
    }
    let (name, seed) = (history.name, history.seed);
    assert!(new.is_empty(), "{name} {seed}: {} differences", new.len());
    browser::check(name, &old_page, &new_page);
    if name == "sounds" {
        for record in [&there, &here] {
            let (_, result) = record
                .observed
                .iter()
                .find(|(at, _)| {
                    at.step_name == "the last sound"
                        && at.who == CID
                        && at.field == conformance::compare::SAVE
                })
                .expect("Cid's save after the meteor");
            assert!(matches!(result, Ok(Value::Said(word)) if word == "deleted"));
        }
    }
    if name == "an earlier time" {
        for record in [&there, &here] {
            let time = record.world.lib().join("time");
            assert_eq!(fs::read(time).unwrap(), b"the old clock\n");
        }
    }
    if name == "world" {
        // Count loadable rooms once per number. A line beginning with # can be
        // part of an exit description.
        let rooms = crate::world::load(&there.world.lib())
            .definitions
            .rooms
            .len();
        let step = history
            .steps
            .iter()
            .position(|s| s.name == "world")
            .unwrap();
        for record in [&there, &here] {
            let text = record.text_of(GOD, step);
            assert!(text.contains(&format!("Total number of rooms in world: {rooms}\n")));
            assert!(text.contains("Total number of monsters in game: 1\n"));
            assert!(text.contains("Total number of registered players: 2\n"));
            assert_eq!(text.matches("(UTC)").count(), 2);
        }
    }
    if name == "sounds" {
        for side in [&there, &here] {
            let made = side.observed.iter().filter_map(|(at, seen)| match seen {
                Ok(Value::Draws(draws)) if at.step_name == "the bell answers" => Some(draws),
                _ => None,
            });
            let asked = |bounds| {
                made.clone()
                    .flatten()
                    .filter(|d| d.between == Some(bounds))
                    .count()
            };
            assert_eq!(asked((0, SOUNDING[1].2)), 2, "edit and count");
            assert_eq!(asked((0, 199)), 0, "no turn");
        }
    }
    if name == "messages" {
        for side in [&there, &here] {
            // The file still has the thing in hand. Only then does
            // the wolf take it into its pack.
            let hands = side.observed.iter().filter_map(|(at, result)| {
                if at.who != EVE || at.step_name != "the wolf saves" {
                    return None;
                }
                let Ok(Value::Save(save)) = result else {
                    return None;
                };
                let gift = save.objects.iter().find(|item| item.short == b"thing 42")?;
                Some(gift.position)
            });
            assert_eq!(hands.collect::<Vec<_>>(), [HELD]);
        }
    }
    if name == "auction" {
        for record in [&there, &here] {
            rounds(
                record,
                &["something old", "only for the strong", "nobody wants it"],
                &["going once", "going twice", "Item Kept by Auction Inc."],
            );
        }
    }
    if name == "vote" {
        for record in [&there, &here] {
            rounds(
                record,
                &["two are nominated again", "another tie", "chance decides"],
                &[
                    "[Countdown: 4]",
                    "[Countdown: 3]",
                    "[Countdown: 2]",
                    "[Countdown: 1]",
                    "Winner chosen by random",
                ],
            );
        }
    }
    if name == SCHOOL {
        for record in [&there, &here] {
            for (who, home) in [(ANN, 1800), (BOB, 3001)] {
                let found = record.observed.iter().find_map(|(at, result)| {
                    if at.who == who
                        && at.step_name == "save home"
                        && let Ok(Value::Save(save)) = result
                    {
                        return Some(save.home);
                    }
                    None
                });
                assert_eq!(found, Some(home), "{who} after leaving school");
            }
        }
    }
    if name == "gifts" {
        for side in [&there, &here] {
            // The gift saves the current shape's home. Returning with no
            // home clears the number again, including in the player's file.
            let homes = side.observed.iter().filter_map(|(at, result)| {
                let step = at.step_name.as_str();
                if at.who != BOB || !matches!(step, "two orcs get bread" | "out of the orc") {
                    return None;
                }
                let Ok(Value::Save(save)) = result else {
                    return None;
                };
                if step == "two orcs get bread" {
                    // The save has his full health, even with the torch in hand.
                    assert_eq!(save.points.hit, 2_027);
                }
                Some((step, save.home))
            });
            assert_eq!(
                homes.collect::<Vec<_>>(),
                [("two orcs get bread", 3131), ("out of the orc", 0)]
            );
            let list = fs::read(side.world.lib().join("eqlist.d/p/propann")).unwrap();
            let text = std::str::from_utf8(&list).unwrap();
            assert!(text.contains("WIELD: ") && text.contains("HOLD: "));
            assert!(
                text.contains(" --Contains:\na worn talisman on a thin silver chain - talisman\n")
            );
        }
    }
    if history.name == "gods" {
        let folder = here.world.lib().join("world");
        // Checking the space left writes nothing. Ending with @ writes an empty description.
        for side in [&there, &here] {
            let rooms = side.world.lib().join("world");
            let open = fs::read_to_string(rooms.join("opened.bak")).unwrap();
            let done = fs::read_to_string(rooms.join("opened")).unwrap();
            let name = fs::read_to_string(rooms.join("unwritten")).unwrap();
            assert_eq!(name, "#40008\n~\nEmpty\n~\n148 0 0\nS\n");
            assert_eq!(open, "#40008\n40008~\nEmpty~\n148 256 0 9 \nS\n");
            assert_eq!(done, "#40008\n40008~\n~\n148 256 0 9 \nS\n");
        }
        // The dry room record supplied neither a current nor a tunnel limit.
        let wet = fs::read_to_string(folder.join("underwater")).unwrap();
        assert_eq!(wet, "#40008\n40008~\nEmpty\n~\n148 256 9 13 1 9 \nS\n");
        let lamp = fs::read_to_string(folder.join("lamp")).unwrap();
        assert_eq!(
            lamp,
            "#40006\nLamp Room~\nlook at the lamp.~\n148 264 -1 127 40007 2 127 7 127 1 255 \n\
             D1\nlook through.~\nhold latch~\n5 -1 40007\nE\nbell rope~\nlook with sound.~\nS\n\
             #40007\n40007~\nEmpty\n~\n148 0 0\nS\n"
        );
        let retained = fs::read_to_string(folder.join("retained")).unwrap();
        assert_eq!(
            retained,
            "#40003\nThird room~\nQuiet~\n148 0 0\nS\n#40004\nFourth room~\nQuiet~\n148 0 0\nS\n"
        );
        assert_eq!(fs::read(folder.join("watch")).unwrap(), b"keep this\n");
        assert_eq!(fs::read(folder.join("area.bak")).unwrap(), b"earlier\n");
        assert_eq!(
            fs::read(folder.join("area.tmp")).unwrap(),
            b"another area\n"
        );
        let text = fs::read_to_string(folder.join("area")).unwrap();
        assert_eq!(
            text,
            "#40000\n40000~\nEmpty\n~\n148 0 0\nS\n#40001\n40001~\nEmpty\n~\n148 0 0\nS\n"
        );
        let named = fs::read_to_string(folder.join("Propgod")).unwrap();
        assert!(named.contains("D1\n~\n~\n1 -1 3054\n") && named.contains("#400\n"));
        let folder = here.world.lib().join("zone");
        assert_eq!(
            fs::read(folder.join("sketch.zon.tmp")).unwrap(),
            b"neighbour\n"
        );
        assert_eq!(
            fs::read(folder.join(".building 0")).unwrap(),
            b"unchanged\n"
        );
        let wide = fs::read(folder.join("wide.zon")).unwrap();
        assert_eq!(wide.len(), 255);
        assert!(wide.starts_with(b"D 0 399 1 0   ; WWW") && wide.ends_with(b"W\n"));
        let text = fs::read(folder.join("sketch.zon")).unwrap();
        assert_eq!(text, fs::read(folder.join("Propgod.zon")).unwrap());
        for command in ["M 0 545 ", "O 0 3096 ", "D 0 3111 3 "] {
            let mut lines = text.split(|b| *b == b'\n');
            assert!(
                lines.any(|line| line.starts_with(command.as_bytes())),
                "{command}"
            );
        }
    }
    if history.name == "gods" {
        assert!(there.world.handled().contains("stat"));
    }
    if history.name == "programs" {
        assert!(there.world.handled().contains("say"));
        if REFERENCE == Build::Observed {
            assert!(there.world.handled_by_monsters().contains("mpsend"));
            assert!(there.calls.iter().any(|one| one.cpp.is_some()));
        }
    }
    if REFERENCE == Build::Observed || SAYS_WHOM {
        names_its_bounds(&there);
        finds_whom_it_names(history, &there);
    }
    if history.name == "gods-in-what-goes" {
        assert!(there.world.handled().contains("grin"));
        assert!(!there.world.handled_by_monsters().contains("grin"));
        let entry = Called::ByProgram(Command::find(b"grin").unwrap());
        assert!(
            !here.seen.called.contains(&format!("{entry:?}")),
            "borrowed grin {seed}"
        );
    }
    if history.name == "programs" {
        // The player refusals in the gods story cannot answer this. Both tracking
        // words have one handler but lead to different searches.
        let monsters = there.world.handled_by_monsters();
        for command in program_words() {
            let word = command.name();
            assert!(
                monsters.contains(word),
                "no C++ monster reached {word} in {seed}"
            );
            let entry = Called::ByProgram(command);
            assert!(
                here.seen.called.contains(&format!("{entry:?}")),
                "no Rust monster program reached {word} in {seed}"
            );
        }
    }
    if history.name == "commands" {
        for record in [&there, &here] {
            for (file, said) in [
                ("bugs", ": the door squeaks\n"),
                ("ideas", ": more doors\n"),
                ("typos", ": dore\n"),
                ("typos", ": two words\n"),
            ] {
                let saved = fs::read(record.world.lib().join(file)).unwrap();
                assert!(
                    saved
                        .windows(said.len())
                        .any(|part| part == said.as_bytes()),
                    "missing {said:?} in {file}"
                );
            }
            // read_saves reopened the file after each step.
            let written = record.observed.iter().filter_map(|(at, result)| {
                let step = at.step_name.as_str();
                if at.who != BOB || !matches!(step, "while writing" | "the last line") {
                    return None;
                }
                let Ok(Value::Save(save)) = result else {
                    return None;
                };
                let note = save.objects.iter().find(|item| item.name == b"parchment")?;
                Some((step, note.action.as_slice()))
            });
            assert_eq!(
                written.collect::<Vec<_>>(),
                [
                    ("while writing", b"look at the rain\n\r".as_slice()),
                    (
                        "the last line",
                        b"look at the rain\n\rtake shelter.".as_slice()
                    ),
                ]
            );
        }
    }
    if name == "ends" {
        use conformance::compare::RUNNING;

        // Both games must stop on the promised pulse. Only the timer and
        // the explicit reboot should ask the launcher to start again.
        for (step, who, line, code) in [
            ("the time has come", BOB, "look", 52),
            ("a god starts it again", GOD, "shutdown reboot", 52),
            ("a god stops it", GOD, "shutdown", 0),
        ] {
            assert!(history.commands().any(|typed| typed == line), "{line}");
            for record in [&there, &here] {
                let (at, status) = record
                    .observed
                    .iter()
                    .find(|(at, _)| at.step_name == step && at.field == RUNNING)
                    .expect("the last pulse");
                assert_eq!(status, &Ok(Value::Said(format!("exit status: {code}"))));
                assert_eq!(
                    history.typed_before(at),
                    Some((at.pulse, format!("{who} types {line:?}")))
                );
            }
        }
    }
    // All that they read in the steps of one name.
    let mut read: BTreeMap<_, String> = BTreeMap::new();
    for (place, step) in history.steps.iter().enumerate() {
        for player in &history.players {
            let at = (step.name.clone(), player.name.clone());
            *read.entry(at).or_default() += &here.text_of(&player.name, place);
        }
    }
    let mut panels: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (at, seen) in &here.observed {
        if let Ok(Value::Gmcp(messages)) = seen
            && !messages.is_empty()
        {
            panels
                .entry(at.who.clone())
                .or_default()
                .extend(messages.iter().cloned());
        }
    }
    let draws = here.observed.iter().filter_map(|(at, seen)| match seen {
        Ok(Value::Draws(all)) => Some(all.iter().map(|one| (at.step_name.clone(), one.between))),
        _ => None,
    });
    let drawn = draws
        .flatten()
        .filter_map(|(step, bounds)| Some((step, bounds?)));
    let drawn = drawn.collect();
    // The C++ observer records the table slot of an actual connected
    // character. Require the exact typed word on the Rust side in this
    // same world, after findings and the browser comparison agreed.
    let mut paired = there.world.handled();
    paired.retain(|name| {
        let Some(command) = Command::find(name.as_bytes()) else {
            return false;
        };
        let observed = Called::Typed(command);
        command.name() == name && here.seen.called.contains(&format!("{observed:?}"))
    });
    there.world.delete();
    here.world.delete();
    let telling = Telling {
        paired,
        seed: history.seed,
        log: here.log,
        read,
        panels,
        drawn,
    };
    (here.seen, telling)
}

/// A history for each seed.
type Story = fn(u64) -> History;

/// [`tell_all`] for each of these, with what is not ported yet in it.
fn tell_each<const N: usize>(all: [(Story, &[&str]); N]) -> [Told; N] {
    let told = two_at_once(&all, |(story, not_yet)| tell_all(story, not_yet));
    told.try_into()
        .unwrap_or_else(|_| unreachable!("one for each"))
}

/// Tells it with each seed. What the server in Rust came to and does not do yet is this, no more and no
/// less: whoever ports a part takes it off the list.
fn tell_all(story: impl Fn(u64) -> History + Sync, not_yet: &[&str]) -> Told {
    tell_with(story, not_yet, &SEEDS)
}

fn tell_with(story: impl Fn(u64) -> History + Sync, not_yet: &[&str], seeds: &[u64]) -> Told {
    let mut all = Told::default();
    for (seen, telling) in two_at_once(seeds, |seed| tell(&story(*seed))) {
        all.seen.called.extend(seen.called);
        all.seen.missing.extend(seen.missing);
        all.tellings.push(telling);
    }
    let missing: Vec<&str> = all.seen.missing.iter().map(String::as_str).collect();
    assert_eq!(missing, not_yet, "is not ported yet");
    all
}

/// Monsters that have their turns: a cleric, a mage, a druid, one who reads minds, a thief
/// and a dog.
const WITH_PROCEDURES: [i32; 6] = [790, 1507, 780, 787, 9102, 9008];

/// All of these are with the guards, and nobody can leave.
fn company(label: &str) -> World {
    let resets = WITH_PROCEDURES.map(|kind| format!("M 0 {kind} 1 {GUARDS}"));
    let world = world_with(label, &resets.each_ref().map(String::as_str));
    edit(&world, "tinyworld.wld", GUARDS, |room| {
        with_ways(room, "012345", &[])
    });
    // Give the gardener a race of his own so the other elves do not join the fight.
    edit(&world, "tinyworld.mob", 780, |monster| {
        monster.replace("-1 1875 104347 1", "-1 1875 104347 2")
    });
    world
}

/// Two have gold that the thief likes, and one of them sleeps. Later Ann fights the gardener.
/// Indoors his one useful spell is faerie fire. Ann cannot save herself when it succeeds.
fn turns_of_monsters(seed: u64) -> History {
    let rich = |name| {
        let mut save = in_room(GUARDS, name);
        save.points.gold = 50_000;
        save
    };
    let mut ann = rich(ANN);
    // The login reports include objects only when somebody brings one.
    ann.objects = vec![key()];
    (ann.points.hit, ann.points.max_hit) = (3_000, 3_000);
    ann.affects = vec![blessing_for(SAVES_WORSE, 50)];
    History::new("monsters", seed, company)
        .player(ANN, ann, false)
        .player(BOB, rich(BOB), false)
        .log_in(ANN)
        .log_in(BOB)
        .step("bob sleeps", &[(ANN, "look"), (BOB, "sleep")], 3)
        .step("they have their turns", &[], 330)
        .step(
            "what is left",
            &[
                (ANN, "look"),
                (ANN, "score"),
                (ANN, "consider elrond"),
                (BOB, "wake"),
                (BOB, "score"),
            ],
            6,
        )
        .step("the gardener fights", &[(ANN, "hit gardener")], 72)
        .step("who glows", &[(ANN, "affects"), (BOB, "affects")], 5)
        .stop()
}

/// Pupils of three guild masters: one teaches monks of any level, one shifters up to level 22, and one is
/// for bards. Whoever is no pupil of a master types the same words, and gets what these are anywhere else.
fn pupils(seed: u64) -> History {
    fn school(label: &str) -> World {
        const MASTERS: [(i32, i32); 3] = [(182, PARK), (29_800, BANK), (29, GROCER)];
        let comes = MASTERS.map(|(who, room)| format!("M 0 {who} 1 {room}"));
        city_with(label, &comes.each_ref().map(String::as_str))
    }
    /// Where everybody has their home until they are no beginner any more.
    const PHOENIX: i32 = 1800;
    let costs = |level| experience::for_next(level) as i32;
    // Of these classes, and with no level in any other.
    let someone = |name, classes: &[Class], level, known: &[Skill]| {
        let mut save = knows(in_room(PARK, name), Class::Mage, known);
        (save.class, save.level, save.max_level) = (0, [0; 16], [0; 16]);
        for class in classes {
            let place = *class as usize;
            save.class |= 1 << place;
            (save.level[place], save.max_level[place]) = (level, level);
        }
        (save.points.mana, save.points.max_mana) = (300, 300);
        (save.points.exp, save.practices) = (0, 9);
        save
    };
    // Enough for two levels, but for a single point.
    let mut ann = someone(ANN, &[Class::Monk], 9, &[]);
    (ann.home, ann.practices) = (PHOENIX, 0);
    ann.points.exp = costs(9) + costs(10) + costs(11) - 1;
    let fighter = [Class::Monk, Class::Warrior];
    let mut bob = someone(BOB, &fighter, 60, &[Skill::Kick]);
    bob.objects = vec![key()];
    let changes = [Class::Shifter, Class::Mage];
    let mut cid = someone(CID, &changes, 20, &[Skill::PolymorphSelf]);
    cid.in_room = BANK;
    let dee = someone(DEE, &[Class::Monk], 125, &[]);
    let eve = someone(EVE, &[Class::Monk], 60, &[]);
    let mut fay = someone(FAY, &[Class::Bard], 30, &[]);
    fay.in_room = GROCER;
    let hal = Save {
        in_room: BANK,
        ..someone(HAL, &[Class::Shifter], 40, &[])
    };
    let ida = someone(IDA, &Class::ALL, 40, &[Skill::Bash, Skill::Heal]);
    let [.., god] = people([PARK; 4]);
    let shape = "cast 'polymorph self' wolf";
    [ANN, BOB, CID, DEE, EVE, FAY, HAL, IDA, GOD]
        .into_iter()
        .zip([ann, bob, cid, dee, eve, fay, hal, ida, god])
        .fold(
            History::new("pupils", seed, school),
            |story, (name, save)| story.player(name, save, false).log_in(name),
        )
        .step("still a beginner", &[(ANN, "gain"), (ANN, "save")], 5)
        .step("grown up", &[(ANN, "gain"), (ANN, "save")], 5)
        .step("too little", &[(ANN, "gain"), (DEE, "gain")], 4)
        .step(
            "nothing to learn",
            &[
                (BOB, "practice kick"),
                (BOB, "practice fury"),
                (BOB, "practice moonwalk"),
                (BOB, "practice group heal"),
                (BOB, "practise mkick"),
                (BOB, "practice"),
            ],
            9,
        )
        .step(
            "until nothing is left",
            &[(EVE, "practice   fury")].repeat(10),
            13,
        )
        .step("what they know", &[(EVE, "practice "), (EVE, "gain")], 5)
        .step(
            "too far for this one",
            &[
                (HAL, "gain"),
                (HAL, "practice wings"),
                (HAL, "practice plate"),
                (HAL, "practice"),
                (CID, "gain"),
                (CID, "practice form"),
            ],
            7,
        )
        // One in ten loses their concentration.
        .step("another shape", &[(CID, shape), (CID, shape)], 40)
        .step(
            "a shape learns nothing",
            &[(CID, "gain"), (CID, "practice plate"), (CID, "practice")],
            6,
        )
        .step("songs", &[(FAY, "practice"), (FAY, "gain")], 5)
        .step(
            "no pupils",
            &[
                (GOD, "gain"),
                (GOD, "practice"),
                (FAY, "up"),
                (FAY, "practice"),
                (FAY, "practice mage"),
                (FAY, "practice b"),
                (DEE, "up"),
                (DEE, "practice o"),
                (DEE, "practise xyz"),
            ],
            9,
        )
        // At home in all classes, and a pupil of the monk here.
        .step(
            "every class",
            &[
                (IDA, "up"),
                (IDA, "practice Mage"),
                (IDA, "practice cleric"),
                (IDA, "practice warrior"),
                (IDA, "practice thief"),
                (IDA, "practice knight"),
                (IDA, "practice druid"),
                (IDA, "practice s"),
                (IDA, "practice ranger"),
                (IDA, "practice h"),
                (IDA, "practice o"),
                (IDA, "practice bard"),
            ],
            15,
        )
        .stop()
}

/// One deals with the bank of the city, writes on the board there, and walks to the grocer. Two are wanted
/// for killing players: now and then the bank sends somebody after them, but there is nobody for level 50.
/// Three more are in the keeps of the clans, and Dee is in the bank of the guilds, and in no guild.
fn trade(seed: u64) -> History {
    const PKILLER: i32 = 1 << 3;
    let [_, _, _, mut god] = people([BANK; 4]);
    god.channels = 0;
    god.objects = vec![
        Object {
            name: b"token".to_vec(),
            short: b"a copper token".to_vec(),
            ..item(1, -1)
        },
        Object {
            name: b"bead".to_vec(),
            short: b"a glass bead".to_vec(),
            ..item(2, -1)
        },
    ];
    let mut ann = in_room(BANK, ANN);
    ann.points.gold = 1000;
    ann.objects = vec![key(), cup(1, "beer cup", 3, 1), cup(2, "jug", 0, 0)];
    ann.conditions = [0, 5, 5];
    let wanted = |name, level| {
        let mut save = in_room(BANK, name);
        save.flags |= PKILLER;
        (save.level, save.max_level) = ([level; 16], [level; 16]);
        save
    };
    let [bob, cid] = [(BOB, 5), (CID, 50)].map(|(name, level)| wanted(name, level));
    let often = [(BOB, "balance"), (CID, "balance")].repeat(40);
    let story = KEEPS.iter().fold(
        History::new("trade", seed, |label| {
            let world = city_with_an_inn(label);
            edit(&world, "tinyworld.obj", 3097, |_| {
                let board = |color| {
                    format!(
                        "#3097\n{color}board~\na {color} board~\nA {color} board.~\n~\n\
                         24 0 1\n10 0 0 0\n1 1 0\n0 0 0\n"
                    )
                };
                board("red") + &board("blue")
            });
            let file = world.lib().join("3097.messages");
            if file.exists() {
                fs::remove_file(file).unwrap();
            }
            world
        }),
        |story, (name, room, _)| story.player(name, in_room(*room, name), false).log_in(name),
    );
    let story = KEEPS
        .iter()
        .fold(story, |story, (name, _, lines)| told(story, name, lines));
    let mut ivy = in_room(THRONE, IVY);
    (ivy.points.hero, ivy.points.exp) = (1_000_000, 19_999_999);
    // Whoever holds an office is a god, and no hero.
    ivy.god_info[0] = 0;
    ivy.objects = vec![key()];
    let story = story.player(IVY, ivy, false).log_in(IVY);
    let story = told(story, "the hero of the land", HERO);
    // It has a turn every thirty pulses, and comes in one, takes the ring in the next, and then destroys it.
    let story = story.step("the wraith takes the ring", &[(IVY, "drop ring")], 125);
    let mut hal = in_room(INN, HAL);
    hal.points.gold = 1000;
    let stays = Object {
        cost_per_day: -1,
        ..item(2, -1)
    };
    hal.objects = vec![key(), stays];
    let druid = |name| {
        let mut save = knows(in_room(INN, name), Class::Druid, &[Skill::Enforest]);
        save.home = BANK;
        (save.level, save.max_level) = ([50; 16], [50; 16]);
        (save.points.mana, save.points.max_mana) = (300, 300);
        save.points.gold = 1000;
        save.objects = vec![key()];
        save
    };
    let casts = "cast 'enforest'";
    story
        .player(HAL, hal, false)
        .player(IDA, druid(IDA), false)
        .player(JAN, druid(JAN), false)
        .log_in(HAL)
        .log_in(IDA)
        .log_in(JAN)
        // Each tries again, as one in ten loses their concentration.
        .step(
            "the druids make a forest",
            &[(IDA, casts), (JAN, casts)].repeat(3),
            110,
        )
        // Nobody goes in the same step: whoever came last is the first whose line counts.
        .step("there is a forest", &[(HAL, "terrain")], 4)
        // It is that of one of them, and then of the other. Whoever goes last reads of the end, as they are
        // still there.
        .step(
            "the druids go",
            &[(IDA, "rent"), (JAN, "look"), (JAN, "look"), (JAN, "rent")],
            12,
        )
        .step("the forest is gone", &[(HAL, "terrain")], 45)
        .step("the inn", &[(HAL, "offer"), (HAL, "rent")], 8)
        .step(
            "hal is back",
            &[(HAL, "1"), (HAL, "inventory"), (HAL, "checkin")],
            8,
        )
        .step(
            "hal is back again",
            &[(HAL, "1"), (HAL, "get all"), (HAL, "score")],
            8,
        )
        .player(ANN, ann, true)
        .player(BOB, bob, false)
        .player(CID, cid, false)
        .player(DEE, in_room(VAULT, DEE), false)
        .log_in(ANN)
        .log_in(BOB)
        .log_in(CID)
        .log_in(DEE)
        .step(
            "the bank of the guilds",
            &[
                (DEE, "balance"),
                (DEE, "deposit gold 5"),
                (DEE, "withdraw gold 5"),
                (ANN, "read cup"),
                (DEE, "look"),
            ],
            6,
        )
        .step(
            "the bank",
            &[
                (ANN, "balance"),
                (ANN, "deposit 2000"),
                (ANN, "deposit 900"),
                (ANN, "withdraw 901"),
                (ANN, "withdraw 100"),
                (ANN, "list"),
                (ANN, "read 1.cup"),
            ],
            8,
        )
        .step("the wanted", &often, 42)
        .step(
            "ann writes on the board",
            &[
                (ANN, "look at board"),
                (ANN, "read 1"),
                (ANN, "write for friends"),
            ],
            5,
        )
        .step(
            "nobody else has a pen",
            &[(BOB, "write for all"), (ANN, "look out, it rains.@")],
            4,
        )
        .step(
            "bob writes",
            &[
                (BOB, "read 1"),
                (BOB, "remove 1"),
                (BOB, "write of the rain"),
                (BOB, "look up"),
            ],
            6,
        )
        // What there is of the text is on the board.
        .hangs_up(BOB, 3)
        .step(
            "what is there",
            &[
                (ANN, "look at board"),
                (ANN, "read 1"),
                (ANN, "read 2"),
                (ANN, "remove 2"),
            ],
            6,
        )
        .step(
            "to the grocer",
            &[
                (ANN, "leave"),
                (ANN, "leave"),
                // The bank is nearer than the grocer.
                (ANN, "enter"),
                (ANN, "leave"),
                (ANN, "west"),
                (ANN, "enter"),
                (ANN, "east"),
                (ANN, "down"),
            ],
            12,
        )
        .step(
            "the grocer",
            &[
                (ANN, "balance"),
                (ANN, "list"),
                (ANN, "buy crown"),
                (ANN, "buy torch"),
                (ANN, "value torch"),
                (ANN, "sell torch"),
                (ANN, "sell torch"),
                (ANN, "sell key"),
                (ANN, "cast 'light'"),
                (ANN, "down"),
            ],
            12,
        )
        .step(
            "the chests",
            &[
                (ANN, "get all misc"),
                (ANN, "take all.thing misc"),
                (ANN, "donate thing"),
                (ANN, "get thing misc"),
                (ANN, "down"),
            ],
            6,
        )
        .step(
            "the fountain",
            &[
                (ANN, "fill jug"),
                (ANN, "fill beer"),
                (ANN, "fill sword"),
                (ANN, "drink beer"),
                (ANN, "drink water"),
                (ANN, "drink fountain"),
                (ANN, "beg"),
                (ANN, "down"),
            ],
            9,
        )
        .step(
            "the pawnshop",
            &[
                (ANN, "buy crown"),
                (ANN, "value cup"),
                (ANN, "sell cup"),
                (ANN, "sell cup"),
                (ANN, "down"),
            ],
            7,
        )
        .step(
            "the morgue",
            &[(ANN, "list"), (ANN, "buy corpse"), (ANN, "down")],
            5,
        )
        .step(
            "the dump",
            &[
                (ANN, "drop 40 coins"),
                (ANN, "drop jug"),
                (ANN, "drop crown"),
                (ANN, "look"),
            ],
            6,
        )
        .step("time passes", &[], 320)
        .player(GOD, god, false)
        .log_in(GOD)
        .step("after the sale", &[(GOD, "world")], 4)
        // A board in front of the bank's own board. Only one of
        // these two answers Look, and that one needs the highest rank.
        .step(
            "blue in front",
            &[
                (GOD, "load o full blueboard"),
                (GOD, "drop blueboard"),
                (GOD, "look at board"),
            ],
            5,
        )
        .step(
            "red in front",
            &[
                (GOD, "load o full redboard"),
                (GOD, "drop redboard"),
                (GOD, "look at board"),
            ],
            5,
        )
        .step(
            "the keep",
            &[(GOD, "goto 363"), (GOD, "look"), (GOD, "list")],
            5,
        )
        .step(
            "deposit",
            &[
                (GOD, "drop token"),
                (GOD, "deposit token"),
                (GOD, "deposit bead"),
                (GOD, "get token"),
            ],
            7,
        )
        .step("on the floor", &[(GOD, "list")], 3)
        .step(
            "withdraw",
            &[(GOD, "withdraw token"), (GOD, "withdraw token")],
            4,
        )
        .step("left behind", &[(GOD, "list")], 3)
        // The two druids rented at the same inn. Only one logs out.
        .step("one logs out", &[(IDA, "1"), (JAN, "0")], 4)
        .log_in(JAN)
        .step("after renting", &[(IDA, "look"), (JAN, "look")], 3)
        .stop()
}

/// The room west of one that kills whoever comes in. A monster and somebody else hear it.
const BESIDE_THE_TRAP: i32 = 373;

fn crossing_at_a_reset(label: &str, river: bool) -> World {
    let world = empty_world(label);
    edit(&world, "tinyworld.mob", DUMMY, |monster| {
        let monster = toughen(monster);
        let body = monster.splitn(5, '~').nth(4).unwrap();
        format!("#{DUMMY}\ndummy~\na brass dummy~\nA brass dummy stands watch.\n~\nBrass.~{body}")
    });
    // The neutral mount is a walker. Its rider wakes the destination.
    edit(&world, "tinyworld.mob", 29_616, |_| {
        "#29616\npony~\na grey pony~\nA grey pony stands here.\n~\nGrey.\n~\n\
         2 0 0 A 1\n50 20 -30 30000 1d1+0\n-1 0 1 0\n8 8 1 0 0 0\n"
            .to_owned()
    });
    edit(&world, "tinyworld.mob", WALKER, |monster| {
        toughen(monster).replace("dummy~", "watcher~")
    });
    // The sleeping destination puts a dummy, its follower and a loaf
    // on the bank just vacated. Only those still there hear it happen.
    let zones = world.lib().join("tinyworld.zon");
    let reset = format!(
        "#0\nSpring~\n3 99 0\nM 0 {DUMMY} 1 {GUARDS}\nC 1 {WALKER} 1 0\nO 0 {BREAD} -1 {GUARDS}\nS\n"
    );
    let mut files = reset.into_bytes();
    files.extend(fs::read(&zones).unwrap());
    fs::write(zones, files).unwrap();
    let moves = if river {
        "7 60 1\nD1\n~\n~\n3 -1 0"
    } else {
        "-1 60 0 1 0"
    };
    edit(&world, "tinyworld.wld", GUARDS, |_| {
        format!("#{GUARDS}\nThe Ford~\nLate arrivals.~\n134 8 {moves}\nS\n")
    });
    world
}

fn through_the_ford(seed: u64) -> History {
    let river = seed == SEEDS[0];
    let setup: fn(&str) -> World = if river {
        |label| crossing_at_a_reset(label, true)
    } else {
        |label| crossing_at_a_reset(label, false)
    };
    let god = Save {
        trust: 10,
        god_info: [1, -1],
        log_flags: 0,
        ..in_room(PARK, GOD)
    };
    let mut rider = knows(
        in_room(GUARDS, BOB),
        Class::Ranger,
        &[Skill::Mount, Skill::Ride],
    );
    (rider.level, rider.max_level) = ([60; 16], [60; 16]);
    (rider.points.hit, rider.points.mana, rider.points.moves) = (9_000, 9_000, 9_000);
    rider.points.max_hit = 9_000;
    rider.alignment = 0;
    let name = if river { "ford" } else { "crossing" };
    History::new(name, seed, setup)
        .player(GOD, god, false)
        .player(ANN, in_room(GUARDS, ANN), false)
        .player(BOB, rider, false)
        .log_in(GOD)
        .step("visitor", &[(GOD, "goto 0")], 3)
        .log_in(ANN)
        .log_in(BOB)
        .step("rides", &[(BOB, "cast 'mount'")], 27)
        .step("first turn", &[], 31)
        .step(
            "afterwards",
            &[(ANN, "look"), (BOB, "look"), (BOB, "sit")],
            5,
        )
        .step("the loaf", &[(GOD, "where bread")], 3)
        .step("the passenger", &[(GOD, "where dummy")], 3)
        .step("below", &[(GOD, "purge dummy")], 3)
        // Nobody enters the Ford again. Only the new monsters
        // can keep the current going for one more turn.
        .step("one more turn", &[], 60)
        .step("downstream", &[(GOD, "purge dummy"), (GOD, "get bread")], 5)
        .step("above", &[(GOD, "goto 3110"), (GOD, "get bread")], 5)
        .stop()
}

/// A slide, two currents, a closed door and a trap. The bag has to
/// reach each room before its owner looks there. Only Bob can fly.
fn carried_to_the_trap(seed: u64) -> History {
    fn stream(label: &str) -> World {
        let world = empty_world(label);
        let rooms = [
            (GUARDS, "Hill", format!("0\nD0\n~\n~\n0 -1 {ROAD}")),
            (ROAD, "Slide", format!("-1 4 {PARK} 3 12 0")),
            (PARK, "Ford", format!("7 9 1\nD1\n~\n~\n3 -1 {CAFE}")),
            (
                CAFE,
                "Weir",
                format!("-1 17 374 5 7 17 1\nD1\n~\n~\n0 -1 {THRONE}"),
            ),
            (THRONE, "Ledge", "-1 7 374 1 0".to_owned()),
        ];
        for (number, name, water) in rooms {
            edit(&world, "tinyworld.wld", number, |_| {
                format!("#{number}\n{name}~\nA short way down.~\n134 8 {water}\nS\n")
            });
        }
        world
    }

    let [mut ann, mut bob, _, _] = people([GUARDS; 4]);
    let bag = Object {
        short: b"a woven bag".to_vec(),
        description: b"A woven bag lies here.".to_vec(),
        ..bag()
    };
    ann.objects = vec![item(1, -1), bag];
    bob.affects = vec![Affect {
        kind: Skill::Fly.number() as i16,
        duration: 100,
        modifier: 0,
        location: 0,
        bitvector: AffectFlags::FLYING.0 as i32,
    }];
    History::new("carried", seed, stream)
        .player(ANN, ann, false)
        .player(BOB, bob, false)
        .log_in(ANN)
        .log_in(BOB)
        .step("pack", &[(ANN, "put thing bag")], 3)
        .step(
            "the top",
            &[(ANN, "north"), (BOB, "north"), (ANN, "drop bag")],
            7,
        )
        .step("the count", &[], 9)
        .step("the current", &[], 9)
        .step(
            "two banks",
            &[
                (ANN, "look in bag"),
                (ANN, "get bag"),
                (ANN, "get thing bag"),
                (BOB, "look"),
            ],
            7,
        )
        .step("both clocks", &[], 10)
        .step("the end", &[], 10)
        .stop()
}

/// Whoever dies is at the menu, and comes back as they were, but for what they carried.
fn deaths(seed: u64) -> History {
    // A run only begins where there is a way back.
    fn with_a_way_back(label: &str) -> World {
        let world = with_devices(label);
        edit(&world, "tinyworld.wld", 374, |room| {
            with_ways(room, "3", &[('3', BESIDE_THE_TRAP)])
        });
        world
    }
    let mut bob = in_room(BESIDE_THE_TRAP, BOB);
    (bob.points.moves, bob.points.max_move) = (100, 100);
    let mut ann = in_room(BESIDE_THE_TRAP, ANN);
    ann.objects = vec![item(1, -1), key()];
    ann.points.gold = 1000;
    let story = History::new("deaths", seed, with_a_way_back)
        .player(ANN, ann, true)
        .player(BOB, bob, false)
        .log_in(ANN)
        .log_in(BOB)
        .step(
            "ann walks into a trap",
            &[(ANN, "inventory"), (ANN, "east")],
            4,
        )
        .step(
            "ann is back",
            &[(ANN, "1"), (ANN, "inventory"), (ANN, "score")],
            6,
        )
        .step("bob runs there", &[(BOB, "run east")], 3)
        .step("time passes", &[], 320);
    traps_in_the_park(story)
}

fn with_devices(label: &str) -> World {
    let world = city_with(label, &["O 0 22008 1 3112"]);
    edit(&world, "tinyworld.wld", PARK, |room| {
        with_ways(room, "012", &[('0', BANK), ('1', BANK), ('2', BANK)])
    });
    world
}

/// The names of damage in TrapDam, and what it says of any other number.
const DEVICES: [(&str, i32, &str); 8] = [
    ("barb", 499, "pierced"),
    ("blade", 500, "sliced"),
    ("hammer", 498, "pounded"),
    ("coal", 26, "seared"),
    ("crystal", 493, "frozen"),
    ("vial", 67, "corroded"),
    ("coil", 41, "blasted"),
    ("spring", 0, "blown away"),
];

/// The broach supplied with the game, and a trap across each of the six ways.
fn traps_in_the_park(story: History) -> History {
    let mut cid = in_room(PARK, CID);
    cid.abilities[4] = 12;
    (cid.points.hit, cid.points.max_hit) = (9_000, 9_000);
    (cid.points.moves, cid.points.max_move) = (100, 100);
    cid.affects = vec![
        Affect {
            kind: Skill::GreatSight.number() as i16,
            duration: 100,
            location: 0,
            modifier: 0,
            bitvector: AffectFlags::GREAT_SIGHT.0 as i32,
        },
        Affect {
            kind: Skill::Curse.number() as i16,
            duration: 100,
            location: SAVING_THROWS,
            modifier: 20,
            bitvector: 0,
        },
    ];
    let trap = |number, name: &str, value| Object {
        vnum: 22008,
        type_flag: ItemKind::Trap.number() as u8,
        wear_flags: 1,
        value,
        name: name.into(),
        short: format!("a {name}").into_bytes(),
        ..item(number, -1)
    };
    let mut god = Save {
        trust: 9,
        god_info: [1, -1],
        log_flags: 0,
        level: [115; 16],
        max_level: [115; 16],
        objects: vec![
            trap(1, "bell", [0, -3, 150, 2]),
            trap(2, "prism", [0, -2, 150, 2]),
            trap(3, "needle", [1 | 4 | 128, 499, 150, 1]),
            trap(4, "wire", [1 | 128, 499, 1, 1]),
        ],
        ..in_room(PARK, GOD)
    };
    god.abilities[4] = 12;
    let ways = ["north", "east", "south", "west", "up", "down"];
    let mut in_order = Vec::new();
    for (n, (name, kind, _)) in DEVICES.into_iter().enumerate() {
        let flags = if n < ways.len() { 1 | (8 << n) } else { 0 };
        god.objects
            .push(trap(n as i16 + 5, name, [flags, kind, 150, 1]));
        in_order.push(format!("drop {name}"));
    }
    in_order.extend(ways.map(str::to_owned));
    in_order.extend(["get coil".to_owned(), "get spring".to_owned()]);
    let lines: Vec<_> = in_order.iter().map(|line| (GOD, line.as_str())).collect();
    let dee = Save {
        affects: cid.affects.clone(),
        ..in_room(PARK, DEE)
    };
    let mut hal = in_room(PARK, HAL);
    (hal.points.hit, hal.points.max_hit) = (10, 10);
    (hal.points.moves, hal.points.max_move) = (100, 100);
    story
        .player(CID, cid, false)
        .player(GOD, god, false)
        .player(HAL, hal, false)
        .player(DEE, dee, false)
        .log_in(CID)
        .log_in(GOD)
        .step("seven charges", &[(CID, "get broach")].repeat(8), 10)
        .step("every way it hurts", &lines, lines.len() + 2)
        .step(
            "a god saves",
            &[
                (GOD, "drop bell"),
                (GOD, "get bell"),
                (GOD, "drop prism"),
                (GOD, "get prism"),
            ],
            6,
        )
        .step(
            "only the first tries",
            &[
                (GOD, "drop needle"),
                (GOD, "drop wire"),
                (GOD, "up"),
                (GOD, "down"),
                (GOD, "get wire"),
            ],
            8,
        )
        // Hal is first in the room. When he is gone the trap goes on.
        .log_in(HAL)
        .step("the whole room", &[(HAL, "up")], 4)
        .step(
            "the way is clear",
            &[(CID, "up"), (CID, "down"), (CID, "get bell")],
            6,
        )
        .log_in(DEE)
        .step("the prism works", &[(DEE, "get prism")], 3)
        .stop()
}

/// The city, where the guards have a way out in all directions. In the cafe, which has none, are another one
/// of the monster that lasts, and a weak one, who has some bread.
fn city_of_fights(label: &str) -> World {
    let world = city_with(
        label,
        &["M 0 545 2 3106", "M 0 12010 1 3106", "G 1 3010 999"],
    );
    edit(&world, "tinyworld.mob", HUNTER, |monster| {
        let monster = monster.replace("dummy~", "weakling~");
        let strong = "50 20 -30 30000 1d1+0";
        assert!(monster.contains(strong), "{monster}");
        monster.replace(strong, "2 20 20 20 1d4+0")
    });
    let ways = ['0', '1', '2', '3', '4', '5'].map(|way| (way, ROAD));
    edit(&world, "tinyworld.wld", GUARDS, |room| {
        with_ways(room, "012345", &ways)
    });
    edit(&world, "tinyworld.wld", CAFE, |room| {
        with_ways(room, "012345", &[])
    });
    world
}

/// Each dose of this poison takes seven hit points.
fn poison() -> Affect {
    const DRAINS_LIFE: u8 = 52;
    Affect {
        kind: Skill::Poison.number() as i16,
        duration: 100,
        modifier: 7,
        location: DRAINS_LIFE,
        bitvector: AffectFlags::POISON.0 as i32,
    }
}

/// One runs away, one would like to and cannot, and one strikes a monster until it is dead, and then helps
/// the second. That each of the three comes about does not hang on what is drawn:
///
/// - Bob has a way out wherever he turns. Then two tries of nine fail, and he has twelve. He is poisoned
///   all the time.
/// - Cid is in a room without a way out.
/// - Ann hits with every blow (`chance_to_hit` is above 100), each hurts by 6 at least, and the weak
///   monster has at most 24 hit points, so 35 damage kills it. She has more than ten rounds.
/// - Dee has learned to retreat, and tries it five times. Nobody is better at it than nine times of ten.
/// - Once a god has summoned a dragon, Eve attacks it. Neither she nor Fay, who merely watches,
///   can escape its first breath. The god stays without trying to flee.
fn fights(seed: u64) -> History {
    fn world(label: &str) -> World {
        let world = city_of_fights(label);
        // A last request. The old language checks for strictly less than the number given.
        let programs = world.lib().join("mobprogs");
        fs::write(programs.join("mobprog.ini"), format!("{HUNTER} weakling\n")).unwrap();
        fs::write(
            programs.join("weakling.prg"),
            ">death_prog 101\nmpforce $n autoloot\n~\n@\n",
        )
        .unwrap();
        edit(&world, "tinyworld.wld", PARK, |room| {
            with_ways(room, "012345", &[])
        });
        // The red dragon keeps its race and its procedure. At level eight it breathes poison gas.
        edit(&world, "tinyworld.mob", 2021, |monster| {
            toughen(monster)
                .replace("dummy~", "dragon~")
                .replace("2 0 0 A 1", "3 0 0 A 1")
                .replace("50 20 -30 30000 1d1+0", "8 20 20 30000 1d1+0")
        });
        // An ogre mage of its usual level. Give it enough hit points for the whole fight.
        edit(&world, "tinyworld.mob", 257, |monster| {
            toughen(monster)
                .replace("dummy~", "apprentice~")
                .replace("2 0 0 A 1", "3 0 0 A 1")
                .replace("50 20 -30 30000 1d1+0", "6 20 20 30000 1d1+0")
        });
        world
    }
    let healthy = |room, name| {
        let mut save = in_room(room, name);
        (save.points.hit, save.points.max_hit) = (3_000, 3_000);
        save
    };
    let mut ann = healthy(CAFE, ANN);
    ann.points.gold = 0;
    ann.flags &= !(PlayerFlags::AUTOGOLD.with(PlayerFlags::AUTOLOOT).0 as i32);
    // The weakling turns autoloot on in one telling and off in the other.
    let first = if seed == SEEDS[0] {
        "autogold"
    } else {
        "autoloot"
    };
    (ann.level, ann.max_level) = ([50; 16], [50; 16]);
    // Strength is 18/100, and dexterity 18.
    (ann.abilities[0], ann.abilities[1], ann.abilities[4]) = (18, 100, 18);
    ann.objects = vec![key(), astral_berry(2)];
    // Whoever is wounded at all tries to run without a word, too.
    let mut cid = healthy(CAFE, CID);
    cid.wimpy = 3_000;
    cid.flags |= PlayerFlags::WIMPY.0 as i32;
    let bob = Save {
        affects: vec![poison()],
        ..healthy(GUARDS, BOB)
    };
    let mut dee = knows(healthy(GUARDS, DEE), Class::Warrior, &[Skill::Retreat]);
    (dee.level, dee.max_level) = ([10; 16], [10; 16]);
    let tries = [(BOB, "flee"); 12];
    let god = Save {
        trust: 10,
        god_info: [1, -1],
        log_flags: 0,
        ..in_room(PARK, GOD)
    };
    let mut fay = healthy(PARK, FAY);
    (fay.points.mana, fay.points.max_mana) = (100, 100);
    fay.affects.push(Affect {
        kind: Skill::PoisonGasBreath.number() as i16,
        duration: 100,
        modifier: MoreAffectFlags::POISONGAS_BREATH.0 as i32,
        location: MORE,
        bitvector: 0,
    });
    History::new("fights", seed, world)
        .player(GOD, god, false)
        .player(EVE, healthy(PARK, EVE), false)
        .player(FAY, fay, false)
        .player(ANN, ann, false)
        .player(BOB, bob, false)
        .player(CID, cid, false)
        .player(DEE, dee, false)
        .log_in(ANN)
        .log_in(BOB)
        .log_in(CID)
        .log_in(DEE)
        .step(
            "nobody is struck",
            &[
                (ANN, "hit"),
                (ANN, "hit nobody"),
                (ANN, "hit self"),
                // All that they type is the name, and each word of it counts.
                (ANN, "hit the dummy"),
                (ANN, "hit dummy now"),
                (ANN, "flee"),
            ],
            9,
        )
        .step(
            "bob runs away",
            &[&[(BOB, "hit dummy")][..], &tries, &[(BOB, "score")]].concat(),
            60,
        )
        .step(
            "dee retreats",
            &[
                (DEE, "retreat north"),
                (DEE, "hit dummy"),
                (DEE, "retreat"),
                (DEE, "retreat nowhere"),
                (DEE, "retreat n"),
                (DEE, "retreat EAS"),
                (DEE, "retreat  west"),
                (DEE, "retreat up"),
                (DEE, "retreat down"),
                (DEE, "look"),
            ],
            240,
        )
        .step("ann strikes", &[(ANN, first), (ANN, "hit weakling")], 200)
        .step("cid is afraid", &[(CID, "hit dummy"), (CID, "flee")], 40)
        .step(
            "ann helps",
            &[
                (ANN, "assist"),
                (ANN, "assist self"),
                (ANN, "assist the propcid"),
                (ANN, "assist propcid now"),
                (ANN, "assist dummy"),
                (ANN, "assist propcid"),
                // As soon as she can type again. She has her hands full.
                (ANN, "assist propcid"),
            ],
            30,
        )
        .step(
            "what is left",
            &[(ANN, "look"), (ANN, "eat berry"), (ANN, "score")],
            5,
        )
        .step("time passes", &[], 150)
        .log_in(GOD)
        .log_in(EVE)
        .log_in(FAY)
        .step("a dragon comes", &[(GOD, "load m 2021")], 4)
        .step("the dragon breathes", &[(EVE, "hit dragon")], 36)
        .step("fay breathes", &[(FAY, "breath poisongas")], 20)
        .step(
            "the apprentice comes",
            &[(GOD, "purge dragon"), (GOD, "load m 257")],
            3,
        )
        .step("the apprentice fights", &[(EVE, "hit apprentice")], 24)
        .step("what it spent", &[(GOD, "stat apprentice")], 3)
        .stop()
}

/// A god lets a meteor fall on players, and none of them ever comes back: on a god who is a wolf, on somebody
/// in a fight, on somebody without a link, on a god who is in a monster, and on themselves.
fn meteors(seed: u64) -> History {
    let god = |name, trust| Save {
        trust,
        god_info: [1, -1],
        log_flags: if name == EVE { 1 << 3 } else { 0 },
        ..in_room(GUARDS, name)
    };
    // Nobody trusts a wolf, but their file as a god has to go as well.
    let mut ann = knows(god(ANN, 2), Class::Mage, &[Skill::PolymorphSelf]);
    (ann.level, ann.max_level) = ([60; 16], [60; 16]);
    (ann.points.mana, ann.points.max_mana) = (9_000, 9_000);
    let mut bob = in_room(GUARDS, BOB);
    (bob.points.hit, bob.points.max_hit) = (9_000, 9_000);
    let mut cid = in_room(GUARDS, CID);
    cid.objects = vec![key()];
    const APPLY_SPELL: i16 = 29;
    let mut shade = item(11, -1);
    shade.affects[0] = (APPLY_SPELL, AffectFlags::CONTINUAL_DARK.0 as i32);
    let mut dee = god(DEE, 10);
    dee.objects.push(shade);
    let mut glow = item(12, HELD);
    glow.affects[0] = (APPLY_SPELL, AffectFlags::CONTINUAL_LIGHT.0 as i32);
    let mut eve = god(EVE, 3);
    eve.objects.push(glow);
    // Eve came last, so what she types first is done before the meteor falls.
    let hit: (&str, Lines) = (
        "ann is hit",
        &[(DEE, "meteor propann"), (EVE, "smile"), (EVE, "look")],
    );
    // Only the player's arrival from the store can start this clock.
    let clock: (&str, Lines) = ("after the wolf", &[(DEE, "edit tele 80 3106 1")]);
    let (first, second) = if seed == SEEDS[0] {
        (clock, hit)
    } else {
        (hit, clock)
    };
    let story = History::new("meteors", seed, city)
        .player(ANN, ann, false)
        .player(BOB, bob, false)
        .player(CID, cid, false)
        .player(GOD, god(GOD, 9), false)
        .player(DEE, dee, false)
        .player(EVE, eve, false)
        .deletes(ANN)
        .deletes(BOB)
        .deletes(CID)
        .deletes(GOD)
        .deletes(DEE)
        .log_in(ANN)
        .log_in(BOB)
        .log_in(CID)
        .log_in(GOD)
        .log_in(DEE)
        .log_in(EVE)
        // It can fail, and a wolf can cast nothing.
        .step(
            "ann is a wolf",
            &[(ANN, "cast 'polymorph self' wolf"); 3],
            80,
        );
    let story = if seed == SEEDS[0] {
        story
    } else {
        // Losing the link saves the wolf. Give the waiting body the
        // darkness afterwards, so no save can take it off before it comes.
        story.hangs_up(ANN, 3).step(
            "the waiting body",
            &[
                (DEE, "goto 3"),
                (DEE, "give thing propann"),
                (DEE, "force propann hold thing"),
                (DEE, "goto 3110"),
            ],
            7,
        )
    };
    story
        .step(first.0, first.1, 4)
        .step(second.0, second.1, 4)
        .step("bob fights", &[(BOB, "hit dummy")], 6)
        .step(
            "bob is hit",
            &[(DEE, "meteor propbob"), (EVE, "smile"), (EVE, "look")],
            4,
        )
        .hangs_up(CID, 3)
        .step(
            "cid is hit",
            &[(DEE, "meteor propcid"), (EVE, "smile"), (EVE, "look")],
            4,
        )
        .step("a god is a monster", &[(GOD, "switch dummy")], 3)
        .step(
            "the god is hit",
            &[
                (DEE, "meteor propgod"),
                (EVE, "smile"),
                (EVE, "look"),
                (EVE, "who"),
            ],
            5,
        )
        .step("dee is hit", &[(DEE, "meteor propdee")], 3)
        .connects(BOB, &[BOB, "n"])
        .connects(GOD, &[GOD, "n"])
        .step("eve is alone", &[(EVE, "look"), (EVE, "who")], 30)
        .step("the room waits", &[], 84)
        .step("after the clock", &[(EVE, "look room")], 4)
        .stop()
}

/// Ann strikes with a weapon that has the same spell in it in each place for one, and a monster has a ring
/// that is a shield of poison. It strikes at Bob twenty times in each round, one blow in fifty poisons, and
/// nothing saves them from it: in 33 rounds it comes 13 times, and never once in 500,000 tellings.
///
/// Cid and Dee are in webs. Cid never gets out, and Dee does at the first try or a later one.
fn arms(seed: u64) -> History {
    fn world(label: &str) -> World {
        let ring = format!("E 1 {RING} 5 1");
        let world = city_with(label, &["M 0 545 2 3106", &ring]);
        edit(&world, "tinyworld.mob", DUMMY, |monster| {
            let own = "2 0 0 A 1\n50 20 -30 30000 1d1+0\n";
            assert!(monster.contains(own), "{monster}");
            monster.replace(own, "2 0 0 A 20\n2 1 20 30000 1d1+0\n")
        });
        edit(&world, "tinyworld.obj", RING.into(), |ring| {
            let own = "A\n12 20\n";
            assert!(ring.contains(own), "{ring}");
            let shield = MoreAffectFlags::POISONSHIELD.0;
            ring.replace(own, &format!("A\n{MORE} {shield}\n"))
        });
        world
    }
    let strong = |name, level| {
        let mut save = in_room(CAFE, name);
        (save.points.hit, save.points.max_hit) = (9_000, 9_000);
        (save.level, save.max_level) = ([level; 16], [level; 16]);
        save
    };
    let mut ann = strong(ANN, 50);
    let mut sword = Object {
        type_flag: ItemKind::Weapon.number() as u8,
        value: [0, 1, 6, 3],
        name: b"sword".to_vec(),
        ..item(7, Slot::Wielded as i16)
    };
    sword.affects = [(WEAPON_SPELL, Skill::ChillTouch.number().into()); 5];
    ann.objects = vec![sword];
    let mut bob = strong(BOB, 5);
    bob.affects = vec![Affect {
        kind: Skill::Curse.number() as i16,
        duration: 100,
        modifier: 20,
        location: SAVING_THROWS,
        bitvector: 0,
    }];
    let webbed = |name, throws| {
        let mut save = strong(name, 5);
        save.affects = vec![Affect {
            kind: Skill::Web.number() as i16,
            duration: 100,
            modifier: throws,
            location: SAVING_THROWS,
            bitvector: 0,
        }];
        save
    };
    History::new("arms", seed, world)
        .player(ANN, ann, false)
        .player(BOB, bob, false)
        .player(CID, webbed(CID, 20), false)
        .player(DEE, webbed(DEE, -20), false)
        .log_in(ANN)
        .log_in(BOB)
        .log_in(CID)
        .log_in(DEE)
        .step("two are in webs", &[(CID, "north"), (DEE, "north")], 14)
        .step("one tries on", &[(DEE, "south"); 4], 60)
        .step("bob is struck", &[(BOB, "hit dummy")], 20)
        .step("ann strikes", &[(ANN, "hit dummy")], 400)
        .step("what is left", &[(ANN, "look"), (BOB, "score")], 4)
        .stop()
}

/// A god ends the game: in twelve minutes and takes that back in the last pulse, in one minute, and then at
/// once in both ways. Meanwhile one writes, one sleeps, one is kept asleep by a spell, one is a wolf, one a
/// god in a monster, and one lies there and cannot move.
fn ends(seed: u64) -> History {
    let god = |name| Save {
        trust: if name == DEE { 9 } else { 10 },
        invis_level: if name == GOD { 10 } else { 0 },
        god_info: [1, -1],
        // Both readers ask for these notices. Only Fay can see who started it.
        log_flags: if name == GOD { 0 } else { 1 << 3 },
        ..in_room(GUARDS, name)
    };
    let under = |name, spell: Skill, location, modifier, flag: AffectFlags| Save {
        affects: vec![Affect {
            kind: spell.number() as i16,
            duration: 100,
            modifier,
            location,
            bitvector: flag.0 as i32,
        }],
        ..in_room(GUARDS, name)
    };
    let mut eve = knows(in_room(GUARDS, EVE), Class::Mage, &[Skill::PolymorphSelf]);
    (eve.level, eve.max_level) = ([60; 16], [60; 16]);
    (eve.points.mana, eve.points.max_mana) = (9_000, 9_000);
    let cid = under(CID, Skill::Sleep, 0, 0, AffectFlags::SLEEP);
    // They never throw what they need against a paralysis.
    let hal = under(HAL, Skill::Curse, 20, 100, AffectFlags(0));
    let mut bob = Save {
        objects: vec![item(1, -1)],
        ..in_room(GUARDS, BOB)
    };
    bob.points.gold = 2_000;
    let story = History::new("ends", seed, city)
        .player(ANN, in_room(BANK, ANN), false)
        .player(BOB, bob, false)
        .player(CID, cid, false)
        .player(EVE, eve, false)
        .player(HAL, hal, false)
        .player(FAY, god(FAY), false)
        .player(DEE, god(DEE), false)
        .player(GOD, god(GOD), false)
        .log_in(ANN)
        .log_in(BOB)
        .log_in(CID)
        .log_in(EVE)
        .log_in(HAL)
        .log_in(FAY)
        .log_in(DEE)
        .log_in(GOD);
    // A minute ends with the first pulse of a second. From here on it is known which one that is, and that
    // no hour begins shortly before the twelve minutes are over.
    let story = on_the_second(story, PULSES_IN_AN_HOUR.into(), 40);
    let farewell = story.next_pulse() + 12 * 60 * PULSES_PER_SECOND;
    let story = story
        .step(
            "in twelve minutes",
            &[
                (GOD, "shutdown timed 12"),
                (GOD, "events pulse affect"),
                (GOD, "events real"),
                (GOD, "shutdown timed 3"),
                (GOD, "shutdown timed"),
            ],
            60,
        )
        .step("a quarter of one later", &[(GOD, "shutdown timed")], 120)
        .step("and half of one later", &[(GOD, "shutdown timed")], 300)
        .step(
            "ten are left",
            // Whoever types nothing for so long would go to the void.
            &[
                (ANN, "look"),
                (BOB, "look"),
                (EVE, "look"),
                (HAL, "look"),
                (DEE, "look"),
            ],
            1200,
        )
        .step("five are left", &[], 960)
        .step(
            "one is left",
            &[
                (ANN, "write farewell"),
                (ANN, "look after yourselves"),
                (BOB, "sleep"),
                (EVE, "cast 'polymorph self' wolf"),
                (EVE, "cast 'polymorph self' wolf"),
                (EVE, "cast 'polymorph self' wolf"),
                (DEE, "switch dummy"),
                (GOD, "shutdown timed"),
            ],
            160,
        );
    // Whoever is paralysed is attacked, too, and a blow would have them on their feet. The rounds of a fight
    // begin with every twelfth pulse, as an hour does, and the last one is four pulses before the farewell.
    let left = farewell - story.next_pulse() - 3;
    let story = story
        .step("nearly there", &[], left as usize)
        .step("one is paralysed", &[(FAY, "cast 'paralyze' prophal")], 3)
        .step("everybody goes", &[], 1)
        .step(
            "but nobody is gone",
            // Whoever came last is heard first.
            &[
                (GOD, "shutdown timed"),
                (FAY, "shutdown cancel"),
                (BOB, "look"),
            ],
            40,
        );
    on_the_second(story, PULSES_PER_SECOND, 0)
        .step("in a minute", &[(GOD, "shutdown timed 1")], 241)
        .ends("the time has come", &[(BOB, "look")])
        .log_in(ANN)
        .log_in(BOB)
        .log_in(GOD)
        .step(
            "a letter waits",
            &[
                (BOB, "post thing propcid"),
                (GOD, "guild gm propann 2"),
                (GOD, "qcontrol activate"),
            ],
            5,
        )
        .log_in(CID)
        .step(
            "before the day away",
            &[(CID, "affects"), (ANN, "channels"), (ANN, "guild help")],
            4,
        )
        .ends_after(
            "a god starts it again",
            &[(GOD, "shutdown reboot")],
            24 * 60 * 60,
        )
        .log_in(GOD)
        .log_in(ANN)
        .log_in(CID)
        .step("the notice", &[(GOD, "goto 2638"), (GOD, "read 1")], 4)
        .step(
            "the next day",
            &[
                (ANN, "channels"),
                (ANN, "guild help"),
                (ANN, "guild list"),
                (CID, "affects"),
                (CID, "check"),
                (CID, "receive"),
                (CID, "check"),
            ],
            7,
        )
        .ends("a god stops it", &[(GOD, "shutdown")])
        .log_in(BOB)
        .log_in(CID)
        .step(
            "one delivery",
            &[(CID, "check"), (CID, "inventory"), (BOB, "inventory")],
            4,
        )
        .stop()
}

/// The next step begins so long after a second or an hour did, for the first server of a story.
fn on_the_second(story: History, every: u64, after: u64) -> History {
    let next = story.next_pulse();
    let wait = (every + after - next % every) % every;
    story.step("the second is over", &[], wait as usize)
}

/// A god ends a monster and a player with a word. Whoever it was can come back, and after a start their
/// corpse lies there again, until somebody empties it and saves.
fn slayings(seed: u64, setup: fn(&str) -> World) -> History {
    let mut ann = in_room(GUARDS, ANN);
    ann.objects = vec![item(1, -1), key()];
    ann.points.gold = 1000;
    let god = |name, trust| Save {
        trust,
        god_info: [1, -1],
        log_flags: 0,
        ..in_room(GUARDS, name)
    };
    History::new("slayings", seed, setup)
        .player(ANN, ann, false)
        .player(GOD, god(GOD, 9), false)
        .player(DEE, god(DEE, 5), false)
        .log_in(ANN)
        .log_in(GOD)
        .log_in(DEE)
        // One of the lesser gods has no power over players.
        .step(
            "a lesser god kills",
            &[
                (DEE, "kill propann"),
                (DEE, "kill the dummy"),
                (DEE, "kill dummy now"),
                (DEE, "kill dummy"),
                (DEE, "look"),
            ],
            8,
        )
        .step(
            "a god kills",
            &[
                (GOD, "kill"),
                (GOD, "kill nobody"),
                (GOD, "kill self"),
                (GOD, "kill dummy"),
                (GOD, "kill propann"),
                (GOD, "look"),
            ],
            9,
        )
        .step(
            "ann is back",
            &[(ANN, "1"), (ANN, "inventory"), (ANN, "score")],
            6,
        )
        .step("time passes", &[], 320)
        .restart()
        .log_in(GOD)
        .step(
            "her corpse is there again",
            &[
                (GOD, "look"),
                (GOD, "look in corpse"),
                (GOD, "get all corpse"),
                (GOD, "save"),
            ],
            7,
        )
        .restart_as("the copy is gone")
        .log_in(GOD)
        .step("it is not", &[(GOD, "look"), (GOD, "look in corpse")], 4)
        .stop()
}

const WALKER: i32 = 546;

/// The programs of [`gifts`]. The last one of the older kind that is for a gift runs, and no other. 59 is the
/// orc that somebody becomes with a spell. It goes as soon as it has something, whoever is in it.
const PROGRAMS_OF_GIFTS: [(&str, &str); 7] = [
    ("mobprogs/mobprog.ini", "545 dummy\n"),
    ("progs/mobprog.ini", "545 dummy\n59 orc\n"),
    (
        "mobprogs/dummy.prg",
        "\
>give_prog all
say Thank you for $o, $n.
drop $o
~
>give_prog torch
say A light, $n!
~
>bribe_prog 1
say So little.
~
>bribe_prog 100
say So much, $n?
~
>speech_prog p take a note
mpset qnum $n 17
mpset state $n 21
~
>speech_prog p still there
if mpstate($n) == 21
  if qnum($n) == 0
    mpsend here The note went with the orc.
  endif
endif
~
@
",
    ),
    (
        "progs/mobprogs/dummy.prg",
        "\
>give_prog(all, me=$t, ch=$n, it=$o) {
  SendToChar(\"You have lost \" + GetShort(it) + \".\", ch)
}
>speech_prog(still there, ch=$n) {
  %own = GetCharInRoom(\"propbob\", 3)
  SetFlags(ch, \"Home\", 3131)
  SendToChar(\"The orc lives in \" + Str(GetFlags(ch, \"Home\")) + \".\", ch)
  SendToChar(\"My own home is \" + Str(GetFlags(own, \"Home\")) + \".\", ch)
}
>speech_prog(stored, ch=$n) {
  %own = GetCharInRoom(\"propbob\", 3)
  SendToChar(\"His saved home is \" + Str(GetFlags(own, \"Home\")) + \".\", ch)
  %orc = GetCharInRoom(\"propbob\", 3131)
  SetFlags(orc, \"Home\", 0)
}
>speech_prog(nice, ch=$n) {
  if(GetNum(ch) == 28) {
    SendToRoom(\"The teacher bows out.\", 3111)
    [
    mppurge thirstdm
    ]
  }
}
",
    ),
    (
        "progs/mobprogs/orc.prg",
        "\
>give_prog(all, me=$t) {
  SendCharToRoom(me, 3131)
}
",
    ),
    ("progs/roomprog.ini", "3111 road\n"),
    (
        "progs/roomprogs/road.prg",
        "\
>speech_prog(3, useless, nice, returned, word=$m) {
  SendToRoom(\"Heard \" + word, 3111)
  if(HasObj(GetChar(\"propgod\"), 3001)) {
    SendToRoom(\"Held at \" + word, 3111)
  }
}
",
    ),
];

/// A name is heard by the zone. North of the road it also refuses the trail.
fn watch_for_hunters(world: &World) {
    let index = world.lib().join("progs/zoneprog.ini");
    let zones = fs::read_to_string(&index).unwrap();
    fs::write(index, format!("{}\n3106 hunter\n", zones.trim_end())).unwrap();
    fs::write(
        world.lib().join("progs/zoneprogs/hunter.prg"),
        "\
>track_prog(ch=$t, here=$r) {
  SendToChar(\"Somebody is looking for you.\", ch)
  if(here == 3131) {
    return 1
  }
  return 0
}
",
    )
    .unwrap();
}

/// The programs of [`programs`]: of two monsters in both languages, of an item and a room.
const PROGRAMS: [(&str, &str); 10] = [
    ("mobprogs/mobprog.ini", "545 dummy\n546 walker\n"),
    ("progs/mobprog.ini", "545 dummy\n546 walker\n"),
    ("progs/objprog.ini", "3010 bread\n"),
    ("progs/roomprog.ini", "3111 road\n"),
    (
        "mobprogs/dummy.prg",
        "\
>greet_prog 100
if ispc($n)
  say Halt, $n.
  open door
else
  say $I sees $N.
endif
~
>all_greet_prog 50
yawn
~
>speech_prog p what time
if level($n) > 5
  say Time to go, $n.
else
  say Ask me later, $n.
endif
insult $n
~
>speech_prog p show me
mpload o 3015
mpload o 3022
mpload m 546
mpsend here A cold wind blows.
mpsend around  \tA wind goes by.
mpsend char $n  \tThe wind is for you.
mpsend room $n The wind is for $n.
mpat 3131 mpsend here Somebody was here.
mpat $n say So you are $n.
mpforce $n say I am forced.
mpforce all smile
mpjunk key
~
>speech_prog p throw it out
mpjunk all
if mvar($i,blade) == 0
  mpsend char $n My sword is gone.
endif
~
>speech_prog p leave us
mpgoto 3131
say I am away.
mpgoto 3111
mptransfer propbob
mppurge walker
if mvar($i,visitor) == 0
  mpsend char $n My visitor is gone.
endif
mpset fighting self
mpkill self
~
>act_prog p smiles at you
say Why does $n smile at me?
smile $n
~
>rand_prog 30
if rand(50)
  say $r waits with me.
else
  weather
endif
~
>weather_prog all
say So late.
~
@
",
    ),
    (
        "mobprogs/walker.prg",
        "\
>entry_prog 100
say Here I am.
~
>act_prog p says
whisper $n Not so loud.
~
>spell_prog all
say What is that, $n?
~
>speech_prog p find him
mptrack propbob
~
>speech_prog p make it grow
mpquestup dummy 60
~
>speech_prog p keep it in mind
mpset state dummy 3
mpset qnum $n 43
mpset qnum $n +4294967313points
mpset state $n 13
mpset state $n +4steps
mpset state $n *-2
mpset state $n -3
mpset state $n /-5
mpset state $n /0
if mpstate($n) == 7
  if qnum($n) == 17
    mpsend char $n I remember both numbers.
  endif
endif
~
@
",
    ),
    (
        "progs/mobprogs/dummy.prg",
        "\
#define SOME 3010

>greet_prog(100, ch=$n) {
  %seen = GetVar(ch, \"seen\") + 1
  SetVar(ch, \"seen\", seen)
  [
  say Welcome, $ch. I have seen you $seen times.
  smile $ch
  ]
}

>all_greet_prog(50, ch=$n) {
  SendToRoom(\"A bell rings for \" + GetName(ch) + \".\", GetInRoom(ch))
}

>speech_prog(bread, ch=$n, buf=$s) {
  LoadObjOnChar(ch, SOME)
  [
  say You said: $buf
  tell $ch Eat.
  ]
}

>speech_prog(away, ch=$n) {
  SendCharToRoom(ch, 3131)
  [
  say Off with you.
  ]
}

>speech_prog(change, me=$t, ch=$n) {
  SendToChar(\"Born with home \" + Str(GetFlags(me, \"Home\")) + \".\", ch)
  [
  mpgoto home
  ]
  SendToChar(\"First home \" + Str(GetFlags(me, \"Home\")) + \".\", ch)
  SendToChar(\"First arrival in \" + Str(GetNum(GetInRoom(me))) + \".\", ch)
  SetFlags(me, \"Home\", 3131)
  [
  mpgoto h
  ]
  SendToChar(\"Now at home \" + Str(GetFlags(me, \"Home\")) + \".\", ch)
  SendToChar(\"Standing in \" + Str(GetNum(GetInRoom(me))) + \".\", ch)
  SetFlags(me, \"Home\", 48001)
  [
  mpgoto home
  ]
  SendToChar(\"Missing home \" + Str(GetFlags(me, \"Home\")) + \".\", ch)
  SendToChar(\"Still in \" + Str(GetNum(GetInRoom(me))) + \".\", ch)
  SetFlags(me, \"Home\", 3131)
  [
  mpgoto 3111
  ]
  SetFlags(ch, \"Hit\", 20)
  SetFlags(me, \"Mana\", 5)
  SetShort(me, \"Another slave\")
  SetWaitState(ch, 4)
  ForEachMobInRoom(\"one\", GetInRoom(me)) {
    SendToChar(\"Something changes.\", one)
  }
}

>speech_prog(count, me=$t) {
  %walker = GetCharInRoom(\"walker\", GetInRoom(me))
  if(walker) {
    SetVar(me, \"visitor\", walker)
  }
  if(HasObj(me, 3015)) {
    [
    say I have the key.
    ]
  }
  if(HasObj(me, 3022)) {
    SetVar(me, \"blade\", HasObj(me, 3022))
    [
    say I have a sword.
    ]
  }
}

>command_prog(pull, ch=$n, buf=$a) {
  SendToChar(\"You pull at \" + buf + \".\", ch)
  SetVar(ch, \"n_1\", 73)
  SetVar(ch, \"ctf_team\", \"blue\")
  SetVar(ch, \"loaf\", GetObj(\"bread\"))
  SetVar(ch, \"self\", ch)
  SetVar(ch, \"Total\", 73)
  SetVar(ch, \"Known\", 0)
  SetVar(ch, \"Parts\", 0)
  SetVar(ch, \"Sign\", 0)
  SetVar(ch, \"Spaces\", 0)
  [
  mpset var $ch ~TOTAL %10 - 4 - 1
  mpset var $ch ~Tale A Mixed Tale
  mpset var $ch ~coins 19.8
  mpset var $ch ~mark %%old
  mpset var $ch ~gap  8
  mpset var $ch ~known A Mixed Tale
  mpset var $ch ~parts 19.8
  mpset var $ch ~sign %%old
  mpset var $ch ~spaces  8
  ]
  return 1
}

>command_prog(look, ch=$n) {
  SendToChar(\"Somebody sees you look.\", ch)
  return 0
}

>rand_prog(20, ch=$r) {
  %hour = GetTime(\"hour\")
  [
  say It is $hour already, $ch.
  ]
}

>weather_prog(2, me=$t) {
  SetVar(me, \"watch\", GetTime(\"hour\"))
}

>weather_prog(3, me=$t) {
  %earlier = Str(GetVar(me, \"watch\"))
  %now = Str(GetTime(\"hour\"))
  SendToChar(\"The watch saw \" + earlier + \" then \" + now + \".\", GetChar(\"propann\"))
}

>weather_prog(100, me=$t) {
  [
  say The hour strikes.
  ]
}
",
    ),
    (
        "progs/mobprogs/walker.prg",
        "\
>entry_prog(100, me=$t) {
  %room = GetNum(GetInRoom(me))
  [
  say So this is $room.
  look
  ]
}

>speech_prog(go north, me=$t) {
  SetHuntRoom(me, 3131)
}

>speech_prog(come, me=$t, ch=$n) {
  SetHuntChar(me, ch)
}

>speech_prog(find the bread) {
  [
  mpotrack bread
  ]
}
",
    ),
    (
        "progs/objprogs/bread.prg",
        "\
>rand_prog(30, ch=$r) {
  if(ch) {
    SendToChar(\"The bread smells good.\", ch)
  }
}

>command_prog(sniff, ch=$n) {
  SendToChar(\"It is bread.\", ch)
  return 1
}

>drop_prog(100, ch=$n) {
  SendToChar(\"Crumbs fall.\", ch)
  [
  say Mind the crumbs.
  ]
}

>get_prog(100, ch=$n, me=$o) {
  SendToChar(\"You have \" + GetShort(me) + \" again.\", ch)
  if(GetShort(me) == \"a travelling loaf\") {
    SendCharToRoom(ch, 2638)
    if(GetNum(GetInRoom(ch)) == 2638) {
      SendToChar(\"The loaf brought you to the bank.\", ch)
    }
  }
}
",
    ),
    (
        "progs/roomprogs/road.prg",
        "\
>rand_prog(20, ch=$r) {
  SendToRoom(\"Leaves fall.\", 3111)
}

>speech_prog(echo, ch=$n, buf=$s) {
  SendToRoomExcept(\"The road says: \" + buf, GetInRoom(ch), ch)
}

>command_prog(knock, ch=$n) {
  if(GetName(ch) == \"propgod\") {
    SetVar(ch, \"ctf_team\", \"blue\")
  } else {
    SetVar(ch, \"ctf_team\", \"red\")
  }
  SendToChar(\"Nobody opens.\", ch)
  return 1
}

>speech_prog(clearflag, ch=$n) {
  SetVar(ch, \"ctf_team\", \"\")
}
",
    ),
];

/// The programs of [`programs_of_fights`]: of monsters in both languages, and of a ring.
const PROGRAMS_OF_FIGHTS: [(&str, &str); 20] = [
    (
        "mobprogs/mobprog.ini",
        // The old reader takes the final entry twice. Keep the mourner there.
        "545 boxer\n546 victim\n549 ghost\n550 victim\n553 welcome\n552 mourner\n",
    ),
    (
        "progs/mobprog.ini",
        "59 orc\n60 wolf\n545 boxer\n546 victim\n549 ghost\n550 victim\n551 leaver\n553 welcome\n",
    ),
    ("progs/objprog.ini", "1597 ring\n"),
    ("progs/roomprog.ini", "3106 cafe\n"),
    ("progs/zoneprog.ini", "3106 city\n33300 city\n"),
    (
        "mobprogs/mourner.prg",
        "\
>speech_prog p you have killed me, propann.
mpkill weakling
~
>speech_prog p remember me,
if position($n) == 8
  say I see you standing.
  if health($n) > 0
    say I still see some life.
  endif
endif
~
@
",
    ),
    (
        "progs/zoneprogs/city.prg",
        "\
>death_prog(ch=$n) {
  if(GetName(ch) == \"propida\") {
    SendToChar(\"After the ring I have \" + Str(GetFlags(ch, \"HP\")) + \" points.\", ch)
    if(GetFlags(ch, \"HP\") == 7) {
      SendToChar(\"The city heard the ring.\", ch)
    }
  }
  if(GetName(ch) == \"propgus\") {
    SendToChar(\"On the field I have \" + Str(GetFlags(ch, \"HP\")) + \" points.\", ch)
    if(GetFlags(ch, \"HP\") > 1) {
      SendToChar(\"I kept the wolf's strength on the field.\", ch)
    }
    SetFlags(ch, \"HP\", 7)
    if(GetFlags(ch, \"HP\") == 7) {
      SendToChar(\"The field gives me seven.\", ch)
    }
  }
  if(GetName(ch) == \"propeve\") {
    SendToChar(\"In my own body I have \" + Str(GetFlags(ch, \"HP\")) + \" points.\", ch)
    if(GetFlags(ch, \"HP\") > 1) {
      SendToChar(\"I kept the wolf's strength.\", ch)
    }
  }
  if(GetName(ch) == \"propfay\") {
    return 2
  }
  SetFlags(ch, \"Exp\", 0)
  return 1
}

>arena_prog(ch=$n) {
  if(GetName(ch) == \"propgus\") {
    if(GetFlags(ch, \"HP\") == 1) {
      SendToChar(\"I wake with one point on the field.\", ch)
    }
  }
  if(GetName(ch) == \"propeve\") {
    if(GetFlags(ch, \"HP\") == 1) {
      SendToChar(\"I wake with one point.\", ch)
    }
  }
  if(GetName(ch) != \"propdee\") {
    return 0
  }
  SendCharToRoom(ch, 3131)
  SetFlags(ch, \"Hp\", GetFlags(ch, \"MaxHP\"))
  SendToChar(\"The city sees to you.\", ch)
  DoWith(ch) {
    [
    look
    ]
  }
  return ARENA_ANSWER
}
",
    ),
    (
        "mobprogs/boxer.prg",
        "\
>health_prog 100
say Ouch, $n.
~
>fight_prog 50
say Take this, $n.
~
>speech_prog p strike them
mpkill victim
~
@
",
    ),
    (
        "progs/mobprogs/boxer.prg",
        "\
>fight_prog(50, foe=$n) {
  [
  say I see you, $foe.
  ]
}

>speech_prog(killed, ch=$n) {
  SetFlags(ch, \"HP\", 2)
}

>kill_prog(100, dead=$n) {
  [
  say That was $dead.
  mppurge victim
  ]
}
",
    ),
    (
        "mobprogs/victim.prg",
        "\
>death_prog 100
if position($i) == 8
  say You have killed me, $n.
endif
~
@
",
    ),
    (
        "progs/mobprogs/victim.prg",
        "\
>death_prog(100, foe=$n, me=$t) {
  if(GetFlags(me, \"HP\") == 2) {
    SendToChar(\"The first goodbye left two points.\", foe)
  }
  [
  say Remember me, $foe.
  ]
  SetFlags(me, \"HP\", 1)
  if(GetFlags(me, \"HP\") == 1) {
    SendToChar(\"The dying speaker counted one point.\", foe)
  }
}
",
    ),
    (
        "mobprogs/welcome.prg",
        "\
>all_greet_prog 101
say My old welcome still carries.
~
>spell_prog all
say I heard that spell.
~
@
",
    ),
    (
        "progs/mobprogs/welcome.prg",
        "\
>death_prog(100, me=$t) {
  %guest = GetChar(\"propgod\")
  SetFlags(me, \"HP\", GetFlags(me, \"MaxHP\"))
  [
  sit
  ]
  DoWith(guest) {
    [
    look victim
    cast 'armor' victim
    east
    west
    ]
  }
  [
  sleep
  ]
  DoWith(guest) {
    [
    east
    west
    ]
  }
}

>all_greet_prog(100, visitor=$n) {
  SendToChar(\"A last welcome.\", visitor)
  if(GetName(visitor) == \"propgod\") {
    [
    say I still have a voice.
    ]
  }
}
",
    ),
    (
        "mobprogs/ghost.prg",
        "\
>fight_prog 100
say Nobody strikes a ghost.
mppurge bystander
mppurge ghost
say I should be gone.
~
@
",
    ),
    (
        "progs/mobprogs/ghost.prg",
        "\
>fight_prog(100) {
  [
  say I should be gone.
  ]
}
",
    ),
    (
        "progs/mobprogs/orc.prg",
        "\
>death_prog(100, me=$t) {
  SetFlags(me, \"HP\", GetFlags(me, \"MaxHP\"))
  if(GetFlags(me, \"HP\") > 1) {
    SendToChar(\"The orc speaks at full strength.\", me)
    [
    stand
    sit
    score
    look north
    sleep
    stand
    wake
    stand
    ]
  }
}
",
    ),
    (
        "progs/mobprogs/wolf.prg",
        "\
>death_prog(100, me=$t) {
  SetFlags(me, \"HP\", GetFlags(me, \"MaxHP\"))
  if(GetFlags(me, \"HP\") > 1) {
    SendToChar(\"The wolf speaks at full strength.\", me)
  }
}
",
    ),
    (
        "progs/mobprogs/leaver.prg",
        "\
>fight_prog(100) {
  [
  say I am off.
  mpgoto 3131
  ]
}
",
    ),
    (
        "progs/objprogs/ring.prg",
        "\
>fight_prog(100, me=$n, foe=$t) {
  SendToChar(\"The ring grows warm for \" + GetName(foe) + \". Flags \" + Str(GetFlags(me, \"NPC\")) + \".\", me)
}

>remove_prog(100, me=$n) {
  if(GetName(me) == \"propida\") {
    SendToChar(\"The ring saw \" + Str(GetFlags(me, \"HP\")) + \" points.\", me)
    if(GetFlags(me, \"HP\") == 7) {
      SetShort(me, \"the last raider\")
    }
    if(GetFlags(me, \"HP\") > 1) {
      SendToChar(\"The ring heard the orc.\", me)
    }
    SetFlags(me, \"HP\", 7)
    if(GetFlags(me, \"HP\") == 7) {
      SendToChar(\"The ring gives me seven.\", me)
    }
  }
  SendToChar(\"The ring grows cold.\", me)
}
",
    ),
    (
        "progs/roomprogs/cafe.prg",
        "\
>command_prog(knock, ch=$n) {
  SendToChar(\"Nobody opens.\", ch)
  return 1
}
",
    ),
];

/// Rooms take these words, which nobody else knows.
const ONLY_FOR_A_PROGRAM: [&str; 2] = ["knock", "startq"];

/// Whatever sets a program off, as far as the server in Rust does it, in both languages. Somebody
/// comes, and a monster does; somebody says something, does something that a monster sees, and types
/// a line that a monster, an item or a room takes; an item is dropped and taken, a spell is cast at a
/// monster; the hour strikes, and chance has its rounds. The programs type commands of their own, and
/// change who and what is there.
fn programs(seed: u64) -> History {
    fn world(label: &str) -> World {
        // Nobody can load more of an item than its zone allows.
        let resets = [
            "M 0 545 1 3111",
            "M 0 546 1 3111",
            "G 1 3015 5",
            "E 1 3022 5 16",
            "O 0 3010 1 3111",
        ];
        let world = world_with(label, &resets);
        edit(&world, "tinyworld.mob", DUMMY, toughen);
        edit(&world, "tinyworld.mob", WALKER, |monster| {
            toughen(monster).replace("dummy~", "walker~")
        });
        watch_for_hunters(&world);
        for (file, text) in PROGRAMS {
            fs::write(world.lib().join(file), text).unwrap();
        }
        world
    }
    let mut ann = knows(in_room(ROAD, ANN), Class::Ranger, &[Skill::Track]);
    ann.objects = vec![item(3010, -1)];
    let bob = knows(in_room(ROAD, BOB), Class::Cleric, &[Skill::Armor]);
    let carries = |name| Save {
        objects: vec![
            Object {
                short: b"a travelling loaf".to_vec(),
                ..bread(1)
            },
            item(2, -1),
            bag(),
        ],
        ..in_room(PARK, name)
    };
    let referee = Save {
        trust: 9,
        god_info: [1, -1],
        ..in_room(ROAD, GOD)
    };
    ann.flags &= !(PlayerFlags::PKILLER.0 as i32);
    // Fay can hear a monster from the next room even while she cannot move.
    let mut fay = in_room(PARK, FAY);
    fay.affects.push(Affect {
        kind: Skill::Paralyze.number() as i16,
        duration: 1,
        location: 0,
        modifier: 0,
        bitvector: AffectFlags::PARALYSIS.0 as i32,
    });
    History::new("programs", seed, world)
        .player(FAY, fay, false)
        .player(GOD, referee, false)
        .player(CID, carries(CID), false)
        .player(HAL, carries(HAL), false)
        .player(DEE, carries(DEE), false)
        .player(ANN, ann, false)
        .player(BOB, bob, false)
        .log_in(ANN)
        .log_in(BOB)
        .step("north of here", &[(BOB, "north")], 4)
        .step("the zone refuses", &[(ANN, "hunt propbob")], 14)
        .step("the tracker kneels", &[(ANN, "track propbob")], 9)
        .step("in the park", &[(BOB, "south"), (BOB, "east")], 6)
        .step("the zone lets her", &[(ANN, "hunt propbob")], 14)
        .step("still hunting", &[(ANN, "hunt nobody"), (ANN, "look")], 4)
        .step("back on the road", &[(BOB, "west")], 4)
        .step("no longer hunting", &[(ANN, "look")], 4)
        .step(
            "they come and go",
            &[(BOB, "north"), (BOB, "south"), (ANN, "look")],
            8,
        )
        .step(
            "they talk",
            &[
                (ANN, "say give me bread"),
                (ANN, "say what time is it"),
                (BOB, "say an echo"),
                (BOB, "say change"),
                (ANN, "say away"),
                (ANN, "south"),
            ],
            14,
        )
        .step(
            "they are seen",
            &[(ANN, "smile dummy"), (BOB, "yawn"), (BOB, "insult walker")],
            14,
        )
        .step(
            "a line is taken",
            &[
                (ANN, "pull the rope"),
                (ANN, "vprint pull ~N_1~Ctf_Team:~loaf:~~:~unknown:~self"),
                (ANN, "vprint pull ~total:~TALE:~coins:~mark:~GAP"),
                (ANN, "vprint pull ~known:~parts:~sign:~spaces"),
                (ANN, "sniff"),
                (ANN, "knock"),
                (BOB, "knock twice"),
                (BOB, "look walker"),
                (ANN, "vprint calculate 1~N_1"),
                (BOB, "vprint calculate 1~N_1"),
            ],
            8,
        )
        .step(
            "a monster grows",
            &[(ANN, "say make it grow"), (ANN, "look dummy")],
            8,
        )
        .step(
            "a monster keeps a number",
            &[(ANN, "say keep it in mind")],
            8,
        )
        .step(
            "things and a spell",
            &[
                (ANN, "drop bread"),
                (ANN, "get bread"),
                (BOB, "cast 'armor' walker"),
            ],
            14,
        )
        .log_in(FAY)
        .step(
            "what only monsters can",
            &[
                (FAY, "west"),
                (BOB, "north"),
                (ANN, "say show me"),
                (ANN, "say count"),
                (ANN, "look dummy"),
                (ANN, "say throw it out"),
                (ANN, "say count"),
                (ANN, "say leave us"),
            ],
            14,
        )
        .step(
            "walker finds him",
            &[(BOB, "north"), (ANN, "say find him")],
            60,
        )
        .step(
            "walker finds bread",
            &[(BOB, "say find the bread"), (BOB, "south")],
            60,
        )
        .step("walker goes", &[(ANN, "say go north")], 60)
        .step("walker comes", &[(BOB, "north"), (ANN, "say come")], 60)
        .step("time passes", &[], 320)
        .log_in(CID)
        .step(
            "on the floor",
            &[(CID, "drop thing"), (CID, "drop bread"), (CID, "get all")],
            5,
        )
        .log_in(HAL)
        .step(
            "in the bag",
            &[
                (HAL, "put thing bag"),
                (HAL, "put bread bag"),
                (HAL, "drop bag"),
                (HAL, "get all bag"),
            ],
            7,
        )
        .log_in(DEE)
        .step(
            "the bag comes too",
            &[
                (DEE, "put thing bag"),
                (DEE, "put bread bag"),
                (DEE, "get all bag"),
            ],
            6,
        )
        // A refusal for the teams and a refusal for the god. Neither starts a fight.
        .log_in(GOD)
        .step(
            "the referee comes",
            &[(GOD, "pkill arena"), (GOD, "knock")],
            8,
        )
        .step("two colours", &[(ANN, "knock"), (ANN, "hit propgod")], 8)
        .step(
            "one colour",
            &[(ANN, "say clearflag"), (ANN, "hit propgod")],
            8,
        )
        .step(
            "the referee looks",
            &[(GOD, "stat propann"), (GOD, ""), (GOD, "")],
            8,
        )
        .stop()
}

/// Gifts to a monster, whose programs in both languages hear of them, and to two orcs. Bob is in the one
/// that is found first, and is away with his bread before the other one gets any. Both servers save him
/// with it, or else he could lose it, and Ann would not have it back.
fn gifts(seed: u64) -> History {
    fn world(label: &str) -> World {
        let world = world_with(label, &["M 0 545 1 3111", "M 0 546 1 3111", "L 0 3032 11"]);
        // Only one of the owls teaches mana. Of the two matching
        // charms, only the one with the limit makes the master's list.
        edit(&world, "tinyworld.mob", 21, |_| {
            let owl = |color| {
                format!(
                    "#21\n{color}owl~\na {color} owl~\nA {color} owl.\n~\nGrey.\n~\n\
                     3 0 0 S\n1 20 10 1d1+4 1d2+0\n10 50\n8 8 0\n"
                )
            };
            owl("red") + &owl("blue")
        });
        edit(&world, "tinyworld.obj", BAG, |_| {
            let charm = |color| {
                format!(
                    "#{BAG}\n{color}charm~\na {color} charm~\nA {color} charm.~\n~\n\
                     12 0 1\n0 0 0 0\n1 1 0\n0 0 0\nA\n12 20\n"
                )
            };
            charm("red") + &charm("blue")
        });
        edit(&world, "tinyworld.mob", DUMMY, toughen);
        edit(&world, "tinyworld.mob", WALKER, |monster| {
            toughen(monster).replace("dummy~", "orc~")
        });
        for (file, text) in PROGRAMS_OF_GIFTS {
            fs::write(world.lib().join(file), text).unwrap();
        }
        fs::create_dir_all(world.lib().join("eqlist.d/p")).unwrap();
        world
    }
    let mut ann = in_room(ROAD, ANN);
    ann.points.gold = 2000;
    // The room checks whether the god still has object 3001 during a gift.
    // Keep the other examples with Ann so the room sees only that gift.
    ann.objects = vec![
        torch(),
        bread(1),
        bread(2),
        bread(3),
        item(4, -1),
        dagger(),
        Object {
            name: b"brooch".to_vec(),
            ..item(9, HELD)
        },
        // This world's usual bag number belongs to the two charms.
        Object {
            vnum: 3_001,
            ident: 6,
            ..bag()
        },
        Object {
            owner: 6,
            name: b"talisman".to_vec(),
            short: b"a worn talisman on a thin silver chain".to_vec(),
            ..item(8, -1)
        },
    ];
    let mut bob = knows(in_room(ROAD, BOB), Class::Mage, &[Skill::PolymorphSelf]);
    (bob.points.mana, bob.points.max_mana) = (900, 900);
    // The orc wears this when the bread arrives. Its light adds hit
    // points only while worn, so the order of saving and changing shape matters.
    const APPLY_HIT: i16 = 13;
    let mut light = torch();
    light.affects[0] = (APPLY_HIT, 1_000);
    bob.objects = vec![light];
    let [_, _, _, mut god] = people([ROAD; 4]);
    god.points.exp = 0;
    god.points.gold = 0;
    god.points.moves = 100;
    god.points.max_move = 100;
    god.objects = vec![item(1, -1)];
    History::new("gifts", seed, world)
        .player(GOD, god, false)
        .player(ANN, ann, false)
        .player(BOB, bob, false)
        .log_in(ANN)
        .log_in(BOB)
        .step(
            "a monster gets something",
            &[
                (ANN, "give torch dummy"),
                (ANN, "give bread dummy"),
                (ANN, "give 150 coins dummy"),
                (ANN, "give 5 coins dummy"),
                (ANN, "give 5 coins orc"),
                (ANN, "give thing propbob"),
            ],
            9,
        )
        .step("a note on bob", &[(BOB, "say take a note")], 3)
        .step(
            "bob is an orc",
            &[(BOB, "cast 'polymorph self' orc"); 4],
            60,
        )
        .step("a note on the orc", &[(BOB, "say still there")], 3)
        // Each gift is saved, and what an orc wears is no longer worn in that.
        .step(
            "two orcs get bread",
            &[(BOB, "wear torch"), (ANN, "give 2*bread orc")],
            5,
        )
        .step(
            "one is gone with it",
            &[
                (ANN, "look"),
                (ANN, "inventory"),
                (BOB, "inventory"),
                (ANN, "say stored"),
            ],
            6,
        )
        .step("out of the orc", &[(BOB, "return")], 5)
        .log_in(GOD)
        .step(
            "a hand in a purse",
            &[(GOD, "steal coins propann"), (GOD, "gold"), (ANN, "gold")],
            6,
        )
        // A room hears both replies before the master gives the item back.
        .step("the teacher", &[(GOD, "load m 27")], 4)
        .step("a refusal", &[(GOD, "give thing hungerdm")], 4)
        .step(
            "back in hand",
            &[(GOD, "say returned"), (GOD, "inventory")],
            4,
        )
        .step("another teacher", &[(GOD, "load m 28")], 4)
        .step("a farewell", &[(GOD, "give thing thirstdm")], 4)
        .step("kept", &[(GOD, "inventory")], 4)
        // His first turn can take him to this room. He examines the armor
        // without ever taking it out of the visitor's hands.
        .step(
            "the outpost",
            &[(GOD, "goto 21277"), (GOD, "load m 21141")],
            4,
        )
        .step("the small orc", &[(GOD, "give thing lattimore")], 3)
        .step("still in hand", &[(GOD, "inventory")], 3)
        .step(
            "two owls",
            &[
                (GOD, "goto 3110"),
                (GOD, "load m redowl"),
                (GOD, "load m blueowl"),
                (GOD, "load o full redcharm"),
                (GOD, "load o full bluecharm"),
            ],
            8,
        )
        .step("the right charm", &[(GOD, "give redcharm redowl")], 3)
        .step("the other charm", &[(GOD, "give bluecharm redowl")], 3)
        .step("the other owl", &[(GOD, "give redcharm blueowl")], 3)
        .step("keeps the gift", &[(GOD, "inventory")], 2)
        .stop()
}

/// A thing of each kind that leads to another room, one behind the other: a mirror and a portal that leads
/// nowhere, a pool of stones, and a portal that leads to all pools of the astral plane.
const MIRROR: i32 = 3110;
const STONES: i32 = 30_036;
const PORTAL: i32 = 30_006;
const POOLS: i32 = 1820;

fn gateways(label: &str) -> World {
    let things = [
        (30_041, MIRROR),
        (382, MIRROR),
        (30_042, STONES),
        (383, PORTAL),
    ];
    let things = things.map(|(kind, room)| format!("O 0 {kind} 1 {room}"));
    let pools = (7600..7615).map(|kind| format!("M 0 {kind} 1 {POOLS}"));
    let resets: Vec<String> = things.into_iter().chain(pools).collect();
    let resets: Vec<&str> = resets.iter().map(String::as_str).collect();
    let world = world_with(label, &resets);
    edit(&world, "tinyworld.obj", 382, |portal| {
        assert!(portal.contains("0 0 3005 0"), "{portal}");
        portal.replace("0 0 3005 0", "0 0 99 0")
    });
    // So that no pool wanders off.
    edit(&world, "tinyworld.wld", POOLS, |room| {
        with_ways(room, "012345", &[])
    });
    world
}

/// Two go the whole way, the one behind the other, look into each pool, and leave by two of them. A third one
/// comes to the pools and eats a berry there.
fn ways_to_other_rooms(seed: u64) -> History {
    const THROUGH: [&str; 3] = ["mirror", "pool", "portal"];
    const GUARDIAN: i32 = 1011;
    let observer = Save {
        trust: 9,
        god_info: [1, -1],
        log_flags: ALL_OF_THE_LOG,
        ..in_room(GUARDIAN, HAL)
    };
    let mut ann = in_room(MIRROR, ANN);
    ann.objects = vec![key()];
    let mut cid = in_room(POOLS, CID);
    cid.objects = vec![astral_berry(1), astral_berry(2)];
    let gates = [Skill::GreaterGate, Skill::LesserGate];
    let god = Save {
        trust: 9,
        god_info: [1, -1],
        log_flags: 0,
        ..expert(GUARDS, GOD, Class::Psionicist, &gates)
    };
    let mut story = History::new("gateways", seed, gateways)
        .player(ANN, ann, false)
        .player(BOB, in_room(MIRROR, BOB), false)
        .log_in(ANN)
        .log_in(BOB)
        .step(
            "not these",
            &[
                (ANN, "look at portal"),
                (ANN, "enter portal"),
                (ANN, "enter"),
                (ANN, "enter the void"),
                (ANN, "look mirrors"),
                (ANN, "get mirror"),
            ],
            8,
        );
    for thing in THROUGH {
        let [look, examine, enter] =
            ["look at", "examine", "enter"].map(|does| format!("{does} {thing}"));
        let typed = [
            (ANN, look.as_str()),
            (BOB, &examine),
            (ANN, &enter),
            (BOB, "look"),
            (BOB, &enter),
        ];
        story = story.step(thing, &typed, 6);
    }
    let looks: Vec<String> = (1..=16)
        .map(|pool| format!("look at {pool}.pool"))
        .collect();
    let looks: Vec<(&str, &str)> = looks.iter().map(|look| (ANN, look.as_str())).collect();
    let story = story
        .step("the pools", &looks, 18)
        .player(CID, cid, false)
        .log_in(CID)
        .step(
            "a berry",
            &[
                (CID, "eat a berry"),
                (CID, "drop berry"),
                // It lies there, and that is enough.
                (CID, "eat berry"),
                (CID, "eat bread"),
                (CID, "get berry"),
                (CID, "eat berry"),
                (CID, "eat berry"),
            ],
            9,
        )
        .step(
            "one has a name",
            &[
                (BOB, "look at hades"),
                (BOB, "enter pool"),
                (ANN, "enter troy"),
            ],
            5,
        )
        .step("where they are", &[(ANN, "look"), (BOB, "look")], 3)
        .player(DEE, expert(CAFE, DEE, Class::Psionicist, &gates), false)
        .player(
            FAY,
            expert(GUARDS, FAY, Class::Psionicist, &[Skill::Scry]),
            false,
        )
        .player(GOD, god, false)
        .log_in(DEE)
        .log_in(FAY)
        .log_in(GOD);
    // Between two turns of the monsters a single end can be called by itself.
    let first = Heart::<()>::start(UnixTime((START + seed) as i64)).tick().0;
    let story = on_the_second(story, 10, 11 - first % 10)
        .step(
            "only one end",
            &[
                (GOD, "load m 29900"),
                (GOD, "look gate"),
                (GOD, "enter gate"),
            ],
            34,
        )
        .step("a god cannot be seen", &[(FAY, "scry propgod")], 3)
        .step("a window", &[(FAY, "scry propdee"); 3], 78)
        .step(
            "they stayed where they were",
            &[(FAY, "look"), (DEE, "look")],
            3,
        )
        .step("once across", &[(DEE, "lgate propfay")], 14)
        .step(
            "looks through",
            &[
                (FAY, "look at gate"),
                (FAY, "examine dimensional"),
                (FAY, "enter gate"),
                (FAY, "look"),
            ],
            6,
        )
        .step("a way back", &[(DEE, "ggate propgod")], 14)
        .step(
            "there and back",
            &[
                (DEE, "enter gate"),
                (DEE, "look gate"),
                (DEE, "enter gate"),
                (DEE, "look"),
            ],
            5,
        )
        .step("the eleventh turn", &[], 335)
        .step("a lasting gate", &[(GOD, "ggate propdee")], 335)
        .step(
            "still here",
            &[
                (GOD, "look gate"),
                (GOD, "enter gate"),
                (GOD, "enter gate"),
                (DEE, "look"),
            ],
            6,
        );
    // The remaining end cannot lead to a new monster in place of its partner.
    on_the_second(story, 10, 11 - first % 10)
        .step(
            "one end is replaced",
            &[(GOD, "purge gate"), (GOD, "load m 29900")],
            3,
        )
        .step(
            "the far end is alone",
            &[(DEE, "look gate"), (DEE, "enter gate")],
            34,
        )
        .player(HAL, observer, false)
        .player(EVE, in_room(GUARDIAN, EVE), false)
        .log_in(HAL)
        .log_in(EVE)
        .step("the guardian", &[(HAL, "load m 32200")], 2)
        .step("on the street", &[(EVE, "up"), (EVE, "stand")], 5)
        .step(
            "stones with no way out",
            &[
                (HAL, "setlog all"),
                (HAL, "goto 30036"),
                (HAL, "purge room 30006"),
                (HAL, "look at pool"),
            ],
            7,
        )
        .step(
            "the colors have no way out",
            &[
                (HAL, "goto 1820"),
                // Whatever the draw, the Hades pool has lost that exit.
                (HAL, "purge room 13776"),
                (HAL, "purge room 13759"),
                (HAL, "purge room 13760"),
                (HAL, "purge room 13757"),
                (HAL, "purge room 13762"),
                (HAL, "enter hades"),
            ],
            10,
        )
        .step(
            "a berry without the plane",
            &[
                (HAL, "purge room 7601"),
                (HAL, "load o 552"),
                (HAL, "eat berry"),
            ],
            6,
        )
        .step("after the berry", &[(HAL, "look room")], 3)
        .stop()
}

const PET_SHOP: i32 = 2631;
const MERCENARIES: i32 = 13530;
const BEAGLE: i32 = 3092;
const WOLF: i32 = 3094;
const MERCENARY: i32 = 3664;

/// Three animals wait behind the pet shop, of which the beagle does not stay where it is, and one mercenary
/// behind the other shop, who attacks whom they see. So does the one whom somebody hires, as soon as they are
/// free: gold tames nobody.
fn pets_for_sale(label: &str) -> World {
    let waits = |kind, shop| format!("M 0 {kind} 1 {}", shop + 1);
    let animals = [BEAGLE, 3093, WOLF].map(|animal| waits(animal, PET_SHOP));
    let mercenary = waits(MERCENARY, MERCENARIES);
    let resets = [&*animals[0], &animals[1], &animals[2], &mercenary];
    let world = world_with(label, &resets);
    // A god can bring either entry to the back room by name.
    edit(&world, "tinyworld.mob", DUMMY, |_| {
        let cub = |color| {
            format!(
                "#{DUMMY}\n{color}cub~\na {color} cub~\nA {color} cub.\n~\nGrey.\n~\n\
                 2 0 0 S\n1 20 10 1d1+4 1d2+0\n10 50\n8 8 0\n"
            )
        };
        cub("red") + &cub("blue")
    });
    edit(&world, "tinyworld.mob", BEAGLE, |beagle| {
        assert!(beagle.contains("\n2 0 100 A 1"), "{beagle}");
        beagle.replace("\n2 0 100 A 1", "\n0 0 100 A 1")
    });
    edit(&world, "tinyworld.mob", MERCENARY, |mercenary| {
        assert!(mercenary.contains("\n6 0 0 A 1"), "{mercenary}");
        mercenary.replace("\n6 0 0 A 1", "\n38 0 0 A 1")
    });
    edit(&world, "tinyworld.wld", PET_SHOP, |room| {
        with_ways(room, "0", &[('1', ROAD)])
    });
    edit(&world, "tinyworld.wld", MERCENARIES, |room| {
        with_ways(room, "01", &[])
    });
    world
}

/// Ann buys pets until there may be no more, and Hal, who is behind the shop, is none, and none either when
/// they are an orc. Bob has no gold for one, kills one, and learns nothing from that. Cid has work for the
/// mercenary.
fn pets(seed: u64) -> History {
    let mut ann = in_room(PET_SHOP, ANN);
    ann.points.gold = 100_000;
    ann.objects = vec![key()];
    let mut cid = in_room(MERCENARIES, CID);
    cid.points.gold = 200_000;
    let mut bob = in_room(PET_SHOP, BOB);
    bob.points.gold = 0;
    (bob.level, bob.max_level) = ([20; 16], [20; 16]);
    let hal = expert(PET_SHOP + 1, HAL, Class::Mage, &[Skill::PolymorphSelf]);
    // With the name of the wolf these are 49 letters, and 50.
    let fits = format!("buy wolf {}", "a".repeat(44));
    let too_long = format!("buy wolf {}", "b".repeat(45));
    let [_, _, _, mut god] = people([PET_SHOP; 4]);
    god.points.gold = 100_000;
    History::new("pets", seed, pets_for_sale)
        .player(ANN, ann, false)
        .player(BOB, bob, false)
        .player(CID, cid, false)
        .player(HAL, hal, false)
        .log_in(ANN)
        .log_in(BOB)
        .log_in(CID)
        .log_in(HAL)
        .step(
            "none of these",
            &[
                (ANN, "list"),
                (ANN, "buy"),
                (ANN, "buy crown"),
                (ANN, "buy prophal"),
                (ANN, &too_long),
                (ANN, "sell key"),
                (BOB, "buy wolf"),
            ],
            9,
        )
        .step(
            "three pets",
            &[
                (ANN, &fits),
                (ANN, "buy the rottweiler Rex"),
                (ANN, "look rex"),
                (ANN, "buy wolf"),
                (ANN, "buy beagle"),
                (ANN, "buy beagle"),
                (ANN, "look"),
            ],
            9,
        )
        .step(
            "they obey",
            &[
                (ANN, "group"),
                (ANN, "order rex say hello"),
                (ANN, "order followers say yes"),
            ],
            6,
        )
        .step("an orc", &[(HAL, "cast 'polymorph self' orc"); 4], 60)
        .step("no orc for sale", &[(BOB, "list"), (BOB, "buy orc")], 3)
        .step("one is dead", &[(BOB, "score"), (BOB, "kill rex")], 60)
        .step(
            "a mercenary",
            &[
                (BOB, "score"),
                (CID, "list"),
                (CID, "buy mercenary"),
                (CID, "buy mercenary"),
                (CID, "look mercenary"),
                (CID, "lose mercenary"),
            ],
            8,
        )
        .step("time passes", &[], 320)
        .step("who is left", &[(ANN, "look"), (CID, "look")], 3)
        .player(GOD, god, false)
        .log_in(GOD)
        .step(
            "two cubs",
            &[
                (GOD, "at 2632 load m redcub"),
                (GOD, "at 2632 load m bluecub"),
                (GOD, "buy redcub"),
                (GOD, "buy bluecub"),
                (GOD, "look"),
            ],
            9,
        )
        // A shared name does not make these two one kind. Ann still
        // sees a separate departure for each of the god's followers.
        .step(
            "the cubs leave",
            &[(GOD, "string c bluecub name redcub"), (GOD, "east")],
            4,
        )
        .stop()
}

/// The altar of Odin, who keeps things in the room behind it.
const ODIN: i32 = 3054;
const BREAD: i32 = 3010;
const PASTRY: i32 = 3011;

/// Odin has a loaf for Ann, which says so twice, and a pastry for nobody. At his altar somebody can speak and
/// fight here, or a wolf out of a lamp could do neither.
fn altar(label: &str) -> World {
    const SILENT_AND_PEACEFUL: &str = "\n134 1560 0\n";
    let lies = |kind| format!("O 0 {kind} 1 {}", ODIN + 1);
    let resets = [lies(BREAD), lies(PASTRY), format!("M 0 {DUMMY} 1 {ODIN}")];
    let world = world_with(label, &resets.each_ref().map(String::as_str));
    edit(&world, "tinyworld.obj", BREAD, |bread| {
        let is_for = |name| format!("E\nitem_for_{name}~\nOdin keeps it.\n~\n");
        [bread, &is_for(ANN), &is_for("PropAnn")].concat()
    });
    // Odin keeps two different gifts with the same number for a god.
    edit(&world, "tinyworld.obj", BAG, |_| {
        let bead = |color| {
            format!(
                "#{BAG}\n{color}bead~\na {color} bead~\nA {color} bead.~\n~\n\
                 12 0 1\n0 0 0 0\n1 1 0\n0 0 0\nE\nitem_for_{GOD}~\nA gift.\n~\n"
            )
        };
        bead("red") + &bead("blue")
    });
    edit(&world, "tinyworld.mob", DUMMY, toughen);
    // Two kinds that answer a lamp are berserk. Give this wolf that same flag.
    edit(&world, "tinyworld.mob", WOLF, |wolf| {
        let flags = "\n2 0 0 A 1\n";
        assert!(wolf.contains(flags), "{wolf}");
        wolf.replace(flags, &format!("\n2 {} 0 A 1\n", AffectFlags::BERSERK.0))
    });
    edit(&world, "tinyworld.wld", ODIN, |room| {
        assert!(room.contains(SILENT_AND_PEACEFUL), "{room}");
        let room = room.replace(SILENT_AND_PEACEFUL, "\n134 8 0\n");
        with_ways(&room, "0123", &[])
    });
    world
}

/// From it a wolf comes out so many times, or whoever this is.
fn lamp(number: i16, times: i32, kind: i32) -> Object {
    Object {
        vnum: 30_052,
        type_flag: 12,
        wear_flags: 1 | 16_384,
        name: b"lamp magic brass".to_vec(),
        value: [0, 0, times, kind],
        ..item(number, -1)
    }
}

/// Somebody speaks in the mayor's office just before seven. He
/// heard the command while it was six. His own first turn comes
/// too late to begin the rounds, but he has already begun.
fn at_the_office(seed: u64) -> History {
    let seed = 365 + seed;
    let start = UnixTime((START + seed) as i64);
    assert_eq!(game::calendar::Date::at(start).unwrap().hour(), 6);
    let at = Heart::<()>::start(start).tick().0;
    let hour = u64::from(PULSES_IN_AN_HOUR);
    let story = with(
        History::new("the office", seed, empty_world),
        people([3138, 3137, 3137, 3138]),
    )
    .log_in(ANN)
    .log_in(BOB)
    .log_in(GOD);
    // The last tick of monsters in the hour is ten pulses before
    // the next one. Nobody has another turn until the hour changes.
    on_the_second(story, hour, hour - at - 6)
        .step("a mayor asleep", &[(GOD, "load m 3143")], 2)
        .step("before seven", &[(ANN, "say the office is open")], 3)
        .step("the mayor goes west", &[], 90)
        .stop()
}

/// Ann prays until she has no gold left, and nobody hears Bob. Then a wolf comes out of her lamp twice, and she
/// calls it back out of a fight. Bob has a lamp with nobody in it.
fn wishes(seed: u64) -> History {
    let [_, _, _, god] = people([ODIN; 4]);
    let mut ann = in_room(ODIN, ANN);
    ann.points.gold = 30;
    ann.objects = vec![key(), lamp(1, 2, WOLF)];
    let mut bob = in_room(ODIN, BOB);
    bob.objects = vec![lamp(2, 1, 32_767)];
    History::new("wishes", seed, altar)
        .player(ANN, ann, false)
        .player(BOB, bob, false)
        .log_in(ANN)
        .log_in(BOB)
        .step(
            "prayers",
            &[
                (BOB, "pray"),
                (ANN, "pray"),
                (ANN, "score"),
                (ANN, "pray for bread"),
                (ANN, "score"),
                (ANN, "look"),
            ],
            8,
        )
        .step(
            "nobody comes",
            &[
                // It has to be worn, and called by its name.
                (ANN, "rub lamp"),
                (ANN, "hold lamp"),
                (ANN, "rub key"),
                (ANN, "rub"),
                (BOB, "hold lamp"),
                (BOB, "rub lamp"),
                (BOB, "rub lamp"),
                (BOB, "remove lamp"),
            ],
            9,
        )
        .step(
            "a wolf",
            &[
                (ANN, "rub lamp"),
                (ANN, "look"),
                (ANN, "rub brass"),
                (ANN, "order wolf say yes"),
                (ANN, "order wolf kill dummy"),
                (ANN, "look"),
            ],
            14,
        )
        .step(
            "it goes back",
            &[
                (ANN, "remove lamp"),
                (ANN, "look"),
                (ANN, "remove lamp"),
                (ANN, "hold lamp"),
                (ANN, "rub lamp"),
                (ANN, "remove all"),
                (ANN, "hold lamp"),
                (ANN, "remove lamp"),
                (ANN, "hold lamp"),
                (ANN, "rub lamp"),
                (ANN, "remove lamp"),
            ],
            14,
        )
        .step("time passes", &[], 320)
        .player(GOD, god, false)
        .log_in(GOD)
        .step(
            "a monster speaks",
            &[(GOD, "force dummy say once before")],
            3,
        )
        .step(
            "two beads",
            &[
                (GOD, "load o full redbead"),
                (GOD, "load o full bluebead"),
                (GOD, "at 3055 drop redbead"),
                (GOD, "at 3055 drop bluebead"),
                (GOD, "pray"),
            ],
            9,
        )
        .step("the tormentor", &[(GOD, "load m 3")], 2)
        .step(
            "who speaks now",
            &[(GOD, "force dummy say once after"), (BOB, "say still here")],
            4,
        )
        .stop()
}

/// Ann hears one announcement per round. There are four rounds per game
/// hour. The interval from pulse 240 to the next hour is the short one.
fn rounds(record: &Record, steps: &[&str], words: &[&str]) {
    let when = |word: &str| {
        let mut times = record.observed.iter().filter_map(|(at, result)| {
            if at.who != ANN || !steps.contains(&at.step_name.as_str()) {
                return None;
            }
            let Ok(Value::Text(text)) = result else {
                return None;
            };
            String::from_utf8_lossy(text)
                .contains(word)
                .then_some(at.pulse)
        });
        let pulse = times.next().unwrap_or_else(|| panic!("missing {word}"));
        assert!(times.next().is_none(), "repeated {word}");
        pulse
    };
    let times: Vec<_> = words.iter().map(|word| when(word)).collect();
    let elapsed: Vec<_> = times
        .windows(2)
        .map(|pair| pair[1].saturating_sub(pair[0]))
        .collect();
    let cycle = [80, 80, 80, 60, 80, 80, 80];
    let mut rotations = cycle.windows(elapsed.len());
    assert!(
        rotations.any(|part| part == elapsed.as_slice()),
        "rounds at {times:?}"
    );
}

/// So many pulses has a round of the auction, and one more.
const ROUND: usize = 81;

/// They hear the auctioneer, and whoever tells of a vote.
fn hears_all(name: &str) -> Save {
    Save {
        channels: 0,
        ..in_room(GUARDS, name)
    }
}

/// Ann sells and Bob and Cid bid in front of a god. A grocer keeps what nobody wants. The sale
/// can go to a player in the game or at the menu. Nobody may bid, the last bidder or seller may
/// lose their connection, a god may stop the sale, a monster may remove the item, or the game may end.
fn auction(seed: u64) -> History {
    let mut ann = hears_all(ANN);
    let old = |name: &str, number| Object {
        name: name.into(),
        level: 40,
        ..item(number, -1)
    };
    let ghostly = Object {
        name: b"ghostly".to_vec(),
        extra_flags: 0,
        ..item(9, -1)
    };
    ann.objects = vec![
        Object {
            name: b"key".to_vec(),
            ..key()
        },
        item(1, -1),
        old("ancient", 2),
        item(3, -1),
        item(4, -1),
        item(5, -1),
        item(6, -1),
        item(7, -1),
        item(8, -1),
        ghostly,
    ];
    let with_gold = |name, gold| {
        let mut save = hears_all(name);
        save.points.gold = gold;
        save
    };
    let mut cid = knows(with_gold(CID, 5_000), Class::Shifter, &[Skill::Melt]);
    (cid.level, cid.max_level) = ([60; 16], [60; 16]);
    (cid.points.hit, cid.points.mana) = (50, 900);
    let god = Save {
        trust: 9,
        god_info: [1, -1],
        log_flags: 0,
        ..with_gold(GOD, 0)
    };
    let world = |label: &str| {
        let w = city_with(label, &["M 0 3002 1 3010"]);
        let lists = w.lib().join("eqlist.d/p");
        fs::create_dir_all(&lists).unwrap();
        fs::write(lists.join(ANN), b"the old list\n").unwrap();
        // A later save under the original name would hide a stale list.
        let other = w.lib().join("eqlist.d/a");
        fs::create_dir_all(&other).unwrap();
        fs::write(other.join("azalea"), b"a stale list\n").unwrap();
        w
    };
    let fellow = Save {
        trust: 3,
        god_info: [1, -1],
        log_flags: 0,
        ..with_gold(DEE, 1_000)
    };
    // A description uses sstr. IS_WRITING checks str, so a god still sees
    // the auctioneer while editing it.
    let (begin, end): (Lines, Lines) = if seed == SEEDS[0] {
        (&[], &[])
    } else {
        (&[(DEE, "2")], &[(DEE, "@")])
    };
    History::new("auction", seed, world)
        .player(DEE, fellow, false)
        .player(ANN, ann, false)
        .player(BOB, with_gold(BOB, 5_000), false)
        .player(CID, cid, false)
        .player(GOD, god, false)
        .log_in(GOD)
        .log_in(ANN)
        .log_in(BOB)
        .step(
            "nothing is for sale",
            &[
                (ANN, "auction"),
                (ANN, "auction help"),
                (ANN, "auction stop"),
                (ANN, "auction sword"),
                (ANN, "auction key 10"),
                (ANN, "auction thing -1"),
                (ANN, "auction thing 2147483548"),
                (BOB, "auction bid 500"),
                (BOB, "auction deaf"),
                (GOD, "auction help"),
                (GOD, "auction stop"),
                (GOD, "pkill arena"),
            ],
            10,
        )
        .step("something is for sale", &[(ANN, "auction thing 100")], 2)
        // One comes in from the menu, another comes back to the same body.
        // Neither hears what was offered before they came.
        .log_in(CID)
        .hangs_up(GOD, 2)
        .connects(GOD, &[GOD, PASSWORD])
        .step(
            "a sale",
            &[
                (GOD, "pkill clan"),
                (ANN, "auction"),
                (ANN, "auction thing 100"),
                (ANN, "auction key"),
                (ANN, "auction bid 500"),
                (ANN, "inventory"),
                (ANN, "quit"),
                (BOB, "auction listen"),
                (BOB, "auction bid"),
                (BOB, "auction bid the 900"),
                (BOB, "auction bid 199"),
                (BOB, "auction bid -500"),
                (BOB, "auction bid 5001"),
                (BOB, "auction bid 200"),
                (BOB, "auction"),
                (BOB, "gold"),
                (BOB, "quit"),
            ],
            20,
        )
        .step(
            "more is bid",
            &[
                // One line from each player per pulse. On the second pulse
                // the seller already has the new name and still cannot bid.
                (GOD, "string char propann name Azalea"),
                (GOD, "string char azalea name Two words"),
                (GOD, "string char azalea name Propbob"),
                (GOD, "string char azalea name Propann"),
                (ANN, "gold"),
                (ANN, "auction bid 600"),
                (CID, "auction bid 299"),
                (CID, "auction bid 300"),
                (CID, "auction bid 400"),
                (CID, "gold"),
                (BOB, "gold"),
            ],
            9,
        )
        .step("it is sold", &[], 4 * ROUND)
        .step(
            "each has something",
            &[(ANN, "gold"), (CID, "inventory"), (CID, "gold")],
            4,
        )
        .step("something old", &[(ANN, "auction ancient")], 2)
        .step("only for the strong", &[(BOB, "auction bid 100")], 2)
        .step("nobody wants it", &[], 4 * ROUND)
        .step("another sale", &[(ANN, "auction thing")], 2)
        .step("bob bids", &[(BOB, "auction bid 1000")], 2)
        .step(
            "a god stops it",
            &[(GOD, "auction stop"), (GOD, "inventory"), (BOB, "gold")],
            4,
        )
        .step("a sale without a buyer", &[(ANN, "auction thing 7")], 2)
        .step("bob buys", &[(BOB, "auction bid 1000")], 2)
        .hangs_up(BOB, 5)
        .step(
            "the bidder is gone",
            &[(ANN, "inventory"), (ANN, "gold")],
            3,
        )
        .log_in(BOB)
        .step(
            "a sale without a seller",
            &[(ANN, "auction thing 7"), (BOB, "gold")],
            2,
        )
        .step("bob bids again", &[(BOB, "auction bid 500")], 2)
        .hangs_up(ANN, 5)
        .step("the seller is gone", &[(BOB, "gold")], 2)
        .log_in(ANN)
        // A pool cannot bid. The sale follows the player through the change of body
        // and through death, when they have only their save and a place at the menu.
        .step("a sale to a pool", &[(ANN, "auction thing 7")], 2)
        .step("cid bids", &[(CID, "auction bid 500"), (CID, "gold")], 3)
        .step("cid melts", &[(CID, "melt"), (CID, "melt")], 60)
        .step("a pool is slain", &[(GOD, "kill pool")], 2)
        .step("a pool has died", &[(GOD, "look")], 4 * ROUND)
        .step(
            "what the dead have bought",
            &[(CID, "1"), (CID, "inventory"), (CID, "gold")],
            5,
        )
        .step("a ghostly sale", &[(ANN, "auction ghostly 7")], 2)
        .step(
            "the auctioneer has it",
            &[
                (BOB, "auction bid 200"),
                (ANN, "where ghostly"),
                (GOD, "where ghostly"),
                (GOD, "stat ghostly"),
            ],
            4,
        )
        .step(
            "a monster removes it",
            &[(GOD, "force dummy mppurge ghostly")],
            3,
        )
        .step("the money is back", &[(BOB, "gold")], 2)
        .step("a sale to bob", &[(ANN, "auction thing 7")], 2)
        .step("the refundable bid", &[(BOB, "auction bid 300")], 2)
        .step("bob is slain", &[(GOD, "kill propbob")], 3)
        .step("paid at the menu", &[(GOD, "auction stop")], 3)
        .step("the coins remain", &[(BOB, "1"), (BOB, "gold")], 5)
        .log_in(DEE)
        .step("a sale to a god", &[(ANN, "auction thing 7")], 2)
        .step("a god bids", &[(DEE, "auction bid 500")], 3)
        .step("a god is slain", &[(GOD, "kill propdee")], 3)
        .step("a description", begin, 2)
        .step("sold at the menu", &[], 4 * ROUND)
        .step("done writing", end, 2)
        .step("what a god receives", &[(DEE, "1"), (DEE, "inventory")], 5)
        // The extra copy of a god moves too. Neither the old list nor a
        // spare copy under the temporary name may remain when the game ends.
        .step(
            "the last sale",
            &[
                (ANN, "auction thing 7"),
                (GOD, "string char propdee name Apropknot"),
                (GOD, "string char apropknot name Propdee"),
            ],
            2,
        )
        .step("the game ends", &[(BOB, "auction bid 200")], 2)
        .stop()
}

/// Three sell to each other in any order, and leave, lose the link, die and come back meanwhile, also as a sale
/// ends.
fn any_sales(seed: u64) -> History {
    const THREE: [&str; 3] = [ANN, BOB, CID];
    let g = &mut Source::new(seed, 30);
    let world = |label: &str| city_with(label, &["M 0 3002 1 3010"]);
    let mut story = History::new("sales", seed, world);
    for (n, name) in THREE.into_iter().enumerate() {
        let mut save = hears_all(name);
        save.points.gold = 4_000;
        save.objects = (1..=4).map(|one| item((10 * n + one) as i16, -1)).collect();
        story = story.player(name, save, false);
    }
    let god = Save {
        trust: 9,
        god_info: [1, -1],
        log_flags: 0,
        ..hears_all(GOD)
    };
    story = story.player(GOD, god, false).log_in(GOD);
    for name in THREE {
        story = story.log_in(name);
    }
    // Reach each ending in both histories, then let all three take their
    // chances. The winner of the first sale puts the purchase up again.
    let [first, second, third] = if seed == SEEDS[0] {
        THREE
    } else {
        [CID, ANN, BOB]
    };
    story = story
        .step("first offer", &[(first, "auction thing 100")], 2)
        .step("first purchase", &[(second, "auction bid 200")], 4 * ROUND)
        .step("no takers", &[(second, "auction thing 100")], 4 * ROUND)
        .step("third offers", &[(third, "auction thing 100")], 2)
        .step("first bids", &[(first, "auction bid 300")], 2)
        .hangs_up(first, 5)
        .log_in(first)
        .step("third offers again", &[(third, "auction thing 100")], 2)
        .step("second bids", &[(second, "auction bid 400")], 2)
        .hangs_up(third, 5)
        .log_in(third)
        .step("second offers", &[(second, "auction thing 100")], 2)
        .step("third bids", &[(third, "auction bid 500")], 2)
        .step("confiscated", &[(GOD, "auction stop")], 3);
    let mut has_link = [true; 3];
    for step in 0..70 {
        let n: usize = g.int(0..3);
        let who = THREE[n];
        if !has_link[n] {
            has_link[n] = true;
            story = story.log_in(who);
            continue;
        }
        let bid = format!("auction bid {}", 100 * g.int(1..12));
        let does = match g.int(0..20) {
            0..=4 => (who, format!("auction thing {}", 50 * g.int(0..4))),
            5..=10 => (who, bid),
            11 | 12 => (who, "quit".to_owned()),
            // In the game that is nothing, and at the menu the way back.
            13..=15 => (who, "1".to_owned()),
            // They may be at the menu, and then this finds nobody.
            16 => (GOD, format!("kill 1.{who}")),
            17 => (GOD, "auction stop".to_owned()),
            _ => {
                has_link[n] = false;
                story = story.hangs_up(who, 2);
                continue;
            }
        };
        let pulses = [2, 2, 2, ROUND, 4 * ROUND][g.int(0..5usize)];
        story = story.step(&step.to_string(), &[(does.0, &does.1)], pulses);
    }
    story.stop()
}

/// A god has two nominated, and then one of them alone. Each has a vote, and there is a tie.
fn vote(seed: u64) -> History {
    let god = |name| Save {
        trust: 9,
        god_info: [1, -1],
        log_flags: 0,
        ..hears_all(name)
    };
    let nominated = [
        (GOD, "nominate propann"),
        (GOD, "nominate propbob"),
        (GOD, "vote start"),
    ];
    let both = [
        (ANN, "vote propbob"),
        (BOB, "vote propbob"),
        (BOB, "vote propann"),
    ];
    let mut ann = hears_all(ANN);
    ann.objects = vec![key()];
    // What Bob carries is read again when the game awards the point at the menu.
    let mut bob = hears_all(BOB);
    bob.objects = vec![item(1, -1), item(2, -1)];
    History::new("vote", seed, city)
        .player(ANN, ann, false)
        .player(BOB, bob, false)
        .player(GOD, god(GOD), false)
        .log_in(GOD)
        .log_in(ANN)
        .log_in(BOB)
        .step(
            "nobody is nominated",
            &[
                (GOD, "vote"),
                (GOD, "vote start"),
                (GOD, "vote stop"),
                (GOD, "vote clear"),
                (GOD, "vote help"),
                (GOD, "nominate"),
                (GOD, "nominate propgus"),
                (GOD, "nominate dummy"),
                (ANN, "nominate"),
                (ANN, "vote"),
                (ANN, "vote help"),
                (ANN, "vote start"),
                (ANN, "vote propbob"),
            ],
            9,
        )
        .step("two are nominated", &nominated, 6)
        .step("a tie", &both, 4)
        .step(
            "all have voted",
            &[
                (GOD, "vote"),
                (GOD, "vote start"),
                (GOD, "vote clear"),
                (GOD, "vote propgod"),
                (GOD, "vote propann the great"),
                (GOD, "nominate propann"),
                (GOD, "vote stop"),
                (ANN, "vote"),
                (ANN, "vote propbob"),
                (BOB, "vote propbob"),
            ],
            24,
        )
        .step("two are nominated again", &nominated, 6)
        .step("another tie", &both, 4)
        .step("chance decides", &[], 6 * ROUND)
        .step("and a third time", &nominated, 6)
        .step("bob leads", &[both[0], (BOB, "points")], 4)
        .step("bob goes to the menu", &[(BOB, "quit")], 4)
        .step(
            "bob can still win",
            &[(GOD, "vote propbob"), (GOD, "vote")],
            3,
        )
        .step("bob wins", &[], 6 * ROUND)
        .step(
            "bob is back",
            &[(BOB, "1"), (BOB, "points"), (BOB, "score")],
            4,
        )
        .step("only bob", &nominated[1..], 6)
        .step("ann votes for bob", &both[..1], 3)
        .hangs_up(BOB, 6 * ROUND)
        // Losing the link leaves a body. A purge removes the body too.
        .step("ann is nominated", &[nominated[0], nominated[2]], 6)
        .step("ann is gone", &[(GOD, "purge propann")], 6 * ROUND)
        .stop()
}

/// Something breaks in the server. Everybody in the game has a new save beside their last one: whoever
/// plays, whoever has lost their link, and a god. Whoever is at the menu has none.
fn crash(seed: u64) -> History {
    let story = History::new("crash", seed, city);
    with(story, people([GUARDS, PARK, GONE, GUARDS]))
        .log_in(ANN)
        .log_in(BOB)
        .log_in(GOD)
        .connects(CID, &[CID, PASSWORD, ""])
        .step(
            "they walk",
            &[(ANN, "open door"), (BOB, "west"), (ANN, "rumor hear me")],
            9,
        )
        .hangs_up(BOB, 5)
        .step("time passes", &[], 45)
        .crash()
}

/// Everyone gets their own pack. A lost connection leaves the player at the
/// table, but changing rooms, even to the same room, gives up the seat.
fn blackjack(seed: u64) -> History {
    const ROOM: i32 = 2629;
    const APPLY_SPELL: i16 = 29;
    fn with_a_view(label: &str) -> World {
        let world = empty_world(label);
        edit(&world, "tinyworld.wld", ROOM, |room| {
            with_ways(room, "1", &[('1', BANK)])
        });
        edit(&world, "tinyworld.wld", BANK, |room| {
            room.replacen('\n', "\nBeyond the table. ", 1)
        });
        world
    }
    let mut lens = item(1, HELD);
    let sight = AffectFlags::SCRYING.0 | AffectFlags::TRUE_SIGHT.0;
    lens.affects[0] = (APPLY_SPELL, sight as i32);
    let [mut ann, mut bob, mut cid, god] = people([ROOM; 4]);
    ann.points.gold = i32::MAX;
    ann.points.bank = 0;
    bob.objects = vec![lens];
    bob.points.gold = 10_000;
    cid.points.gold = 99;
    let mut story = with(
        History::new("blackjack", seed, with_a_view),
        [ann, bob, cid, god],
    );
    for name in [DEE, EVE, FAY, GUS, HAL, IDA, JAN] {
        story = story.player(name, in_room(ROOM, name), false);
    }
    for name in [GOD, ANN, BOB, CID, DEE, EVE, FAY, GUS, HAL, IDA, JAN] {
        story = story.log_in(name);
    }
    let mut story = story
        .step(
            "before play",
            &[
                (GOD, "world"),
                (ANN, "bet 100"),
                (BOB, "hit"),
                (CID, "kill"),
            ],
            4,
        )
        .step(
            "first seats",
            &[(ANN, "sit"), (BOB, "sit"), (CID, "sit")],
            4,
        );
    for name in [DEE, EVE, FAY, GUS, HAL, IDA, JAN] {
        story = story.step("more seats", &[(name, "sit")], 2);
    }
    let mut story = story
        .step(
            "no room",
            &[(GOD, "sit"), (ANN, "sit"), (CID, "bet 100")],
            4,
        )
        .step(
            "before a wager",
            &[
                (ANN, "peek"),
                (ANN, "stay"),
                (ANN, "hit"),
                (ANN, "bet"),
                (ANN, "bet no"),
                (ANN, "bet -1"),
                (ANN, "bet 99"),
                (ANN, "bet 10001"),
            ],
            10,
        )
        // Four aces in one pack. By the fifth attempt there must be a hand
        // still in play, even if four rounds ended on the deal.
        .step("a hand", &[(BOB, "bet +101coins"); 5], 7)
        .step("the same hand", &[(BOB, "look east"), (BOB, "peek")], 4)
        .hangs_up(BOB, 4)
        .step("still full", &[(GOD, "sit")], 3)
        .log_in(BOB)
        .step(
            "on return",
            &[(BOB, "peek"), (BOB, "bet 100"), (BOB, "hit"), (BOB, "stay")],
            6,
        );
    // At least 32 cards have gone by the start of the ninth round.
    // Give the dealer a turn even when drawing a third card would bust.
    // Of the first five deals at least one must have no opening blackjack.
    for round in 0..9 {
        story = story
            .step(
                "another round",
                &[
                    (ANN, "bet 101"),
                    (ANN, "peek"),
                    (ANN, if round < 5 { "peek" } else { "hit" }),
                    (ANN, "stay"),
                    (ANN, "points"),
                    (ANN, "save"),
                ],
                8,
            )
            .step("the bank", &[(GOD, "world")], 3);
    }
    story
        .step("leaves and returns", &[(GOD, "transfer propann")], 3)
        .step("no chair", &[(ANN, "peek"), (GOD, "sit")], 4)
        // The transfer ended Ann's visit. She is still sitting, and a god hears of the empty seat.
        .step("another sits", &[(ANN, "sit"), (ANN, "stand")], 4)
        .step("rests", &[(GOD, "rest")], 3)
        .step(
            "sleeps",
            &[(ANN, "sit"), (ANN, "sleep"), (ANN, "wake"), (ANN, "stand")],
            6,
        )
        .step("full again", &[(ANN, "sit")], 3)
        .step("the last chair", &[(GOD, "sit")], 3)
        .step("who leaves", &[(CID, "quit")], 4)
        .step("after quitting", &[(GOD, "sit")], 3)
        .player(IVY, in_room(ROOM, IVY), false)
        .log_in(IVY)
        .hangs_up(DEE, 4)
        .step("the seat waits", &[(IVY, "sit")], 3)
        .step("a god takes Dee out", &[(GOD, "purge propdee")], 4)
        .step("the seat is free", &[(IVY, "sit")], 3)
        .step("stands", &[(BOB, "stand"), (GOD, "stand")], 4)
        .step("away", &[(GOD, "goto 2638"), (GOD, "transfer propbob")], 5)
        .step("outside", &[(BOB, "peek")], 3)
        .step("saved", &[(ANN, "save"), (BOB, "save"), (GOD, "world")], 6)
        .stop()
}

/// Nobody types anything for so long that they are taken to the void, and learn there. One is in the middle
/// of a message for a board, one has lost their link, and a god does not count as idle. It takes hours of
/// the game, so plants grow as well.
fn waiting(seed: u64) -> History {
    const HOUR: usize = 300;
    let story = History::new("waiting", seed, city);
    // When Bob returns from the Void his darkness meets the light
    // of a god who has come to the park in the meantime.
    const APPLY_SPELL: i16 = 29;
    let [ann, mut bob, cid, mut god] = people([BANK, PARK, GONE, GUARDS]);
    let mut shade = item(11, HELD);
    shade.affects[0] = (APPLY_SPELL, AffectFlags::CONTINUAL_DARK.0 as i32);
    bob.objects.push(shade);
    let mut glow = item(12, HELD);
    glow.affects[0] = (APPLY_SPELL, AffectFlags::CONTINUAL_LIGHT.0 as i32);
    god.objects.push(glow);
    let story = with(story, [ann, bob, cid, god])
        .log_in(ANN)
        .log_in(BOB)
        .log_in(GOD)
        .step(
            "one stays, one goes",
            &[(ANN, "write for later"), (ANN, "look up"), (BOB, "look")],
            4,
        )
        .hangs_up(BOB, 5);
    let hours = (0..19).fold(story, |story, _| story.step("an hour", &[], HOUR));
    hours
        .step(
            "a god looks who waits",
            &[(GOD, "who -i"), (GOD, "world")],
            4,
        )
        .step(
            "in the void",
            &[
                (ANN, "look"),
                (GOD, "look"),
                (ANN, "say me"),
                (GOD, "goto 3112"),
            ],
            5,
        )
        .log_in(BOB)
        .step(
            "where they were",
            &[(BOB, "look"), (BOB, "points"), (GOD, "world")],
            5,
        )
        // This time both rooms are gone. Only one number gets another room.
        .step(
            "rooms for the night",
            &[
                (GOD, "create 40000 40001"),
                (GOD, "goto 40000"),
                (GOD, "transfer propann"),
                (GOD, "goto 40001"),
                (GOD, "transfer propbob"),
                (GOD, "goto 3110"),
                (GOD, "@set timer propann 8"),
                (GOD, "@set timer propbob 8"),
            ],
            10,
        )
        .step("both go to limbo", &[], HOUR)
        .hangs_up(ANN, 4)
        .hangs_up(BOB, 4)
        .step(
            "one number gets a new room",
            &[
                (GOD, "purge room 40000 40001"),
                (GOD, "create 40001 40001"),
                (GOD, "at 40001 edit name The new court"),
                (GOD, "at 40001 edit tele 20 3106 1"),
            ],
            7,
        )
        .connects(ANN, &[ANN, PASSWORD])
        .connects(BOB, &[BOB, PASSWORD])
        .step(
            "the old numbers",
            &[(ANN, "look room"), (BOB, "look room")],
            4,
        )
        .step("the new clock", &[], 21)
        .step(
            "after the court",
            &[(ANN, "look room"), (BOB, "look room")],
            4,
        )
        // The ship has left. Only its room number matters for this sweep.
        .step(
            "no limbo or temple",
            &[
                (GOD, "purge room 1"),
                (GOD, "purge room 3005"),
                (GOD, "purge room 525"),
                (GOD, "create 525 525"),
                (GOD, "teleport propann 3110"),
                (GOD, "teleport propbob 525"),
                (GOD, "@set timer propann 8"),
            ],
            10,
        )
        .step("the ship is gone", &[], HOUR)
        .step("neither room", &[(ANN, "look room"), (BOB, "look room")], 4)
        .stop()
}

/// The city, with a monster in it that stands. Whoever is in one that sits cannot come back before they
/// stand up, which the server in Rust does not do yet. A drunk follows the hunter and obeys.
fn city_of_gods(label: &str) -> World {
    // There may be two pastries, and one lies where nobody comes.
    let world = city_with(label, &["C 1 3064 1 2", &format!("O 0 3011 2 {FOUNTAIN}")]);
    let folder = world.lib().join("world");
    fs::create_dir_all(folder.join("watch.bak")).unwrap();
    let skipped = "#40000\nSkipped~\nquiet~\n148 0 0\nD1\n~\n~\n1 0 40001\nS\n";
    let next = "#40003\nThird room~\nQuiet~\n148 0 0\nS\n";
    let last = "#40004\nFourth room~\nQuiet~\n148 0 0\nS\n";
    fs::create_dir_all(folder.join("archive")).unwrap();
    fs::write(folder.join("workshop"), [skipped, next, last].concat()).unwrap();
    fs::write(folder.join("archive/floor"), [next, last].concat()).unwrap();
    fs::write(folder.join("Propgod"), next).unwrap();
    let wrong = "#40003\nWrong~\nQuiet~\n148 0 0\nS\n";
    fs::write(
        folder.join("torn"),
        [wrong, &last[..last.len() - 2]].concat(),
    )
    .unwrap();
    fs::write(folder.join("watch"), b"keep this\n").unwrap();
    fs::write(folder.join("area"), b"earlier\n").unwrap();
    fs::write(folder.join("area.tmp"), b"another area\n").unwrap();
    fs::create_dir_all(world.lib().join("zone")).unwrap();
    let area = world.lib().join("zone");
    fs::write(area.join("sketch.zon.tmp"), b"neighbour\n").unwrap();
    fs::write(area.join(".building 0"), b"unchanged\n").unwrap();
    edit(&world, "tinyworld.wld", 399, |room| {
        room.replace("Coding Changes Room~", &format!("{}~", "W".repeat(300)))
            .replace("0 -1 3054", "1 -1 3054")
    });
    edit(&world, "tinyworld.mob", DUMMY, |monster| {
        let (sits, stands) = ("\n6 6 5 ", "\n8 8 5 ");
        assert!(monster.contains(sits), "{monster}");
        monster.replace(sits, stands)
    });
    world
}

fn give_room_script(world: &World, room: i32, name: &str, body: &str) {
    let index = world.lib().join("progs/roomprog.ini");
    let before = fs::read_to_string(&index).unwrap();
    fs::write(index, format!("{}\n{room} {name}\n", before.trim_end())).unwrap();
    fs::write(
        world.lib().join(format!("progs/roomprogs/{name}.prg")),
        body,
    )
    .unwrap();
}

/// Each line follows the last, including the lines of the other writer.
fn editing_a_room(mut story: History) -> History {
    let edit = "edit";
    let ends = "a room text ends";
    for (name, who, line) in [
        (edit, EVE, "at 40006 edit extra bell rope"),
        (edit, EVE, "look without sound."),
        (edit, GOD, "at 40006 look bell"),
        (edit, GOD, "at 40006 edit extra Bell Rope"),
        (edit, GOD, "look with sound.@"),
        (edit, EVE, "at 40006 look bell"),
        (edit, GOD, "at 40006 edit exit up 40007"),
        // The editor can leave a real, blank string. Reading it back
        // from the room file makes an empty exit field absent again.
        ("blank door", GOD, "at 40006 edit exit up 40007 3 -1"),
        ("door keyword answers", GOD, "@"),
        ("blank door", EVE, "at 40006 edit exdsc up"),
        ("door description answers", EVE, "@"),
        ("blank door", GOD, "at 40006 look up"),
        ("blank door", GOD, "at 40006 stat room"),
        ("blank door", GOD, ""),
        ("blank door", GOD, "at 40006 open latch up"),
        ("blank door", EVE, "at 40006 up"),
        ("blank door", GOD, "rsave 40006 40006 hatch"),
        ("read door", GOD, "rload 40006 40006 hatch"),
        ("read door", GOD, "at 40006 look up"),
        ("read door", GOD, "at 40006 stat room"),
        ("read door", GOD, ""),
        (edit, EVE, "at 40006 edit exdsc up"),
        (edit, GOD, "at 40006 edit exit up -1"),
        (edit, GOD, "at 40006 edit fs 7 indoors"),
        (edit, GOD, "at 40006 edit tunnel 255"),
        (edit, GOD, "at 40006 edit river east 127"),
        (edit, GOD, "at 40006 edit tele 127 40007 2 127"),
        (edit, GOD, "rsave 40006 40007 lamp"),
        (ends, GOD, "rsave 40008 40008 blank"),
        (ends, GOD, "at 40008 edit river east 13"),
        (ends, GOD, "at 40008 edit tunnel 9"),
        (ends, EVE, "at 40008 edit description"),
        ("room description answers", EVE, ".m"),
        (ends, GOD, "rsave 40008 40008 opened"),
        ("unwritten description", GOD, "at 40008 stat room"),
        ("room description answers", EVE, "@"),
        (ends, GOD, "rsave 40008 40008 opened"),
        (ends, EVE, "at 40008 edit description"),
        (ends, EVE, "look at this"),
        (ends, GOD, "rload 40008 40008 blank"),
        (ends, GOD, "at 40008 edit fs 9 256"),
        (ends, GOD, "rsave 40008 40008 underwater"),
        (ends, GOD, "rload 40008 40008 blank"),
        (ends, EVE, "at 40008 edit name"),
        ("room name answers", EVE, ".m"),
        ("unwritten name", GOD, "rsave 40008 40008 unwritten"),
        ("unwritten name", GOD, "at 40008 stat room"),
        (ends, GOD, "purge room 40008"),
        (ends, EVE, "at 40008 look"),
        ("three bells", DEE, "at 399 edit name"),
        ("three bells", DEE, "look at this"),
        ("three bells", GOD, "at 399 knock"),
        ("three bells", DEE, "at 399 look"),
    ] {
        story = story.step(name, &[(who, line)], 2);
    }
    story
}

/// What a god does to others, and not to whoever is above them.
fn gods(seed: u64) -> History {
    let god = |name, trust, room| Save {
        trust,
        god_info: [1, -1],
        log_flags: 0,
        ..in_room(room, name)
    };
    let hal = Save {
        objects: vec![key()],
        ..in_room(PARK, HAL)
    };
    // Neither all items nor players: `GCMD_OLOAD` and `GCMD_PLOAD`.
    let lesser = Save {
        god_info: [1, !(1 << 12 | 1 << 11)],
        ..god(EVE, 3, PARK)
    };
    let story = History::new("gods", seed, |label| {
        let world = city_of_gods(label);
        watch_for_hunters(&world);
        give_room_script(
            &world,
            399,
            "changing",
            ">command_prog(knock, ch=$n) {\n %r = GetInRoom(ch)\n \
             SetName(r, \"The Room of Bells\")\n return 1\n}\n",
        );
        give_room_script(
            &world,
            13521,
            "counted",
            ">command_prog(startq, place=$rm) {\n SetVar(place, \"rings\", 7)\n return 1\n}\n\
             >command_prog(knock, place=$rm, ch=$n) {\n %n = GetVar(place, \"rings\")\n \
             SendToChar(\"Rings \" + Str(n), ch)\n return 1\n}\n",
        );
        world
    });
    let story = with(story, people([GUARDS, PARK, GONE, GUARDS]))
        .player(DEE, god(DEE, 10, GUARDS), false)
        .player(EVE, lesser, false)
        .player(FAY, god(FAY, 10, PARK), false)
        .player(HAL, hal, false)
        .newcomer(GUS)
        .log_in(ANN)
        .log_in(BOB)
        .log_in(EVE)
        .log_in(FAY)
        .log_in(GOD)
        .log_in(DEE);
    // Stats counts 22 typed bytes and three 3-byte replies for each login.
    // These six terminals refuse GMCP and answer both echo controls.
    // Adding the long line and its CRLF gives 6 * 31 + 262 = 448 bytes.
    // The warning has already been written when the command asks for the totals.
    let long = format!("stats {}", " ".repeat(game::commands::LONGEST_LINE));
    let story = story.step("a long line", &[(GOD, &long)], 2);
    let story = one_text(story);
    let all = OF_GODS.iter();
    let story = all.fold(story, |story, (name, lines)| told(story, name, lines));
    // Each takes up the story where the one before it has left everybody.
    let parts = [
        editing_a_room,
        in_a_drunk,
        no_monsters,
        in_a_monster,
        a_room_is_replaced,
        a_room_for_two,
        a_quest,
        who_may_play,
        choosing_a_property,
        whoever_listens,
    ];
    let story = parts.into_iter().fold(story, |story, part| part(story));
    // `rewiz` has emptied the files that say what everybody brings.
    let story = story.log_in(HAL);
    story.step("time passes", &[], 20).stop()
}

/// A field belongs to its item or body. Whichever hand writes the next line, it begins
/// with the text the last one left.
fn one_text(story: History) -> History {
    // Lines for the editor go to both servers as usual. Like the answers
    // at login, they are never tried as commands with other names.
    let steps: &[(&str, Lines, usize)] = &[
        (
            "a needle",
            &[
                (GOD, "load o full 3022"),
                (GOD, "string obj sword name skyneedle"),
                (GOD, "string obj skyneedle short a golden needle"),
                (GOD, "string obj skyneedle long A needle is here."),
                (GOD, "inventory"),
                (GOD, "string obj skyneedle long"),
            ],
            6,
        ),
        ("an unwritten item", &[(FAY, "stat skyneedle")], 1),
        ("the item answers", &[(GOD, "A needle is here.@")], 1),
        (
            "the first hand",
            &[(GOD, "string obj skyneedle description Gold seal")],
            1,
        ),
        ("the first hand answers", &[(GOD, "Before")], 4),
        (
            "the next hand",
            &[
                (DEE, "tell propgod wait"),
                (DEE, "string o skyneedle de GOLD SEAL"),
            ],
            2,
        ),
        ("the next hand answers", &[(DEE, "A phoenix")], 4),
        (
            "both hands answers",
            &[(GOD, "in flight"), (GOD, ".v"), (DEE, ".v"), (DEE, ".v")],
            5,
        ),
        // Fay came in after Eve. The replacement under the same words comes in the same pulse.
        (
            "the field goes",
            &[
                (FAY, "string obj skyneedle del gold seal"),
                (EVE, "string obj skyneedle d Gold seal"),
            ],
            1,
        ),
        ("eve answers", &[(EVE, "A lily.@")], 4),
        (
            "the new field",
            &[
                (GOD, "look at seal"),
                (DEE, "look"),
                (GOD, "string obj skyneedle delete-description gold"),
                (GOD, "string obj skyneedle delete-description Gold seal"),
                (GOD, "drop skyneedle"),
                (GOD, "look"),
                (GOD, "chomp skyneedle"),
            ],
            6,
        ),
        // Before the first line, even asking to see the text leaves it unwritten.
        ("a closer look", &[(DEE, "string c dummy description")], 1),
        ("a closer look answers", &[(DEE, ".v")], 1),
        ("still unwritten", &[(GOD, "look at dummy")], 1),
        ("a title", &[(GOD, "string char propann title")], 1),
        ("a title sheet", &[(FAY, "stat propann")], 1),
        ("a title sheet answers", &[(FAY, "0")], 1),
        ("the dummy answers", &[(DEE, "A dummy.@")], 1),
        (
            "ann chooses",
            &[
                (ANN, "title A fine student"),
                (DEE, "tell propgod the news"),
            ],
            1,
        ),
        ("a clean slate", &[(DEE, "string c propann description")], 1),
        ("a clean slate answers", &[(DEE, "@")], 1),
        ("a blank description", &[(DEE, "look at propann")], 1),
        (
            "one more line answers",
            &[(
                GOD,
                " is ready for another day in the Arena and the old park@",
            )],
            1,
        ),
        (
            "a description",
            &[(GOD, "string char propann description")],
            1,
        ),
        ("a draft answers", &[(GOD, "First draft")], 4),
        (
            "changed in passing",
            &[(DEE, "string c propann desc The other hand")],
            4,
        ),
        ("the last hand answers", &[(GOD, " finishes it.@")], 1),
        ("what is there", &[(GOD, "look at propann")], 1),
        ("a room line", &[(DEE, "string c dummy long")], 1),
        ("without a room line", &[(GOD, "look")], 1),
        ("a room line answers", &[(DEE, "A dummy stands here.@")], 1),
    ];
    steps.iter().fold(story, |story, (name, lines, pulses)| {
        story.step(name, lines, *pulses)
    })
}

/// A god lends the rights that they have to a body for what they type, and for nothing that others have
/// it do.
fn in_a_drunk(story: History) -> History {
    let steps: &[(&str, Lines)] = &[
        (
            "dee is a drunk",
            &[
                (DEE, "switch drunk"),
                (DEE, "find"),
                (DEE, "cast 'armor'"),
                (DEE, "meditate"),
                (DEE, "wizlock"),
                (DEE, "wizlock"),
            ],
        ),
        (
            "others have the drunk do things",
            &[
                (GOD, "force drunk smile"),
                (FAY, "force drunk smile"),
                (FAY, "force drunk cast 'armor'"),
                (FAY, "force drunk meditate"),
                (FAY, "force drunk wizlock"),
            ],
        ),
        // Whoever is above them is so in any body.
        (
            "a lesser god finds dee in the drunk",
            &[
                (GOD, "transfer drunk"),
                (GOD, "teleport drunk 3001"),
                (GOD, "stealth drunk"),
                (GOD, "freeze drunk"),
                (GOD, "noshout drunk"),
                (GOD, "nohassle drunk"),
                (GOD, "csocket 45"),
            ],
        ),
        (
            "a drunk is above bob",
            &[(DEE, "freeze propbob"), (DEE, "freeze propbob")],
        ),
        ("dee is back", &[(DEE, "return")]),
    ];
    (steps.iter()).fold(story, |story, (name, lines)| told(story, name, lines))
}

/// A god is in a monster when it goes, and its zone has given it a follower. A program of another one takes
/// the first away. The second dies, and its own program takes it away.
fn gods_in_what_goes(seed: u64) -> History {
    const FOLLOWER: i32 = 549;
    const WEAKLING: i32 = 550;
    const PROGRAMS: [(&str, &str); 3] = [
        ("mobprogs/mobprog.ini", "546 walker\n550 weakling\n"),
        (
            "mobprogs/walker.prg",
            ">speech_prog p away with it\nmppurge dummy\n~\n@\n",
        ),
        (
            "mobprogs/weakling.prg",
            ">death_prog 100\nsay I go by myself.\nmppurge weakling\n~\n@\n",
        ),
    ];
    fn world(label: &str) -> World {
        let comes = |kind| format!("M 0 {kind} 1 {GUARDS}");
        let follows = || format!("C 1 {FOLLOWER} 2 0");
        let resets = [
            comes(DUMMY),
            follows(),
            comes(WEAKLING),
            follows(),
            comes(WALKER),
        ];
        let world = world_with(label, &resets.each_ref().map(String::as_str));
        for (kind, name) in [
            (DUMMY, "dummy~"),
            (FOLLOWER, "follower~"),
            (WALKER, "walker~"),
            (WEAKLING, "weakling~"),
        ] {
            edit(&world, "tinyworld.mob", kind, |monster| {
                // See `city_of_gods`.
                let monster = toughen(monster).replace("\n6 6 5 ", "\n8 8 5 ");
                let monster = monster.replace("dummy~", name);
                match kind == WEAKLING {
                    true => monster.replace("50 20 -30 30000 1d1+0", "2 20 20 10 1d1+0"),
                    false => monster,
                }
            });
        }
        for (file, text) in PROGRAMS {
            fs::write(world.lib().join(file), text).unwrap();
        }
        // The god still has the connection when the script has that body grin.
        give_room_script(
            &world,
            GUARDS,
            "borrowed",
            ">command_prog(knock, ch=$n) {\n %body = GetChar(\"dummy\")\n DoWith(body) {\n \
             [\n grin\n ]\n }\n return 1\n}\n",
        );
        world
    }
    let god = Save {
        trust: 10,
        god_info: [1, -1],
        log_flags: 0,
        ..in_room(GUARDS, GOD)
    };
    let mut ann = in_room(GUARDS, ANN);
    ann.objects = vec![key()];
    History::new("gods-in-what-goes", seed, world)
        .player(ANN, ann, false)
        .player(GOD, god, false)
        .log_in(ANN)
        .log_in(GOD)
        .step("a god is a monster", &[(GOD, "switch dummy")], 4)
        .step(
            "it is purged",
            &[(ANN, "knock"), (ANN, "say away with it")],
            4,
        )
        .step("the god is back", &[(GOD, "look")], 4)
        .step("a god is a weakling", &[(GOD, "switch weakling")], 4)
        .step("it dies", &[(ANN, "hit weakling")], 100)
        .step("the god is there again", &[(GOD, "look")], 4)
        .stop()
}

fn program_words() -> impl Iterator<Item = Command> {
    Command::all().filter(|word| is_for_programs(&Called::Command(word.handler())))
}

/// A player and a god type each word that is for programs. They read "Huh?!?", and nothing comes of it.
///
/// Not in [`programs`], where each of these words has to be typed by a program.
fn no_monsters(story: History) -> History {
    let words = program_words();
    let lines: Vec<_> = words
        .map(|word| format!("{} dummy 60", word.name()))
        .collect();
    let both = lines
        .iter()
        .flat_map(|line| [(ANN, line.as_str()), (GOD, line)]);
    let typed: Vec<_> = both.collect();
    story.step("they are no monsters", &typed, typed.len())
}

/// Gods take away whatever there is, and whoever.
fn whoever_is_purged(seed: u64) -> History {
    let god = |name, room| Save {
        trust: 10,
        god_info: [1, -1],
        log_flags: 0,
        ..in_room(room, name)
    };
    let steps: &[(&str, Lines)] = &[
        // With what she wears and what is in it, and with what the limits of their kinds count.
        (
            "monsters and things",
            &[
                (DEE, "load m secretary"),
                (DEE, "load m 3064"),
                (DEE, "load o 3032"),
                (DEE, "load o 3022"),
                (DEE, "put sword bag"),
                (DEE, "drop bag"),
                (DEE, "load o 3136"),
                (DEE, "drop coins"),
                (DEE, "purge bag"),
                (DEE, "purge secretary"),
                (DEE, "load o 3022"),
                (DEE, "drop sword"),
                (DEE, "purge"),
                (DEE, "look"),
                (DEE, "load m secretary"),
                (DEE, "chomp"),
                (DEE, "look"),
            ],
        ),
        // The levels are those that she has got, and not those of her kind. So is the gold, and nobody pays it.
        (
            "more like one",
            &[
                (DEE, "load m secretary"),
                (DEE, "questup secretary 45"),
                (DEE, "give 77 coins secretary"),
                (DEE, "consider secretary"),
                (DEE, "duplicate secretary 3"),
                (DEE, "consider secretary"),
                (DEE, "consider 2.secretary"),
                (DEE, "consider 3.secretary"),
                (DEE, "consider 4.secretary"),
                // The newest one has it, too.
                (DEE, "kill secretary"),
                (DEE, "get coins corpse"),
                (DEE, "purge"),
            ],
        ),
        // Fay is in the drunk when it goes, and in another one when she goes herself.
        (
            "a drunk comes",
            &[(DEE, "load m 3064"), (FAY, "goto propdee")],
        ),
        ("fay is a drunk", &[(FAY, "switch drunk"), (FAY, "look")]),
        // A god of the highest trust still hears who started listening
        // while in a body that has no trust of its own.
        (
            "dee hears fay",
            &[(DEE, "snoop drunk"), (DEE, "snoop propdee")],
        ),
        (
            "fay is a drunk that goes",
            &[(DEE, "purge drunk"), (DEE, "look"), (DEE, "load m 3064")],
        ),
        ("fay is there", &[(FAY, "look")]),
        ("fay is a drunk", &[(FAY, "switch drunk"), (FAY, "look")]),
        (
            "fay goes out of a drunk",
            &[
                (DEE, "purge propfay"),
                (DEE, "look"),
                (DEE, "purge drunk"),
                (DEE, "look"),
            ],
        ),
        // Eve is hardly a god, and does so to no mortal.
        (
            "eve may not",
            &[(EVE, "purge propann"), (EVE, "purge dummy"), (EVE, "purge")],
        ),
        // And only the highest take rooms away.
        ("cid may not", &[(CID, "purge room 3111")]),
        (
            "ann goes",
            &[(DEE, "transfer propann"), (DEE, "purge propann")],
        ),
        (
            "bob has more",
            &[
                (DEE, "goto propbob"),
                (DEE, "load o danish"),
                (DEE, "drop danish"),
                (BOB, "smile"),
                (BOB, "smile"),
                (BOB, "smile"),
                (BOB, "get danish"),
            ],
        ),
    ];
    let hardly = Save {
        trust: 2,
        god_info: [1, -1],
        log_flags: 0,
        ..expert(GUARDS, EVE, Class::Mage, &[Skill::PolymorphSelf])
    };
    fn city_with_bell(label: &str) -> World {
        let world = city_of_gods(label);
        let bell = conformance::programs::room_bell(7);
        give_room_script(&world, 3111, "bell", &bell);
        let files = world.lib();
        // A monster remembers how many times it has rung, even when a god
        // changes its program. There are two files for it at startup.
        let write = |name, text| fs::write(files.join(name), text).unwrap();
        write("progs/mobprog.ini", "545 begin\n545 brass\n");
        write(
            "progs/mobprogs/begin.prg",
            ">command_prog(startq, me=$t, ch=$n) {\n SetVar(me, \"tolls\", 1)\n \
             DoWith(ch) {\n [\n load file smobprog2 545\n ]\n }\n \
             SendToChar(\"The first stroke.\", ch)\n return 1\n}\n",
        );
        write(
            "progs/mobprogs/brass.prg",
            "#define METAL \"Brass \"\n#include strike\n",
        );
        write(
            "progs/mobprogs/silver.prg",
            "#define BROKEN 1+\n\
             #define SAFE 1 || 1+\n#define MISSING no_constant_17\n\
             #define TAG 7\n#define LONG TAG == \"silver\"\n\
             #define DEBT TAG / 0\n#define VOID (1\n\
             #define LESS \"thin\" - 1\n#define BACK -\"thin\"\n\
             #define WHAT 1 ? 3\n#define SUM () + 0\n\
             #define METAL \"Silver \"\n#include strike\n",
        );
        write(
            "progs/mobprogs/strike.prg",
            ">command_prog(sniff, me=$t, ch=$n) {\n %n = GetVar(me, \"tolls\") + 1\n SetVar(me, \"tolls\", n)\n SendToChar(METAL + Str(n), ch)\n return 1\n}\n",
        );
        write("progs/objprog.ini", "3022 quiet\n3022 steel\n");
        write(
            "progs/objprogs/quiet.prg",
            ">command_prog(hum, ch=$n) {\n SendToChar(\"The sword whispers.\", ch)\n return 1\n}\n",
        );
        write(
            "progs/objprogs/steel.prg",
            ">command_prog(clap, ch=$n) {\n SendToChar(\"The sword sings.\", ch)\n return 1\n}\n",
        );
        write("progs/zoneprog.ini", "3111 quarter\n");
        write("progs/zoneprogs/quarter.prg", ">district() { return 1 }\n");
        // When Ann is sent to the Void it wakes. Its command brings another monster
        // into the room that is being taken away, ahead of the secretary.
        let zones = world.lib().join("tinyworld.zon");
        let mut files = b"#0\nVoid~\n0 99 0\nM 0 3064 99 3111\nS\n".to_vec();
        files.extend(fs::read(&zones).unwrap());
        fs::write(zones, files).unwrap();
        world
    }
    let story = History::new("purged", seed, city_with_bell);
    // A god who was away. Only a login would give him a fresh purse.
    let mut hal = god(HAL, PARK);
    // A dwarf. Only in one telling does an effect give him infravision too.
    hal.race = 2;
    if seed == SEEDS[0] {
        hal.affects = vec![Affect {
            bitvector: AffectFlags::INFRAVISION.0 as i32,
            ..blessing_for(0, 0)
        }];
    }
    let mut ida = god(IDA, PARK);
    (ida.points.hit, ida.points.max_hit) = (21_474_837, 21_474_837);
    hal.points.gold = 1234;
    hal.points.bank = 4321;
    hal.points.armor = 146;
    hal.points.hitroll = 5;
    hal.points.damroll = -3;
    // Only a second read at login would give him a hit point.
    hal.points.hit = -3;
    hal.points.mana = 0;
    hal.points.moves = 0;
    hal.saving_throws = [3, 1, -2, 0, 7];
    let mut people = people([GUARDS, PARK, GONE, GUARDS]);
    people[1].objects = vec![bread(1)];
    people[2] = Save {
        trust: 8,
        ..god(CID, GONE)
    };
    let mut story = with(story, people)
        .player(DEE, god(DEE, ROAD), false)
        .player(EVE, hardly, false)
        .player(FAY, god(FAY, PARK), false)
        .player(HAL, hal, false)
        .player(IDA, ida, false)
        .log_in(ANN)
        .log_in(EVE)
        .log_in(CID)
        .log_in(BOB)
        .log_in(FAY)
        .log_in(DEE);
    // In one telling Ida's file still names Ann, who is already playing.
    // The full server has to bring Ida in by the name of her file.
    if seed == SEEDS[1] {
        let ida = story.players.iter_mut().find(|p| p.name == IDA).unwrap();
        let save = ida.save.take().unwrap();
        ida.save = Some(conformance::playable::named(save, ANN));
    }
    let story = (steps.iter()).fold(story, |story, (name, lines)| told(story, name, lines));
    // A shape alone goes, and she stands there as herself.
    let wolf: Lines = &[(EVE, "cast 'polymorph self' wolf"); 3];
    let story = story.step("eve is a wolf", wolf, 3 * 27);
    let lines: Lines = &[(DEE, "goto propeve"), (DEE, "purge wolf"), (DEE, "look")];
    let story = told(story, "the wolf goes", lines);
    let story = told(story, "eve is there", &[(EVE, "look"), (EVE, "inventory")]);
    let story = told(story, "to bob", &[(DEE, "goto propbob")]);
    // He has no link any more, and is in the save with what he has eaten and got since the last one.
    let story = told(
        story.hangs_up(BOB, 5),
        "bob goes",
        &[(DEE, "look"), (DEE, "purge propbob"), (DEE, "look")],
    );
    // A god can bring Bob straight from his save once he is away from the menu.
    let story = story.log_in(ANN).connects(BOB, &[BOB, PASSWORD, ""]);
    let story = told(
        story,
        "bob at the menu",
        &[
            (DEE, "load player"),
            (DEE, "load player nobody"),
            (DEE, "load player propann"),
            (DEE, "load player propbob"),
        ],
    );
    let story = told(
        story.hangs_up(BOB, 5),
        "bob in the smoke",
        &[(DEE, "load player propbob"), (DEE, "look")],
    );
    let story = told(story, "bob without a link", &[(DEE, "load player propbob")]);
    // His password brings him to that body, with what he had after the last save.
    let story = story.connects(BOB, &[BOB, PASSWORD]).log_in(FAY);
    let again: Lines = &[(ANN, "inventory"), (BOB, "inventory"), (FAY, "score")];
    let story = told(story, "they are back", again);
    let rooms: &[(&str, Lines)] = &[
        (
            "a room fills",
            &[
                (DEE, "goto 3111"),
                (DEE, "load o 3022"),
                (DEE, "knock"),
                (DEE, "rpstat 3111"),
            ],
        ),
        // Reloading the program does not replace the room.
        (
            "the bell remembers",
            &[
                (DEE, "load file roomprog2"),
                (DEE, "knock"),
                (DEE, "drop sword"),
                (DEE, "load m secretary"),
                (DEE, "transfer propann"),
                (DEE, "purge room"),
                (DEE, "purge room x"),
                (DEE, "purge room 0"),
                (DEE, "purge room 5 0"),
                (DEE, "goto 0"),
            ],
        ),
        // Dee reads in the void who comes there.
        ("a room goes", &[(DEE, "purge the room 3111 3111")]),
        (
            "it is gone",
            &[
                (DEE, "look"),
                (ANN, "look"),
                (DEE, "goto 3111"),
                (DEE, "knock"),
                (DEE, "rpstat 3111"),
                (DEE, "goto propbob"),
            ],
        ),
        (
            "the bell returns",
            &[
                (DEE, "goto 3111"),
                (DEE, "setlog error"),
                (DEE, "load file roomprog2"),
                (DEE, "rpstat 3111"),
                (DEE, "knock"),
                (DEE, "load m 545"),
                (DEE, "startq"),
                (DEE, "sniff"),
            ],
        ),
        (
            "silver",
            &[
                (DEE, "load file smobprog2 545"),
                (DEE, "load file smobprog2 545 silver"),
                (DEE, "sniff"),
                (DEE, "load file smobprog2 545 missing"),
                (DEE, "sniff"),
                (DEE, "mpstat 545"),
            ],
        ),
        (
            "brass",
            &[
                (DEE, "load file mob"),
                (DEE, "startq"),
                (DEE, "sniff"),
                (DEE, "mpstat 545"),
                (DEE, "load o 3022"),
                (DEE, "hum"),
            ],
        ),
        (
            "steel",
            &[
                (DEE, "load file objp"),
                (DEE, "hum"),
                (DEE, "clap"),
                (DEE, "opstat 3022"),
                (DEE, "load file zon"),
                (DEE, "setlog none"),
                (DEE, "goto propbob"),
            ],
        ),
        // It leads nowhere now.
        ("bob stays", &[(BOB, "west"), (BOB, "exits")]),
        // The last one alone is left, and what is in front of it is free.
        (
            "many rooms go",
            &[
                (DEE, "purge room 40000 31000"),
                (DEE, "purge room 49000 49998"),
                (DEE, "qfunc rooms 10000"),
            ],
        ),
        // A draw for Scatter still goes as far as the last room ever made.
        (
            "the last room too",
            &[
                (DEE, "create 49999 49999"),
                (DEE, "purge room 49999"),
                (DEE, "at 2638 scatter board"),
            ],
        ),
        (
            "the old bank",
            &[(DEE, "goto 13521"), (DEE, "stat room"), (DEE, "balance")],
        ),
        (
            "a new room with the same number",
            &[
                (DEE, "goto 2638"),
                (DEE, "purge room 13521"),
                (DEE, "goto 13521"),
                (DEE, "stat room"),
                (DEE, "balance"),
            ],
        ),
    ];
    let story = (rooms.iter()).fold(story, |story, (name, lines)| told(story, name, lines));
    let story = told(
        story,
        "once from a save",
        &[
            (DEE, "load player prophal"),
            (DEE, "stat prophal"),
            (DEE, ""),
            (DEE, "0"),
        ],
    );
    let story = told(
        story,
        "an old save",
        &[
            (DEE, "load player propida"),
            (DEE, "stat propida"),
            (DEE, ""),
            (DEE, "0"),
        ],
    );
    // A return to that body leaves him on his feet until he asks to get up.
    let story = told(
        story.connects(HAL, &[HAL, PASSWORD]),
        "hal sits and gets up",
        &[(HAL, "sit"), (HAL, "sit"), (HAL, "stand"), (HAL, "sit")],
    );
    // The last class keeps its level. It is still the highest and counts for armor.
    let story = told(
        story,
        "a bard",
        &[
            (DEE, "load m secretary"),
            (DEE, "@set level secretary 80 bard"),
            (DEE, "questup secretary 45"),
            (DEE, "player score secretary"),
            (DEE, "purge secretary"),
        ],
    );
    // The bank is the temporary destination. Only the empty workshop
    // disappears, and the visitor should be sent to the Void on return.
    let visits: &[(&str, Lines)] = &[
        (
            "one more visit",
            &[
                (DEE, "goto 49000"),
                (DEE, "edit name Willow Court"),
                (DEE, "at 13521 look room"),
            ],
        ),
        ("the workshop is there", &[(DEE, "look room")]),
        ("the command moves dee", &[(DEE, "at 13521 goto 0")]),
        ("dee went on", &[(DEE, "look room")]),
        (
            "the workshop goes",
            &[(DEE, "goto 49000"), (DEE, "at 13521 purge room 49000")],
        ),
        ("the way back", &[(DEE, "look room")]),
        ("back to the bank", &[(DEE, "goto 13521")]),
    ];
    let story = visits
        .iter()
        .fold(story, |story, (name, lines)| told(story, name, lines));
    // And at last themselves.
    told(story, "dee goes", &[(DEE, "purge propdee")])
        .step("time passes", &[], 20)
        .stop()
}

/// Every number of some things is changed and read again, by a god who may give them to others and by one who
/// may not. The save has all of them.
fn fiddling(seed: u64) -> History {
    /// A sword, a cup, a pile of coins, a book, a bag and a light.
    const THINGS: [(&str, &str); 6] = [
        ("3022", "sword"),
        ("3102", "cup"),
        ("3136", "coins"),
        ("21", "book"),
        ("3032", "bag"),
        ("3030", "torch"),
    ];
    const FIELDS: [&str; 23] = [
        "id",
        "room",
        "restrictions",
        "val1",
        "val2",
        "val3",
        "val4",
        "weight",
        "value",
        "rent",
        "af1type",
        "af1am",
        "af2type",
        "af2am",
        "af3type",
        "af3am",
        "af4type",
        "af4am",
        "af5type",
        "af5am",
        "type",
        "wear",
        "level",
    ];
    const NUMBERS: [&str; 8] = [
        "1",
        "0",
        "-3",
        "17",
        "300",
        "70000",
        "-2147483648",
        "99999999999",
    ];
    let steps = THINGS.iter().enumerate().map(|(at, (number, name))| {
        let one = |field: &str, turn: usize| {
            let turn = (turn + at + seed as usize) % NUMBERS.len();
            [
                format!("fiddle {name} list {field}"),
                format!("fiddle {name} {field} {}", NUMBERS[turn]),
            ]
        };
        let fields = FIELDS.iter().enumerate();
        let fields = fields.flat_map(|(turn, field)| one(field, turn));
        let mut lines = vec![format!("load o {number}")];
        lines.extend(fields);
        let coins = [
            "weight 1",
            "type 20",
            "val1 17",
            "list val1",
            "type 8",
            "val1 250",
            "type 20",
        ];
        lines.extend(coins.map(|changes| format!("fiddle {name} {changes}")));
        lines.extend(["save", "score", "inventory"].map(str::to_owned));
        (*name, lines)
    });
    let story = History::new("fiddling", seed, city_of_gods);
    let highest = Save {
        trust: 10,
        god_info: [1, -1],
        log_flags: 0,
        ..in_room(PARK, DEE)
    };
    let story = with(story, people([GUARDS, PARK, GONE, GUARDS]))
        .player(DEE, highest, false)
        .log_in(ANN)
        .log_in(DEE)
        .log_in(GOD);
    // Whatever it was, it is a pile at last, and they get what is in it.
    let story = steps.fold(story, |story, (name, lines)| {
        let typed: Vec<_> = lines
            .iter()
            .flat_map(|line| [(GOD, line.as_str()), (DEE, line)])
            .collect();
        story.step(name, &typed, lines.len() + 3)
    });
    let gets: Lines = &[
        (GOD, "gold"),
        (GOD, "drop coins"),
        (GOD, "get coins"),
        (GOD, "gold"),
        (GOD, "save"),
    ];
    told(story, "they get the coins", gets).stop()
}

/// Gods act in the body of a monster and come back.
fn in_a_monster(story: History) -> History {
    let steps: &[(&str, Lines)] = &[
        (
            "a god calls a monster",
            &[
                (GOD, "snoop propgod"),
                (GOD, "goto home"),
                (GOD, "transfer dummy"),
                (GOD, "string c dummy short a brass dummy"),
            ],
        ),
        (
            "a god is a monster",
            &[
                (GOD, "switch dummy"),
                // The monster waits for it, and its god does not.
                (GOD, "scan"),
                (GOD, "say it is me"),
                // Nothing comes, and nobody reads why.
                (GOD, "load o 3022"),
                (GOD, "look"),
            ],
        ),
        // Whom others listen to is the god, and not the monster.
        (
            "eve listens to a monster",
            &[(EVE, "switch dummy"), (EVE, "snoop dummy")],
        ),
        (
            "dee listens to a monster",
            &[(DEE, "snoop dummy"), (DEE, "snoop")],
        ),
        // Their own body has a save of its own.
        ("it is saved", &[(DEE, "force propgod save")]),
        (
            "a monster goes and comes back",
            &[
                (GOD, "goto 2638"),
                (GOD, "say I hear you"),
                (GOD, "return"),
                (GOD, "look"),
            ],
        ),
        ("nobody listens", &[(DEE, "snoop"), (DEE, "snoop propdee")]),
    ];
    (steps.iter()).fold(story, |story, (name, lines)| told(story, name, lines))
}

/// The first occupant is the second party in the old room act.
fn a_room_is_replaced(story: History) -> History {
    let bank = &[(DEE, "stat room"), (DEE, "balance"), (DEE, "knock")];
    let story = told(story, "the bell", &[(DEE, "goto 13521"), (DEE, "startq")]);
    let story = told(story, "at the bank", bank);
    let story = told(
        story,
        "reading the bank",
        &[
            (DEE, "rsave 13521 13521 bank"),
            (DEE, "rload 13521 13521 bank"),
        ],
    );
    let story = told(story, "still at the bank", bank);
    let both: Lines = &[(GOD, "goto 40003"), (DEE, "goto 40003")];
    let story = told(story, "the builders go in", both);
    let story = told(story, "eve enters last", &[(EVE, "goto 40003")]);
    let story = told(
        story,
        "reading the occupied room",
        &[(GOD, "rload 40003 40003 workshop")],
    );
    told(story, "still in the room", &[(DEE, "look"), (EVE, "look")])
}

/// A lesser god may send nobody to a room of gods in which two are already. It is that room which counts,
/// and not the one where she is herself.
fn a_room_for_two(story: History) -> History {
    let steps: &[(&str, Lines)] = &[
        ("eve has company", &[(EVE, "goto propbob")]),
        ("nobody is there", &[(EVE, "teleport propann 10519")]),
        ("two go there", &[(GOD, "goto 10519"), (DEE, "goto 10519")]),
        ("eve is alone", &[(EVE, "goto 33000")]),
        ("two are there", &[(EVE, "teleport propann 10519")]),
        ("they come back", &[(GOD, "goto home"), (DEE, "goto home")]),
    ];
    (steps.iter()).fold(story, |story, (name, lines)| told(story, name, lines))
}

/// The program of a room has a god load what a quest needs: who keeps the score, the flags, and a hunter for
/// each team, some of them in other rooms.
fn a_quest(story: History) -> History {
    let story = story.step(
        "a god goes to the quest",
        &[(DEE, "goto 33396"), (DEE, "help instructions")],
        4,
    );
    let story = told(story, "the quest starts", &[(DEE, "startq 1")]);
    told(story, "dee leaves the quest", &[(DEE, "goto home")])
}

const SCHOOL: &str = "leaving school";

/// The healer answers only the younger pupil. Only the older one
/// leaves the academy with a new home.
fn leaving_school(seed: u64) -> History {
    let pupil = |name: &str, level| Save {
        level: [level; 16],
        max_level: [level; 16],
        home: 1800,
        ..in_room(1820, name)
    };
    History::new(SCHOOL, seed, |label| {
        world_with(label, &["M 0 1807 1 1820"])
    })
    .player(ANN, pupil(ANN, 10), false)
    .player(BOB, pupil(BOB, 11), false)
    .log_in(ANN)
    .log_in(BOB)
    .step("ask the healer", &[(ANN, "grovel")], 4)
    .step("past the healer", &[(BOB, "grovel")], 4)
    .step("go down", &[(ANN, "down"), (BOB, "down")], 4)
    .step("save home", &[(ANN, "save"), (BOB, "save")], 4)
    .stop()
}

const ORDERS: &str = "hunter orders";

/// Only a member of the team can give orders or read the list. The
/// other scorekeeper will accept Dee only after the flag room clears
/// membership of the first team.
fn hunter_orders(seed: u64) -> History {
    let referee = Save {
        trust: 10,
        god_info: [1, -1],
        log_flags: 0,
        ..in_room(GUARDS, DEE)
    };
    let story = History::new(ORDERS, seed, empty_world)
        .player(DEE, referee, false)
        .log_in(DEE);
    let orders = |story: History, team: &str, room: &str| {
        story.step(
            team,
            &[
                (DEE, room),
                (DEE, "say init"),
                (DEE, "settask 1 defend"),
                (DEE, "tasks"),
            ],
            7,
        )
    };
    let red = orders(a_quest(story), "red", "goto 33300");
    let clear = [(DEE, "goto 33396"), (DEE, "reset state")];
    let free = red.step("leave the team", &clear, 5);
    orders(free, "blue", "goto 33338").stop()
}

/// What becomes of those about whom a god decides at the door.
fn who_may_play(story: History) -> History {
    let decides = |story, lines: Lines| told(story, "a god decides", lines);
    let of_all: Lines = &[(GOD, "setlog all"), (GOD, "setlog mprog")];
    let story = told(story, "a god reads the log", of_all);
    // Six play, so the next connection has number 46. One is asked for a password there, and then somebody
    // for that of Ann, who plays.
    let story = story.connects(CID, &[CID]);
    let story = told(
        story,
        "numbers again",
        &[(GOD, "slownames"), (GOD, "users")],
    );
    let story = decides(story, &[(GOD, "users"), (GOD, "csocket 46")]).connects(ANN, &[ANN]);
    let story = decides(story, &[(GOD, "users propann")]).hangs_up(ANN, 5);
    let story = decides(story, &[(GOD, "csocket 41"), (GOD, "users")]).log_in(BOB);
    let waits: [&str; 9] = [GUS, "y", PASSWORD, PASSWORD, "1", "m", "1", "1", ""];
    let story = decides(story, &[(GOD, "auth all ask")]).connects(GUS, &waits);
    let story = decides(
        story,
        &[
            (GOD, "auth list"),
            (GOD, "users propgus"),
            (GOD, "auth propgus wait  a bit"),
            (GOD, "auth propgus yes"),
        ],
    );
    let story = story.hangs_up(GUS, 5).connects(GUS, &waits);
    let story = decides(story, &[(GOD, "auth all no")]).hangs_up(GUS, 5);
    // Bob is turned out, cannot come back, and then can again.
    // Fay acts next in the same pulse. Bob has already read the last line.
    let story = told(
        story,
        "bob is turned out",
        &[(GOD, "deny propbob"), (EVE, "look"), (FAY, "stats")],
    );
    // His new connection acts before Fay, too. At the password he is
    // turned away with all that waits, instead of just a last line.
    let story = story.connects(BOB, &[BOB]).step(
        "turned away answers",
        &[(BOB, PASSWORD), (FAY, "stats")],
        1,
    );
    let story = decides(story, &[(GOD, "deny propbob")]).log_in(BOB);
    // It is the god who has done this, and not the monster.
    // Two entries must survive in file order, the reverse of the displayed list.
    let sites: Lines = &[
        (DEE, "transfer dummy"),
        (GOD, "ban select second.example.org"),
    ];
    let story = decides(story, sites);
    let lines = [(DEE, "switch dummy"), (DEE, "ban new good.example.org")];
    let story = story.step("a monster bans", &lines, 5);
    // The ruling follows the borrowed body through a lost link. Lift it before returning.
    let story = story.step("a ruling on a monster", &[(GOD, "deny dummy")], 4);
    let story = story.connects(DEE, &[DEE]).step(
        "back to a borrowed monster answers",
        &[(DEE, PASSWORD)],
        3,
    );
    let story = decides(story, &[(GOD, "deny dummy")]).connects(DEE, &[DEE, PASSWORD]);
    let story = decides(story, &[(DEE, "return"), (GOD, "ban")]);
    let story = story.connects(CID, &[CID, PASSWORD]).hangs_up(CID, 5);
    story.connects(CID, &[CID, "Another.1", "", "1"])
}

/// A god bans sites, and nothing can be written where the list goes.
fn banning(seed: u64) -> History {
    let no_place = |label: &str| {
        let world = city(label);
        let list = "all evil.example.org 800000000 Zorbane\n";
        fs::write(world.lib().join("ban.list"), list).unwrap();
        fs::create_dir_all(world.lib().join("ban.list.tmp/in the way")).unwrap();
        world
    };
    let story = History::new("banning", seed, no_place);
    let story = with(story, people([GUARDS, PARK, GONE, GUARDS]))
        .log_in(ANN)
        .log_in(GOD);
    let lines: Lines = &[
        (GOD, "ban new good.example.org"),
        (GOD, "unban evil.example.org"),
        (GOD, "ban"),
    ];
    told(story, "a god bans", lines).stop()
}

fn choosing_a_property(story: History) -> History {
    told(
        story,
        "choosing a property",
        &[
            (EVE, "load o random 3022 Timus"),
            (GOD, "load o random 3022"),
            (GOD, "load o random 3022 Timus"),
            (GOD, "load o random 3022 THE wretched"),
            (GOD, "load o random 3022 235"),
            (GOD, "load o random 3022 236"),
            (GOD, "load o random 3022 chaos immune nonsense"),
            (GOD, "load o random 3022 chaos immune energy"),
            (GOD, "load o random 3022 chaos resistant cold"),
            (GOD, "load o random 3022 Solaar"),
            (GOD, "load o random 22027 0"),
            (GOD, "events p object"),
            (GOD, "world"),
            (GOD, "inventory"),
        ],
    )
}

/// The command `snoop` once more, with what comes of it: nobody listens in a circle, and it ends with
/// either of the two.
fn whoever_listens(story: History) -> History {
    let steps: &[Lines] = &[
        &[(GOD, "snoop propann")],
        &[(ANN, "say to you"), (ANN, "!"), (ANN, "inventory")],
        // Over the one between them, too, and not to two at once.
        &[(DEE, "snoop propgod"), (EVE, "snoop propann")],
        &[(ANN, "say to both"), (GOD, "say to one")],
        &[(FAY, "snoop propdee"), (FAY, "look")],
        &[(DEE, "snoop propfay"), (DEE, "snoop propann")],
        // They leave whom they heard until now.
        &[(GOD, "snoop propbob")],
        &[(DEE, "snoop propann")],
        &[(ANN, "say to others"), (GOD, "snoop propdee")],
        &[(FAY, "snoop propfay")],
        &[(DEE, "snoop propfay"), (DEE, "snoop")],
        // A quit keeps Bob at the menu. Both editors must end when he leaves the world.
        &[
            (FAY, "string c propbob description"),
            (DEE, "string c propbob title"),
        ],
        &[(BOB, "say goodbye"), (BOB, "quit")],
        &[(GOD, "snoop"), (FAY, "look")],
    ];
    let listens = |story, lines: Lines| told(story, "whoever listens", lines);
    let story = steps.iter().copied().fold(story, listens);
    // It ends with the one who listens, too.
    let story = listens(
        story.hangs_up(FAY, 5),
        &[(DEE, "snoop"), (DEE, "snoop propann")],
    );
    let story = listens(story.hangs_up(DEE, 5), &[(GOD, "snoop propann")]);
    listens(story, &[(GOD, "quit"), (EVE, "snoop propann")])
}

/// What is left for the gods: for any of them, for one, and for nobody. One is in a monster for a while,
/// one is in another shape, one comes while it waits, and one is not in the game yet.
fn messages(seed: u64) -> History {
    let god = |name, trust| Save {
        trust,
        god_info: [1, -1],
        log_flags: 0,
        ..in_room(GUARDS, name)
    };
    let steps: &[(&str, Lines)] = &[
        (
            "for any god",
            &[
                (ANN, "page any is anybody there"),
                (ANN, "page any it is me again"),
                (BOB, "page Any"),
            ],
        ),
        (
            "for one",
            &[
                (ANN, "page propgod hello"),
                (ANN, "page PropGod hello again"),
                (ANN, "page propfay come  here"),
                (ANN, "page propdee come in"),
                (GOD, "page propeve this is $n"),
            ],
        ),
        (
            "for no god",
            &[
                (ANN, "page propbob hello"),
                (ANN, "page propcid hello"),
                (ANN, "page nobody hello"),
                (ANN, "page 1 hello"),
                (BOB, "laston propcid"),
                (GOD, "laston propfay"),
                (EVE, "laston propcid"),
            ],
        ),
        (
            "a mortal asks",
            &[
                (BOB, "page"),
                (BOB, "page list"),
                (BOB, "page answer"),
                (BOB, "page answer propann"),
                (BOB, "page all"),
            ],
        ),
        (
            "gods ask",
            &[
                (GOD, "page"),
                (GOD, "page list"),
                (GOD, "page all"),
                (EVE, "page"),
                (EVE, "page list"),
                (EVE, "page all"),
            ],
        ),
        ("a god is a monster", &[(GOD, "switch dummy")]),
        (
            "for a god in a monster",
            &[
                (ANN, "page cancel propgod"),
                (ANN, "page propgod is it you"),
                (GOD, "page list"),
                (GOD, "laston propcid"),
            ],
        ),
    ];
    let after: &[(&str, Lines)] = &[
        ("in a borrowed body", &[(GOD, "inventory")]),
        ("a god is back", &[(GOD, "return"), (GOD, "inventory")]),
        (
            "it is answered",
            &[
                (GOD, "page answer propbob"),
                (GOD, "page answer propbob"),
                (EVE, "page answer propann"),
                (EVE, "page list"),
                (GOD, "page all"),
            ],
        ),
        (
            "it is taken back",
            &[
                (ANN, "page cancel any"),
                (ANN, "page cancel propbob"),
                (ANN, "page cancel"),
                (ANN, "page cancel propgod"),
                (BOB, "page cancel"),
                (ANN, "page any last"),
                (GOD, "page all"),
            ],
        ),
    ];
    // She can take another shape.
    let mut eve = Save {
        trust: 3,
        god_info: [1, -1],
        log_flags: 0,
        ..expert(GUARDS, EVE, Class::Mage, &[Skill::PolymorphSelf])
    };
    // An ordinary ratio of hit points when the wolf takes over.
    eve.points.max_hit = eve.points.hit;
    let story = History::new("messages", seed, city_of_gods);
    let [ann, bob, mut cid, mut god_player] = people([GUARDS, PARK, GUARDS, GUARDS]);
    god_player.objects = vec![item(42, -1)];
    // Neither page nor laston reads the equipment. Otherwise the gods hear about the missing kind.
    cid.objects = vec![Object {
        vnum: 32060,
        name: b"relic".to_vec(),
        ..item(1, -1)
    }];
    // Read each stat in full, including the timer.
    let god_player = Save {
        flags: god_player.flags | PlayerFlags::CONTINUOUS.0 as i32,
        ..god_player
    };
    let story = with(story, [ann, bob, cid, god_player])
        .player(DEE, god(DEE, 10), false)
        .player(EVE, eve, false)
        .player(FAY, god(FAY, 10), false)
        .log_in(ANN)
        .log_in(BOB)
        .log_in(GOD)
        .log_in(EVE)
        .connects(DEE, &[DEE]);
    let story = (steps.iter()).fold(story, |story, (name, lines)| told(story, name, lines));
    // Replace the connection while still in the borrowed body. Keep
    // this reply separate from the first welcome and its own notice.
    let story = story
        .connects(GOD, &[GOD])
        .step("in the same body answers", &[(GOD, PASSWORD)], 5)
        .older_hangs_up(GOD, 2);
    let story = (after.iter()).fold(story, |story, (name, lines)| told(story, name, lines));
    let story = story.step("eve is a wolf", &[(EVE, "cast 'polymorph self' wolf")], 27);
    let lines: Lines = &[
        (ANN, "page propeve are you a wolf"),
        (EVE, "look"),
        (EVE, "page list"),
    ];
    let story = told(story, "for a god in a shape", lines);
    // Polymorph charges the wolf, but the body in the store still
    // has its earlier mana and coin reading. A lost link saves the wolf.
    let story = story
        .step("before the link goes", &[(GOD, "stat 2.propeve")], 3)
        .log_in(FAY)
        .hangs_up(EVE, 5)
        .log_in(EVE);
    told(
        story,
        "all is answered",
        &[
            (FAY, "page answer"),
            (FAY, "page answer"),
            (FAY, "page list"),
        ],
    )
    // Give her waiting body something that the wolf never had.
    .step(
        "a gift in the store",
        &[
            (GOD, "goto 3"),
            (GOD, "give thing propeve"),
            (GOD, "force propeve hold thing"),
            (GOD, "goto 3110"),
        ],
        7,
    )
    .step("before the gift is saved", &[(EVE, "inventory")], 3)
    // The wolf came last. The second match is the player waiting in the store.
    .step(
        "her waiting body",
        &[(GOD, "@set timer 2.propeve 37"), (GOD, "stat 2.propeve")],
        4,
    )
    // The shape has different amounts. Its waiting body only takes
    // those values on the next save.
    .step(
        "before the wolf saves",
        &[
            (GOD, "@set mana propeve 123"),
            (GOD, "@set gold propeve 1776"),
            (GOD, "stat 2.propeve"),
        ],
        5,
    )
    .step(
        "a hurt wolf",
        &[
            (GOD, "@set experience propeve 123456"),
            (GOD, "@set hitpts propeve 1"),
        ],
        4,
    )
    .step(
        "the god changes the amount in the store",
        &[(GOD, "@set gold 2.propeve 29"), (GOD, "stat 2.propeve")],
        4,
    )
    .step("the wolf saves", &[(EVE, "save"), (EVE, "inventory")], 4)
    .step(
        "after the wolf saves",
        &[
            (GOD, "stat 2.propeve"),
            (GOD, "@set timer 2.propeve 18"),
            (GOD, "stat 2.propeve"),
        ],
        5,
    )
    .step("eve comes back", &[(EVE, "return")], 3)
    .step("in her own body", &[(GOD, "stat propeve")], 3)
    .stop()
}

/// What gods read of the log: one of some things and one of others, one who listens to no log, and one in a
/// monster. Whom others do not see comes without the knowledge of those below.
fn the_log(seed: u64) -> History {
    fn world(label: &str) -> World {
        let world = city_of_gods(label);
        edit(&world, "tinyworld.obj", game::hero_ring::RING.0, |_| {
            String::new()
        });
        // An unknown topic still gets its answer if the separate report has nowhere to go.
        fs::remove_dir(world.root.join("logs/help_request")).unwrap();
        fs::write(
            world.lib().join("progs/roomprog.ini"),
            format!("{GUARDS} bell\n"),
        )
        .unwrap();
        let file = world.lib().join("progs/roomprogs/bell.prg");
        // The second line fills the whole buffer of WriteToImmort.
        let long = "Ding ".repeat(110);
        let text = format!(
            ">command_prog(knock, ch=$n) {{\n Log(\"Bell\")\n Log(\"{long}\")\n return 1\n}}\n"
        );
        fs::write(file, text).unwrap();
        world
    }

    let god = |name, trust, invis_level| Save {
        trust,
        invis_level,
        god_info: [1, -1],
        log_flags: 0,
        ..in_room(GUARDS, name)
    };
    let steps: &[(&str, Lines)] = &[
        (
            "of nothing yet",
            &[(GOD, "setlog show"), (ANN, "page any nobody reads")],
        ),
        (
            "of some things",
            &[
                (GOD, "setlog"),
                (GOD, "setlog nothing"),
                (GOD, "setlog playerx"),
                (GOD, "setlog p"),
                (GOD, "setlog show"),
                (GOD, "setlog Player"),
                (GOD, "setlog pLAY"),
                (GOD, "setlog error"),
                (GOD, "setlog  show"),
            ],
        ),
        (
            "of all",
            &[
                (DEE, "setlog all"),
                (DEE, "setlog show"),
                (DEE, "setlog mprog"),
                (DEE, "setlog quilan"),
                (DEE, "setlog immort"),
                (DEE, "setlog connect"),
                (DEE, "setlog show"),
            ],
        ),
        (
            "on a channel",
            &[
                (EVE, "setlog all"),
                (EVE, "setlog none"),
                (EVE, "setlog error"),
                (EVE, "log"),
                (EVE, "setlog show"),
            ],
        ),
        (
            "a mortal asks",
            &[(BOB, "setlog all"), (BOB, "setlog show")],
        ),
        ("no such topic", &[(ANN, "help   no such topic here")]),
        (
            "edit a shared description",
            &[(GOD, "string c propann description")],
        ),
        (
            "shared description answers",
            &[(GOD, ".h no such topic here"), (GOD, "@")],
        ),
        (
            "add an extra",
            &[
                (GOD, "load o full 3022"),
                (GOD, "string obj sword description Brown tree"),
            ],
        ),
        (
            "extra description answers",
            &[(GOD, ".h no such topic here"), (GOD, "@")],
        ),
        ("put away the sword", &[(GOD, "chomp sword")]),
        (
            "for any god",
            &[(ANN, "page cancel any"), (ANN, "page any who reads $n")],
        ),
        (
            "with the channel",
            &[
                (EVE, "setlog all"),
                (EVE, "setlog connect"),
                (EVE, "channels"),
                (BOB, "page Any you do"),
            ],
        ),
        // A post reads the offline player before refusing the item, with the same notices
        // as a login. The sender does not learn what is in the save.
        ("an old recipient", &[(ANN, "post clasp propjan")]),
        ("a parcel", &[(ANN, "post ribbon propbob")]),
        (
            "a monster",
            &[
                (GOD, "force dummy mpkill"),
                (GOD, "force dummy mpset"),
                (GOD, "force dummy mpset state Vanished 1"),
                (GOD, "force dummy mpset var dummy word 1"),
                (GOD, "force dummy mpset state propann -37"),
                (GOD, "stat propann"),
                (GOD, ""), // Finish the report before the god changes which logs to read.
            ],
        ),
        // The newest connection goes first. The first knock comes before either switch, the next after both.
        (
            "the bell",
            &[(DEE, "knock"), (GOD, "setlog error"), (EVE, "setlog error")],
        ),
        (
            "it rings again",
            &[(DEE, "knock"), (GOD, "setlog error"), (EVE, "setlog error")],
        ),
        (
            "in a monster",
            &[
                (GOD, "switch dummy"),
                (ANN, "page cancel any"),
                (ANN, "page any is it you"),
                (GOD, "setlog show"),
                (GOD, "setlog all"),
                (GOD, "setlog show"),
                (ANN, "page cancel any"),
                (ANN, "page any or you"),
                (GOD, "return"),
                (GOD, "setlog show"),
            ],
        ),
        // The emperor asks for his ring before he knows whether anybody bows.
        ("an emperor", &[(DEE, "load m 3206")]),
        ("he looks for the ring", &[(ANN, "look")]),
        ("he has none", &[(ANN, "bow")]),
        ("the emperor goes", &[(DEE, "purge emperor")]),
    ];
    let mut people = people([GUARDS, PARK, GUARDS, GUARDS]);
    people[0].points.gold = 5000;
    people[0].objects.push(Object {
        name: b"clasp".to_vec(),
        extra_flags: game::world::flags::ItemFlags::NODROP.0 as i32,
        ..item(9, -1)
    });
    people[0].objects.push(Object {
        name: b"ribbon".to_vec(),
        ..item(7, -1)
    });
    people[2].affects.push(blessing_for(20, 7));
    people[2].objects.push(Object {
        vnum: 32060,
        name: b"relic".to_vec(),
        cost_per_day: 0,
        ..item(8, -1)
    });
    // No log yet, unlike in the other stories.
    people[3].log_flags = 0;
    let story = History::new("the log", seed, world);
    let mut fay = god(FAY, 10, 10);
    fay.log_flags = 0b1010; // player and error
    let mut story = with(story, people)
        .player(JAN, in_room(GUARDS, JAN), false)
        .player(DEE, god(DEE, 10, 0), false)
        .player(EVE, god(EVE, 3, 0), false)
        .player(FAY, fay, false)
        .log_in(ANN)
        .log_in(BOB)
        .log_in(GOD)
        .log_in(EVE)
        .log_in(DEE);
    let jan = story.players.iter_mut().find(|p| p.name == JAN).unwrap();
    let mut old = conformance::playable::named(jan.save.take().unwrap(), IDA);
    old.hpsystem = 0;
    jan.save = Some(old);
    let story = (steps.iter()).fold(story, |story, (name, lines)| told(story, name, lines));
    let lines: Lines = &[(GOD, "setlog connect"), (DEE, "setlog connect")];
    told(story, "of connections", lines)
        .log_in(CID)
        // The list of addresses reads even a playing character from their file.
        .step("find again", &[(GOD, "find !update all")], 4)
        .log_in(FAY)
        .hangs_up(CID, 5)
        .log_in(CID)
        // One at the password, one with a wrong one, and one that takes both over.
        .connects(CID, &[CID])
        .connects(CID, &[CID, "Another.1"])
        .log_in(CID)
        .step("cid goes", &[(CID, "quit")], 5)
        .step(
            "cid answers",
            &[
                (CID, "2"),
                (CID, ".h no such topic here"),
                (CID, "Cid has a relic."),
                (CID, "@"),
                (CID, "0"),
            ],
            8,
        )
        .connects(CID, &[CID, "a", "b", "c"])
        .step("the notice waits", &[(GOD, "events p aff")], 2)
        .step("propcid answers", &[(CID, "d")], 2)
        .step("the notice is gone", &[(GOD, "events p aff")], 2)
        .hangs_up(DEE, 5)
        .connects(DEE, &[DEE, PASSWORD])
        .stop()
}

/// The two worlds can start in different seconds. Old saves that bypass
/// the usual dates in History::player must still have identical bytes.
fn long_ago(save: &mut Save) {
    (save.birth, save.logon) = (1_580_000_000, 1_600_000_000);
}

/// Somebody who slept in this room, and is not hungry.
fn in_room(room: i32, name: &str) -> Save {
    let mut save = Save {
        in_room: room,
        home: room,
        conditions: [0, 24, 24],
        ..plain_character(name)
    };
    long_ago(&mut save);
    save
}

#[test]
fn comings_and_goings_are_the_same() {
    let not_yet = [];
    let told = tell_all(comings_and_goings, &not_yet);
    told.are_read_in(
        // Ida, Gear and Alias are known from boot. Each newcomer adds
        // one name, even after connecting twice. Cid adds just one too.
        &[
            (
                "ida sees her spells",
                IDA,
                "Spell : 'bless'\n\rSpell : 'armor'",
            ),
            ("ida drops one", IDA, "You drop thing 1."),
            ("ida looks again", IDA, "thing 2"),
            ("before bob", ANN, "Total number of registered players: 4\n"),
            (
                "bob is still there",
                ANN,
                "Total number of registered players: 5\n",
            ),
            (
                "time passes",
                CID,
                "Total number of registered players: 6\n",
            ),
        ],
        &[],
    );
    // Whoever is berserk by what they wear, and in no fight, leaves so, and reads nothing of it.
    for one in &told.tellings {
        let read = &one.read[&("cid goes".to_owned(), CID.to_owned())];
        assert!(read.contains("Goodbye, friend.."), "{read}");
        assert!(!read.contains("senses"), "{read}");
    }
    use conformance::inventory::behavior::{Observation, shows_behaviors};
    const TEST: &str = "stories::comings_and_goings_are_the_same";
    shows_behaviors(
        TEST,
        &[
            Observation::paired(
                "input",
                "text editor",
                TEST,
                "input:line_editor",
                "menu:description",
                "paired_story_matched",
                "paired_story_matched",
            ),
            Observation::paired(
                "menu",
                "choice 2: description",
                TEST,
                "nanny:choice_2",
                "menu:2",
                "paired_story_matched",
                "paired_story_matched",
            ),
            Observation::paired(
                "menu",
                "description, line by line",
                TEST,
                "nanny:CON_EXDSCR",
                "menu:description_lines",
                "paired_story_matched",
                "paired_story_matched",
            ),
        ],
    );
}

/// A bag begins to sound as soon as somebody buys it or makes it with a spell.
#[test]
fn new_things_sound_the_same() {
    let told = tell_all(new_things_that_sound, &[]);
    let sounds = "The bag sounds.";
    let reads = [("they listen", ANN, sounds), ("they listen", EVE, sounds)];
    told.are_read_in(&reads, &[("nothing is heard there", ANN, sounds)]);
}

#[test]
fn things_sound_from_the_same_pulse_on() {
    let told = tell_all(things_that_sound, &[]);
    told.are_read_in(
        &[
            ("two clocks", CID, "You carefully lay a sleep trap"),
            ("two clocks", CID, "You create a decompose aura"),
            ("a trap", GOD, " spevent 0"),
            ("an aura", GOD, " spevent 348"),
            ("cid ends the aura", CID, "De-activating decompose aura."),
            ("no aura", CID, "Your sleep trap goes off..."),
            ("no aura", GOD, "Pulse Events: ("),
            ("no trap", GOD, "Real Events: ("),
            ("ida reads of the closure", IDA, "Sorry, the game is locked"),
            ("still choosing", GOD, " affect 3 20 4 0"),
            ("bob writes", BOB, "Terminate with"),
            ("the bell answers", BOB, "0] Exit from Thieves World."),
            ("ordinary timers", GOD, " affect 76 0 0 4194304"),
            ("ordinary timers", GOD, " affect 1 "),
            ("a goblin follows", GOD, " charm\n\r"),
            ("the payment ends", GOD, "You stop paying for"),
            ("the payment ends", GOD, " charm\n\r"),
        ],
        &[
            ("a trap", GOD, " spevent 348"),
            ("an aura", GOD, " spevent 0"),
            ("no aura", GOD, " spevent "),
            ("no trap", GOD, " spevent "),
            ("ordinary timers", GOD, " charm\n\r"),
            (
                "the bell answers",
                BOB,
                "Your description could not be changed.",
            ),
        ],
    );
    let steps = ["ann comes in", "bob comes in", "cid comes in"];
    for one in &told.tellings {
        let by_luck = steps
            .iter()
            .zip(SOUNDING)
            .filter(|(step, (_, _, pulses))| one.drawn.contains(&(step.to_string(), (0, *pulses))));
        let by_luck: Vec<_> = by_luck.map(|(step, _)| *step).collect();
        assert_eq!(by_luck, ["bob comes in"], "with seed {}", one.seed);
        for (step, (name, _, pulses), drawn) in [
            ("ann leaves", SOUNDING[0], false),
            ("bob leaves", SOUNDING[1], true),
        ] {
            let read = &one.read[&(step.to_owned(), name.to_owned())];
            assert!(read.contains("Goodbye, friend.."), "{step}: {read}");
            assert_eq!(
                one.drawn.contains(&(step.to_owned(), (0, pulses))),
                drawn,
                "{step}"
            );
        }
        let end = &one.read[&("the last sound".to_owned(), GOD.to_owned())];
        assert!(end.contains("won't be seeing Propcid again."), "{end}");
        assert!(
            one.drawn
                .contains(&("the last sound".to_owned(), (0, SOUNDING[2].2)))
        );
        let first = &one.read[&("they listen".to_owned(), GOD.to_owned())];
        assert_eq!(first.matches(" affect ").count(), 2, "{first}");
        let fade = "Your bless spell fades .";
        for name in [FAY, IDA] {
            let ended = &one.read[&("the spell wears off".to_owned(), name.to_owned())];
            assert_eq!(ended.matches(fade).count(), 1, "{ended}");
        }
        for (step, count) in [
            ("while fay chooses", 1),
            ("fay hangs up", 0),
            ("still choosing", 1),
            ("nothing left here", 0),
            ("fay plays", 1),
            ("back at the menu", 0),
        ] {
            let text = &one.read[&(step.to_owned(), GOD.to_owned())];
            assert!(text.contains("Pulse Events: ("), "{step}: {text}");
            assert_eq!(
                text.matches(" affect 3 20 3 0").count(),
                count,
                "{step}: {text}"
            );
        }
        for (step, count) in [
            ("they listen", 3),
            ("near the hour", 3),
            ("after an hour", 3),
            ("one sound is gone", 2),
        ] {
            let text = &one.read[&(step.to_owned(), GOD.to_owned())];
            assert_eq!(
                text.matches(" object sound ").count(),
                count,
                "{step}: {text}"
            );
        }
    }
}

#[test]
fn a_crash_leaves_the_same_saves() {
    let not_yet = [];
    tell_all(crash, &not_yet);
    conformance::inventory::behavior::shows_behaviors(
        "stories::a_crash_leaves_the_same_saves",
        &[conformance::inventory::behavior::Observation::paired(
            "save",
            "characters in a crash",
            "stories::a_crash_leaves_the_same_saves",
            "save:panic_d",
            "crash_save",
            "panic_saves_matched",
            "panic_saves_matched",
        )],
    );
}

#[test]
fn the_same_hands_and_gold_at_blackjack() {
    let told = tell_all(blackjack, &[]);
    for one in &told.tellings {
        let read = |step: &str| &one.read[&(step.to_owned(), ANN.to_owned())];
        assert_eq!(
            read("before a wager")
                .matches("Bet how many coins?")
                .count(),
            2
        );
        // No card occurs twice in one pack. Even if the dealer busts, the
        // hole card must differ from the card that was already showing.
        let mut revealed = 0;
        for deal in read("another round").split("You are dealt:").skip(1) {
            let Some((before, after)) = deal.split_once("The dealer's hole card is ") else {
                continue;
            };
            let (_, visible) = before.split_once("The dealer is showing:").unwrap();
            let visible = visible.trim_start().lines().next().unwrap().trim();
            let (hidden, _) = after.split_once('.').unwrap();
            assert_ne!(visible, hidden, "a card appeared twice in {deal}");
            revealed += 1;
        }
        assert!(revealed > 0);
        // A peek after looking away or losing the link shows the original
        // two cards and the card that the dealer has face up.
        let hand = |step: &str, heading: &str| {
            let text = &one.read[&(step.to_owned(), BOB.to_owned())];
            let (_, rest) = text.rsplit_once(heading).expect("Bob sees his hand");
            let cards: Vec<_> = rest
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .take(4)
                .collect();
            assert_eq!(cards.len(), 4);
            assert_eq!(cards[2], "The dealer is showing:");
            cards
        };
        let dealt = hand("a hand", "You are dealt:");
        for step in ["the same hand", "on return"] {
            assert_eq!(hand(step, "You peek at your hand:"), dealt, "{step}");
        }
    }
    told.are_read_in(
        &[
            (
                "before play",
                GOD,
                "Current amount of gold in Casino Bank: 300000",
            ),
            (
                "before play",
                ANN,
                "not sitting at the blackjack table yet!",
            ),
            (
                "before play",
                BOB,
                "not sitting at the blackjack table yet.",
            ),
            ("no room", GOD, "table seems to be full"),
            ("no room", ANN, "Great, you have returned."),
            ("no room", CID, "You don't have that much money"),
            ("before a wager", ANN, "Bet how many coins?"),
            ("before a wager", ANN, "Your bets must be positive"),
            ("before a wager", ANN, "Minimum bet is 100 coins"),
            ("the same hand", BOB, "Beyond the table."),
            ("the same hand", BOB, "You peek at your hand:"),
            ("still full", GOD, "table seems to be full"),
            ("on return", BOB, "You peek at your hand:"),
            ("on return", BOB, "Its too late to change your bet"),
            ("another round", ANN, "The dealer shuffles"),
            ("no chair", ANN, "not sitting at the blackjack table yet."),
            ("no chair", GOD, "pull up a chair"),
            ("another sits", ANN, "table seems to be full"),
            ("rests", GOD, "decide to leave the blackjack table"),
            ("sleeps", ANN, "decide to leave the blackjack table"),
            ("the last chair", GOD, "table seems to be full"),
            ("after quitting", GOD, "pull up a chair"),
            ("another sits", GOD, "left a table he was not at!"),
            ("the seat waits", IVY, "table seems to be full"),
            ("a god takes Dee out", IVY, "disintegrates"),
            ("the seat is free", IVY, "pull up a chair"),
            ("stands", BOB, "decide to leave the blackjack table"),
            ("outside", BOB, "So you think you are in a casino?"),
        ],
        &[
            ("still full", GOD, "shuffles"),
            ("on return", BOB, "shuffles"),
            ("no chair", GOD, "table seems to be full"),
            ("another sits", ANN, "left a table he was not at!"),
            ("the seat is free", IVY, "table seems to be full"),
        ],
    );
}

/// Changing office keeps the visitor in the cafe. Leaving and coming back
/// as a mortal brings the food from the ordinary room reset.
fn visitors(seed: u64) -> History {
    fn world(label: &str) -> World {
        let world = empty_world(label);
        edit(&world, "tinyworld.zon", 480, |zone| {
            assert!(zone.contains("3147 10 6"));
            // A food reset with -1 is certain, even after the initial load.
            zone.replace("3147 10 6", &format!("3147 10 1\nO 0 {BREAD} -1 {CAFE}"))
        });
        // Shift stops counting the new wolf before storage wakes.
        // Another loaf arrives only if the leader and follower both fit.
        let zones = world.lib().join("tinyworld.zon");
        let pack = format!("M 0 60 1 {GUARDS}\nC 1 60 2 0\nO 1 {BREAD} -1 {CAFE}");
        let mut files = format!("#0\nStore~\n3 99 0\n{pack}\nS\n").into_bytes();
        files.extend(fs::read(&zones).unwrap());
        fs::write(zones, files).unwrap();
        world
    }
    let god = |name, trust| Save {
        trust,
        god_info: [1, -1],
        ..in_room(GROCER, name)
    };
    let change = if seed == SEEDS[0] {
        "@set trust propeve 0"
    } else {
        "wizset init propeve noposition"
    };
    let mut cid = knows(in_room(GROCER, CID), Class::Shifter, &[Skill::Shift]);
    (cid.level, cid.max_level) = ([60; 16], [60; 16]);
    (cid.points.hit, cid.points.mana) = (50, 900);
    cid.objects = vec![sample(0, "a wolf", 60)];
    History::new("visitors", seed, world)
        .player(GOD, god(GOD, 10), false)
        .player(EVE, god(EVE, 5), false)
        .log_in(GOD)
        .log_in(EVE)
        .step("visit", &[(GOD, "goto 3106"), (EVE, "goto 3106")], 5)
        .step(
            "still a god",
            &[(GOD, "@set trust propeve 3"), (GOD, "get bread")],
            5,
        )
        .step("a mortal", &[(GOD, change)], 5)
        .step("same cafe", &[(GOD, "get bread"), (EVE, "look room")], 5)
        .step(
            "away from the cafe",
            &[(GOD, "goto 3010"), (GOD, "transfer propeve")],
            5,
        )
        .step(
            "back to the cafe",
            &[(GOD, "goto 3106"), (GOD, "transfer propeve")],
            5,
        )
        .step("breakfast", &[(GOD, "get bread")], 5)
        .player(CID, cid, false)
        .log_in(CID)
        .step(
            "no more bread",
            &[(GOD, "get bread"), (CID, "drop sample")],
            5,
        )
        .step(
            "a wolf",
            &[(CID, "shift sample"), (CID, "shift sample")],
            60,
        )
        .step("the pack", &[(GOD, "get bread"), (CID, "return")], 5)
        // A visit starts the timer. Clearing its fields changes where it takes
        // everybody on the last stroke, even when that destination is the Void.
        .step(
            "a clock in the cafe",
            &[
                (GOD, "edit tele 12 3110 1"),
                (GOD, "goto 3010"),
                (GOD, "goto 3106"),
            ],
            6,
        )
        .step(
            "before the last stroke",
            &[(GOD, "edit tele 0 0 0"), (EVE, "look room")],
            4,
        )
        .step("the last stroke", &[], 14)
        .step(
            "after the last stroke",
            &[(GOD, "look room"), (EVE, "look room")],
            4,
        )
        // The first player is new. The two who have played before slept
        // in the academy and have it as their home.
        .step("no academy", &[(GOD, "purge room 1800")], 3)
        .newcomer(GUS)
        .makes(GUS)
        .step("first lessons", &[(GUS, "1")], 5)
        .step("no first room", &[(GUS, "look room")], 3)
        .step(
            "no portals",
            &[(GOD, "purge room 3001"), (GOD, "purge room 1000")],
            5,
        )
        .player(ANN, in_room(1800, ANN), false)
        .player(
            BOB,
            Save {
                trust: 5,
                ..in_room(1800, BOB)
            },
            false,
        )
        .log_in(ANN)
        .log_in(BOB)
        .step(
            "no other start",
            &[(ANN, "look room"), (BOB, "look room")],
            4,
        )
        .stop()
}

/// A sweep, before anybody has been idle long enough to go to Limbo.
/// One connected player holds the zone open for both. The god is elsewhere.
fn swept(seed: u64) -> History {
    fn world(label: &str) -> World {
        let world = empty_world(label);
        edit(&world, "tinyworld.zon", 480, |zone| {
            assert!(zone.contains("3147 10 6"));
            let arrives = format!("M 0 {DUMMY} 1 {CAFE}\nC 1 {DUMMY} 2 0");
            zone.replace(
                "3147 10 6",
                &format!("3147 0 1\nO 0 {BREAD} -1 {CAFE}\n{arrives}"),
            )
        });
        edit(&world, "tinyworld.mob", DUMMY, toughen);
        world
    }
    let god = Save {
        trust: 10,
        god_info: [1, -1],
        log_flags: ALL_OF_THE_LOG,
        ..in_room(GROCER, GOD)
    };
    let mut eve = knows(in_room(GROCER, EVE), Class::Shifter, &[Skill::Melt]);
    (eve.level, eve.max_level) = ([60; 16], [60; 16]);
    (eve.points.hit, eve.points.mana) = (50, 900);
    eve.trust = 5;
    eve.god_info = [1, -1];
    let hour = usize::from(PULSES_IN_AN_HOUR);
    History::new("swept", seed, world)
        .player(GOD, god, false)
        .player(ANN, in_room(CAFE, ANN), false)
        .player(BOB, in_room(PARK, BOB), false)
        .log_in(GOD)
        .step("a god listens", &[(GOD, "setlog all")], 4)
        .log_in(ANN)
        .log_in(BOB)
        .hangs_up(BOB, 5)
        .step("one still plays", &[], 3 * hour + 4)
        .step("before the sweep", &[(ANN, "look room")], 4)
        .hangs_up(ANN, 5)
        .step("neither plays", &[], 2 * hour)
        .connects(BOB, &[BOB, PASSWORD])
        .step("back alone", &[(BOB, "look room")], 4)
        .connects(ANN, &[ANN, PASSWORD])
        .step(
            "back together",
            &[(ANN, "look room"), (BOB, "look room")],
            4,
        )
        // A shape made here does not enter as a player. The return
        // does bring the player into the room from the store.
        .player(EVE, eve, false)
        .log_in(EVE)
        .step(
            "visiting a sleeping room",
            &[
                (GOD, "goto 3106"),
                (GOD, "transfer propeve"),
                (GOD, "@set trust propeve 0"),
            ],
            7,
        )
        .step("still here", &[(EVE, "look room"), (GOD, "get bread")], 4)
        .step("a shape stays", &[(EVE, "melt"), (EVE, "melt")], 60)
        .step("not an entry", &[(GOD, "get bread")], 4)
        .step("the body enters", &[(EVE, "return")], 5)
        .step("up again", &[(EVE, "look room"), (GOD, "get bread")], 4)
        .stop()
}

#[test]
fn whoever_waits_goes_to_the_same_void() {
    let not_yet = [];
    let floating = "You are floating in nothing!!!";
    let away = "You have been idle, and are pulled into a void.";
    let court = "The new court";
    let waited = tell_all(waiting, &not_yet);
    let fades = "Some magic fades away from ";
    waited.are_read_in(
        &[
            ("propbob answers", BOB, fades),
            ("propbob answers", GOD, fades),
            (
                "a god looks who waits",
                GOD,
                "Max Connected: 3,  Current Connected: 2",
            ),
            (
                "where they were",
                GOD,
                "Max Connected: 3,  Current Connected: 3",
            ),
            ("both go to limbo", ANN, away),
            ("both go to limbo", BOB, away),
            ("the old numbers", ANN, floating),
            ("the old numbers", BOB, court),
            ("after the court", ANN, floating),
            ("after the court", BOB, "Park Cafe"),
            ("no limbo or temple", ANN, "has teleported you!"),
            ("no limbo or temple", BOB, "has teleported you!"),
            ("the ship is gone", ANN, away),
            ("the ship is gone", BOB, "The pirate quest is now over."),
            ("neither room", ANN, floating),
            ("neither room", BOB, floating),
        ],
        &[
            ("the old numbers", ANN, court),
            ("the old numbers", BOB, floating),
            ("after the court", BOB, court),
            ("the ship is gone", BOB, away),
        ],
    );

    for one in &waited.tellings {
        let answers = &one.read[&("propbob answers".to_owned(), BOB.to_owned())];
        // The same name covers the first login and the later returns.
        let (_, back) = answers.split_once("Reconnecting.").unwrap();
        let (before, _) = back.split_once(fades).unwrap();
        assert!(before.contains("Last connected from: "), "{back}");
    }

    let visit = tell_all(visitors, &not_yet);
    let bread = "You get a loaf of bread";
    visit.are_read_in(
        &[
            ("still a god", GOD, "trust set to 3."),
            ("same cafe", EVE, "Park Cafe"),
            ("back to the cafe", EVE, "Park Cafe"),
            ("breakfast", GOD, bread),
            ("a wolf", CID, SHIFT[0]),
            ("the pack", GOD, bread),
            ("before the last stroke", EVE, "Park Cafe"),
            ("after the last stroke", EVE, floating),
            ("after the last stroke", GOD, floating),
            ("first lessons", GUS, "Welcome to Thieves World."),
            ("first lessons", GUS, floating),
            ("no first room", GUS, floating),
            ("no other start", ANN, floating),
            ("no other start", BOB, floating),
        ],
        &[
            ("still a god", GOD, bread),
            ("same cafe", GOD, bread),
            ("no more bread", GOD, bread),
            ("before the last stroke", EVE, floating),
            ("after the last stroke", EVE, "Park Cafe"),
        ],
    );
    for one in &visit.tellings {
        let read = &one.read[&("a mortal".to_owned(), GOD.to_owned())];
        let result = if one.seed == SEEDS[0] {
            "trust set to 0."
        } else {
            "is now a noposition with default god commands."
        };
        assert!(read.contains(result), "{read}");
    }

    let told = tell_all(swept, &not_yet);
    let leaves = "[clean_one_room: Sending character to the void]";
    told.are_read_in(
        &[
            ("before the sweep", ANN, "Park Cafe"),
            (
                "neither plays",
                GOD,
                "[Zone swapped with pc present -- linkdead?]",
            ),
            ("neither plays", GOD, leaves),
            ("back alone", BOB, floating),
            ("back together", ANN, floating),
            ("back together", BOB, floating),
        ],
        &[("one still plays", GOD, leaves)],
    );
    told.are_read_in(
        &[
            ("visiting a sleeping room", GOD, "trust set to 0."),
            ("still here", EVE, "Park Cafe"),
            ("a shape stays", EVE, "melts into a formless pool!"),
            ("the body enters", EVE, "You solidify and return"),
            ("up again", EVE, "Park Cafe"),
            ("up again", GOD, bread),
        ],
        &[
            ("still here", GOD, bread),
            ("not an entry", GOD, bread),
            ("the body enters", EVE, "now follows"),
        ],
    );
    for one in &told.tellings {
        let told = &one.read[&("neither plays".to_owned(), GOD.to_owned())];
        assert_eq!(told.matches(leaves).count(), 2);
        let seen = &one.read[&("the body enters".to_owned(), GOD.to_owned())];
        let (before, _) = seen.split_once("begins to stir").expect("the return");
        assert!(before.contains("now follows"), "{seen}");
    }
}

/// Which of these are never done in what was seen.
fn never_done(seen: &Seen, all: impl Iterator<Item = Called>) -> Vec<String> {
    let all: BTreeSet<_> = all.map(|what| format!("{what:?}")).collect();
    all.difference(&seen.called).cloned().collect()
}

/// What the stories [`commands`] and [`gods`] come to that is not ported yet.
const NOT_YET_IN_COMMANDS: [&str; 0] = [];
const NOT_YET_IN_GODS: [&str; 0] = [];

/// Who has read none of the texts that a use of a skill can have.
fn unread(told: &Told, all: &[Uses]) -> Vec<String> {
    let mut wrong = Vec::new();
    for one in &told.tellings {
        for uses in all {
            for (who, line, texts) in *uses {
                let read = &one.read[&(uses[0].1.to_owned(), who.to_string())];
                if !texts.is_empty() && !texts.iter().any(|text| read.contains(text)) {
                    wrong.push(format!("{who} types {line:?} and reads {read:?}"));
                }
            }
        }
    }
    wrong
}

/// The commands that the server in Rust does and that somebody types in these.
fn typed(all: &[&[Uses]]) -> Vec<Called> {
    let lines = all.iter().copied().flatten().copied().flatten();
    let words = lines.filter_map(|(_, line, _)| line.split(' ').next());
    let typed: BTreeSet<_> = words
        .filter_map(|word| Command::find(word.as_bytes()))
        .map(|command| Called::Command(command.handler()))
        .collect();
    Called::all().filter(|what| typed.contains(what)).collect()
}

/// Tells the stories of these uses. Everybody reads one of the texts, and the server in Rust does every
/// command in them: so [`commands_do_the_same`] need not.
fn uses_do_the_same<const N: usize>(stories: [(Story, &[Uses]); N]) -> Paired {
    let not_yet: &[&str] = &[];
    let all = tell_each(stories.map(|(story, _)| (story, not_yet)));
    let both = paired(&all);
    let mut called = Seen::default();
    let mut wrong = Vec::new();
    for (told, (_, uses)) in all.into_iter().zip(stories) {
        wrong.append(&mut unread(&told, uses));
        called.called.extend(told.seen.called);
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let typed = typed(&stories.map(|(_, uses)| uses));
    let never = never_done(&called, typed.into_iter());
    assert!(never.is_empty(), "were refused each time: {never:?}");
    both
}

/// A name that shares a handler can be missing even when that handler runs.
fn shared_words() -> impl Iterator<Item = Command> {
    Command::all().filter(Command::is_original).filter(|word| {
        matches!(
            word.handler(),
            Handler::Action | Handler::Comm | Handler::NotHere | Handler::Plrtog
        )
    })
}

fn shared(seed: u64) -> History {
    let [mut ann, bob, _, mut god] = people([GUARDS; 4]);
    ann.objects.clear();
    ann.flags = 0;
    god.trust = 10;
    god.channels = 0;
    god.flags = 0;
    god.log_flags = 0;
    let mut story = History::new("shared words", seed, empty_world)
        .player(ANN, ann, false)
        .player(BOB, bob, false)
        .player(GOD, god, false)
        .log_in(ANN)
        .log_in(BOB)
        .log_in(GOD)
        .step("in the room", &[(ANN, "' the green bell")], 3)
        .step("quietly", &[(ANN, "shadow propbob")], 3)
        .step("without a target", &[(GOD, "slay")], 3);
    for (handler, who, step) in [
        (Handler::Action, ANN, "gestures"),
        (Handler::Comm, GOD, "channels"),
        (Handler::NotHere, GOD, "no service"),
        (Handler::Plrtog, ANN, "switches"),
    ] {
        let lines: Vec<_> = shared_words()
            .filter(|word| word.handler() == handler)
            .map(|word| (who, word.name()))
            .collect();
        for part in lines.chunks(16) {
            story = story.step(step, part, part.len() + 3);
        }
    }
    story
        .step("keep the switches", &[(ANN, "flags"), (ANN, "save")], 6)
        .stop()
}

#[test]
fn the_other_names_do_the_same() {
    let all = tell_all(shared, &[]);
    let both = paired([&all]);
    let names = shared_words().map(Command::name);
    for word in names.chain(["'", "slay", "shadow", "flags"]) {
        assert!(both.0.contains(word), "no pair for {word}");
    }
    both.shows_paired_commands("stories::the_other_names_do_the_same");
    all.are_read_in(
        &[
            ("in the room", BOB, "the green bell"),
            ("quietly", ANN, "You start shadowing"),
            ("without a target", GOD, "Kill who?"),
            (
                "channels",
                GOD,
                "You will not hear the think channel anymore.",
            ),
            ("channels", GOD, "You will now hear the think channel."),
            ("switches", ANN, "You will now split any gold you get."),
            (
                "keep the switches",
                ANN,
                "BRIEF COMPACT DISPLAY AGGR NOTELL AUTOEXIT AUTOLOOT AUTOSPLIT \
                 AUTOGOLD SUMMON AUTOASSIST",
            ),
        ],
        &[
            ("quietly", BOB, "starts following you."),
            ("switches", ANN, "You will no longer split gold you get."),
        ],
    );
    for one in &all.tellings {
        let read = |step: &str, who: &str| &one.read[&(step.to_owned(), who.to_owned())];
        let channels = read("channels", GOD);
        for word in shared_words().filter(|word| word.handler() == Handler::Comm) {
            let name = match word.name() {
                "think" | ";" => continue, // On and off in the same step, checked above.
                "rprumor" => "rumor (IC)",
                name => name,
            };
            let deaf = format!("You will not hear the {name} channel anymore.");
            assert_eq!(channels.matches(deaf.as_str()).count(), 1, "{name}");
        }
        let quiet = read("gestures", ANN).matches("That action is not supported.");
        assert_eq!(quiet.count(), 11);
        let away = read("no service", GOD).matches("Sorry, but you cannot do that here!");
        assert_eq!(away.count(), 13);
    }
}

#[test]
fn skills_do_the_same() {
    let combat = [ATTACKS, FIRE_AURA, THE_DUEL].concat();
    uses_do_the_same([(skills, SKILLS), (attacks, &combat)])
        .shows_paired_commands("stories::skills_do_the_same");
}

#[test]
fn throws_and_holds_do_the_same() {
    uses_do_the_same([(throws, THROWS), (holds, HOLDS)])
        .shows_paired_commands("stories::throws_and_holds_do_the_same");
}

/// A god loads a standing player with a wound that a fresh login would have healed.
#[test]
fn a_door_stuns_a_player_loaded_with_an_old_wound() {
    fn doors(label: &str) -> World {
        let world = city_with_an_arena(label);
        edit(&world, "tinyworld.wld", CAFE, |room| {
            let rest = room.strip_suffix("S\n").unwrap();
            // The other door is closed, locked and pickproof.
            format!("{rest}D0\n~\nbarrier~\n39 -1 {GROCER}\nS\n")
        });
        world
    }
    for (seed, hit, line, effect) in [
        (1, -3, "doorbash hatch", "and it bursts open!"),
        (2, -11, "doorbash barrier", "with no effect"),
    ] {
        let trial = |seed| {
            let god = Save {
                trust: 10,
                god_info: [1, -1],
                log_flags: 0,
                ..in_room(CAFE, GOD)
            };
            let mut fay = expert(CAFE, FAY, Class::Warrior, &[Skill::DoorBash]);
            fay.points.hit = hit;
            // APPLY_DOORBASH raises the capped 90 to 100 for the ordinary hatch.
            fay.affects = vec![blessing_for(73, 10)];
            let stat = &[(GOD, "stat propfay"), (GOD, ""), (GOD, "0")];
            History::new("an old wound", seed, doors)
                .player(GOD, god, false)
                .player(FAY, fay, false)
                .log_in(GOD)
                .step(
                    "load",
                    &[(GOD, "close hatch"), (GOD, "load player propfay")],
                    5,
                )
                .connects(FAY, &[FAY, PASSWORD])
                .step("before", stat, 6)
                .step("charge", &[(FAY, line)], 3)
                .step("after", stat, 6)
                .stop()
        };
        tell_with(trial, &[], &[seed]).are_read_in(
            &[
                ("load", GOD, "out of the smoke steps Propfay!"),
                ("before", GOD, &format!("Hit p.:[{hit}/")),
                ("before", GOD, "Move p.:[9000/"),
                ("before", GOD, "Position: Standing,"),
                ("charge", FAY, effect),
                ("after", GOD, "Hit p.:[0/"),
                ("after", GOD, "Position: Stunned,"),
            ],
            &[],
        );
    }
}

/// Count a new player after their first save, with one monster in the world.
fn census(seed: u64) -> History {
    let [_, _, _, god] = people([GUARDS; 4]);
    History::new("world", seed, |label| {
        world_with(label, &[&format!("M 0 {DUMMY} 1 {GUARDS}")])
    })
    .player(GOD, god, false)
    .newcomer(GUS)
    .log_in(GOD)
    .makes(GUS)
    .step("a new player", &[(GUS, "1"), (GUS, "save")], 8)
    .step("world", &[(GOD, "world")], 4)
    .stop()
}

/// The C++ clock is reconstructed at startup. At one in the morning
/// update_time is called, but leaves an earlier time file alone.
fn early_hour(seed: u64) -> History {
    fn world(label: &str) -> World {
        let world = world_with(label, &["M 0 545 1 3111", "O 0 3010 1 3111"]);
        edit(&world, "tinyworld.mob", WALKER, |_| {
            format!(
                "#{WALKER}\nhound~\na hound~\nA hound is here.\n~\nGrey.\n~\n\
                 2 0 0 L 2\n2 20 10 50 1d2+0\n10 50\n8 8 0\n\
                 A hound barks.\n~\nA hound barks nearby.\n~\n"
            )
        });
        // Both belong to the same room and ask for every round. The
        // 60 pulses of the wait contain six rounds even across an hour.
        let files = world.lib().join("progs");
        fs::write(files.join("objprog.ini"), "3010 loaf\n").unwrap();
        fs::write(
            files.join("objprogs/loaf.prg"),
            ">rand_prog(100, 1) {\n SendToRoom(\"A loaf rises.\", 3111)\n}\n",
        )
        .unwrap();
        give_room_script(
            &world,
            ROAD,
            "leaves",
            ">rand_prog(100, 1) {\n SendToRoom(\"A leaf falls.\", 3111)\n}\n",
        );
        let scripts = world.lib().join("mobprogs");
        fs::write(scripts.join("mobprog.ini"), "545 dummy").unwrap();
        let calls = ">weather_prog 1\nsay The first bell rings.\n~\n\
                     >weather_prog 2\nsay The second bell rings.\n~\n@\n";
        fs::write(scripts.join("dummy.prg"), calls).unwrap();
        fs::write(world.lib().join("time"), b"the old clock\n").unwrap();
        world
    }
    // A little more than fifty pulses to one, with either seed.
    let seed = 1_775 + seed;
    let start = UnixTime((START + seed) as i64);
    assert_eq!(game::calendar::Date::at(start).unwrap().hour(), 0);
    let god = Save {
        trust: 10,
        god_info: [1, -1],
        log_flags: 0,
        ..in_room(ROAD, GOD)
    };
    History::new("an earlier time", seed, world)
        .player(ANN, in_room(ROAD, ANN), false)
        .player(GOD, god, false)
        .log_in(ANN)
        .step("before one", &[(ANN, "time")], 4)
        .step("one strikes", &[], 60)
        .step("after one", &[(ANN, "time")], 4)
        .log_in(GOD)
        .step("a hound comes", &[(GOD, "load m 546")], 3)
        .step("the first bark", &[(GOD, "events p sound")], 15)
        .step("the second bark", &[(GOD, "events p sound")], 15)
        .step("the third bark", &[(GOD, "events p sound")], 2)
        .stop()
}

/// Whoever connects a command to the server in Rust adds it to [`COMMANDS`] or [`OF_GODS`], and a skill to
/// [`SKILLS`] or [`ATTACKS`].
#[test]
fn commands_do_the_same() {
    for all in [COMMANDS, OF_GODS] {
        assert!(
            all.is_sorted_by_key(|(name, _)| name),
            "COMMANDS and OF_GODS in conformance/tests/suite/stories.rs are in the order of the alphabet"
        );
    }
    let not_yet: &[&str] = &[];
    let [mut told, by_positions, shoots, counted] = tell_each([
        (commands, &NOT_YET_IN_COMMANDS),
        (positions, not_yet),
        (afar, not_yet),
        (census, not_yet),
    ]);
    let bell = tell_all(early_hour, not_yet);
    bell.are_read_in(
        &[
            ("before one", ANN, "It is 12 o'clock am, on "),
            ("after one", ANN, "It is 1 o'clock am, on "),
        ],
        &[],
    );
    assert!(paired([&bell]).0.contains("time"));
    for telling in &bell.tellings {
        let read = &telling.read[&("one strikes".to_owned(), ANN.to_owned())];
        assert_eq!(read.matches("The first bell rings.").count(), 1);
        assert_eq!(read.matches("A loaf rises.").count(), 6);
        assert_eq!(read.matches("A leaf falls.").count(), 6);
        // The hound can bark during a turn too. Read the actual pulse
        // of each request, even when chance keeps it quiet.
        let due = |step: &str| {
            let text = &telling.read[&(step.to_owned(), GOD.to_owned())];
            let mut found = text.lines().filter_map(|line| {
                let (head, _) = line.split_once(" sound ")?;
                head.split_whitespace().next_back()?.parse::<u16>().ok()
            });
            let one = found.next().expect("a hound's sound timer");
            assert!(found.next().is_none(), "{text}");
            one
        };
        let first = due("the first bark");
        assert_eq!(due("the second bark"), (first + 15) % 300);
        assert_eq!(due("the third bark"), (first + 30) % 300);
        assert!(!telling.is_read("The second bell rings."));
    }
    let census = paired([&counted]);
    for word in ["save", "world"] {
        assert!(census.0.contains(word), "no pair for {word}");
    }
    let both = paired([&told, &by_positions, &shoots, &counted]);
    for word in ["say", "tell", "reply", "rumor", "alias", "unalias"] {
        assert!(both.0.contains(word), "no pair for {word}");
    }
    for one in &told.tellings {
        let read = &one.read[&("alias".to_owned(), ANN.to_owned())];
        let (listed, after) = read.split_once("hey: say hello").expect("alias is listed");
        let unknown = "Wanna try typing that again?";
        assert!(!listed.contains(unknown));
        assert_eq!(after.matches(unknown).count(), 1);
    }
    told.are_read_in(&[("alias", BOB, "hello")], &[]);
    told.are_read_in(
        &[("guild", GOD, "there are no empty guild slots")],
        &[("guild", GOD, "COYOTE")],
    );
    told.are_read_in(
        &[(
            "they stay or go",
            BOB,
            "You have to write quit - no less, to quit!",
        )],
        &[],
    );
    for word in ["color", "more"] {
        assert!(both.0.contains(word), "no pair for {word}");
    }
    told.are_read_in(
        &[
            ("color", BOB, "ANSI color mode off."),
            ("more", BOB, "No output will be paged."),
            ("more", BOB, "Some output will now be paged."),
        ],
        &[],
    );
    told.are_read_in(
        &[
            ("world", ANN, "Total number of rooms in world:"),
            ("world", GOD, "Max Connected:"),
            ("world", GOD, "Perform pirate quest:"),
        ],
        &[("world", ANN, "Max Connected:")],
    );
    told.are_read_in(
        &[
            ("quaff", ANN, "You quaff "),
            ("quickdraw", ANN, "You don't seem to have the thing."),
            ("quickdraw", ANN, "You don't seem to have the bread."),
        ],
        &[
            ("read", ANN, "You don't seem to have"),
            ("read", ANN, "contains the text for:"),
            ("read", GOD, "Illegal Spell #0"),
            ("read", GOD, "  bless"),
        ],
    );
    let book =
        "A worn book contains the text for:\n\r  armor\n\r  Illegal Spell #-7\n\r  strength\n\r";
    told.are_read_in(
        &[
            ("read", ANN, "Look at what?"),
            ("read", BOB, book),
            ("read", BOB, "look at the rain\n\rtake shelter."),
            ("read", GOD, book),
            ("read", GOD, "You do not see that here."),
        ],
        &[
            ("read", BOB, "Illegal Spell #0"),
            ("read", BOB, "  bless"),
            ("read", GOD, "take shelter."),
        ],
    );
    // From the berry of bob.
    told.are_read(&[
        "You make a face like a fish.",
        "You kneel upon one knee and look for traces of your quarry.",
    ]);
    let private = "a little privacy";
    told.are_read_in(
        &[
            ("laston", ANN, "I don't have ESP."),
            ("laston", ANN, "Are you sure you know this person?"),
            ("laston", ANN, "seen Propbob recently."),
            ("laston", ANN, private),
            ("laston", BOB, private),
            ("laston", BOB, "Are you sure you know this person?"),
            ("laston", GOD, "seen Propann recently."),
            (
                "laston",
                GOD,
                "Propdee was last seen Sun Sep 13 12:26:40 2020.",
            ),
            ("laston", GOD, "and was logged in from inn.example."),
        ],
        &[
            ("laston", BOB, "was last seen"),
            ("laston", BOB, "seen Propbob recently."),
            ("laston", BOB, "logged in from"),
            ("laston", GOD, "Propann was last seen"),
        ],
    );
    told.are_read_in(
        &[
            ("wimpy", ANN, "your wimpy level is set to 20 hit points."),
            ("wimpy", BOB, "your wimpy level is set to 1 hit points."),
            ("wimpy", BOB, "your wimpy level is set to 32767 hit points."),
            ("wimpy", BOB, "your now in default wimpy mode."),
        ],
        &[],
    );
    told.are_read_in(
        &[
            ("they talk", BOB, "hello all"),
            ("they talk", BOB, "tells you 'where'"),
            ("bob replies", ANN, "tells you 'here'"),
            ("the channels", CID, "they are deaf"),
            ("the channels", GOD, "they are deaf"),
            ("the first line", BOB, "It's blank."),
            ("the first line", BOB, "Ok.. go ahead and write.."),
            ("the first line", ANN, "begins to jot down a note."),
            ("while writing", BOB, "tells you 'keep dry'"),
            ("while writing", BOB, "Saving."),
            (
                "while writing",
                BOB,
                "written upon it:\n\r\n\rlook at the rain",
            ),
            ("the last line", BOB, "look at the rain\n\rtake shelter."),
            ("the last line", BOB, "Saving."),
            ("the last line", GOD, "You do not see that here."),
            (
                "the last line",
                BOB,
                "There's something written on it already.",
            ),
        ],
        &[
            ("they talk", CID, "tells you 'where'"),
            ("bob replies", CID, "tells you 'here'"),
            ("while writing", ANN, "can't hear you"),
            ("while writing", BOB, "take shelter."),
            ("while writing", BOB, "SAVE FAILED"),
            ("the last line", BOB, "SAVE FAILED"),
            ("the last line", BOB, "take shelter.@"),
            ("the last line", GOD, "look at the rain"),
            ("the last line", GOD, "take shelter."),
        ],
    );
    told.are_read_in(
        &[
            ("a god writes the news", ANN, "Wanna try typing that again?"),
            ("a god writes the news", BOB, "Wanna try typing that again?"),
            (
                "a god writes the news",
                GOD,
                "There is no file to be saved.",
            ),
            ("a god writes the news", GOD, "Writing news."),
            ("a god writes the news", GOD, "Filename: news"),
            ("a god writes the news", GOD, "look out, it rains."),
            ("a god writes the news", GOD, "NEWS saved."),
            ("the files again", GOD, "I don't recognize that name."),
            ("the files again", GOD, "Actions/Socials re-loaded."),
            ("the files again", GOD, "Help Table Reloaded"),
            ("the files again", GOD, "Messages re-loaded."),
            ("the files again", GOD, "News re-loaded."),
            ("the files again", GOD, "IMOTD re-loaded."),
            ("the files again", GOD, "Policy re-loaded."),
            ("the files again", GOD, "Poses re-loaded."),
            ("the files again", GOD, "TWStory re-loaded."),
        ],
        &[],
    );
    let seen = &mut told.seen;
    shoots.are_read(&["roars angrily and charges!"]);
    let wrong = unread(&shoots, AFAR);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    seen.called.extend(shoots.seen.called);
    let told = by_positions;
    told.are_read_in(
        &[
            ("one floats", GOD, "You are a coward and will flee at"),
            ("one floats", GOD, "Wimpy Value: 31"),
        ],
        &[("one floats", GOD, "being a brave adventurer")],
    );
    seen.called.extend(told.seen.called.clone());
    let floats = None;
    let rows = (Position::ALL.iter().copied().map(Some).chain([floats]))
        .flat_map(|from| Posture::ALL.map(|does| posture::change(from, does)));
    let texts = rows.flatten().map(|row| {
        let (Own::Act(text) | Own::Told(text)) = row.own;
        text.trim_start_matches("$Cy").trim_end_matches("$CN")
    });
    told.are_read(&texts.collect::<Vec<_>>());
    told.are_read(&[
        "This creature is already riding.",
        "You dismount from ",
        "You hop on ",
        "Mount what?",
        "You can't ride that!",
        "This beast is already ridden.",
    ]);
    for one in &told.tellings {
        // Two ordinary beardogs share a line. The one in which the god walks has its own.
        let left = &one.read[&("ann leads them east".to_owned(), BOB.to_owned())];
        assert_eq!(left.matches("beardog leaves east.").count(), 2, "{left}");
        for step in ["up", "and wakes"] {
            let read = &one.read[&(step.to_owned(), ANN.to_owned())];
            assert!(
                read.contains("Not while riding"),
                "seed {}, {step}: {read}. They read {:#?}",
                one.seed,
                one.read
            );
        }
    }
    let of_gods = of_gods();
    let is_command = |what: &Called| matches!(what, Called::Command(_));
    // Of these the two tests above ask it.
    let elsewhere = typed(&[SKILLS, ATTACKS, FIRE_AURA, THE_DUEL, THROWS, HOLDS]);
    let of_players = |what: &Called| {
        is_command(what)
            && !is_for_programs(what)
            && !of_gods.contains(what)
            && !elsewhere.contains(what)
    };
    let never = never_done(seen, Called::all().filter(of_players));
    assert!(
        never.is_empty(),
        "The server in Rust does these commands, and nothing compares them with C++: {never:?}. Give each \
         an entry in COMMANDS or OF_GODS, in conformance/tests/suite/stories.rs, or in SKILLS or \
         ATTACKS if it is a skill. If it has one, it was refused there."
    );
    both.shows_paired_commands("stories::commands_do_the_same");
    use conformance::inventory::behavior::{Observation, shows_behaviors};
    const TEST: &str = "stories::commands_do_the_same";
    let entries: &[(&str, &str, &str, &str)] = &[
        ("input", "alias", "input:alias", "cmd:alias"),
        ("loop", "calendar saved", "loop:calendar_save", "hour_tick"),
        (
            "loop",
            "random object programs",
            "loop:obj_rand_prog",
            "pulse_mobile",
        ),
        (
            "loop",
            "random room programs",
            "loop:room_rand_prog",
            "pulse_mobile",
        ),
        ("timer", "sound of a mob", "timer:mob_sound", "pulse_mobile"),
        ("save", "calendar", "save:calendar", "hour_tick"),
        ("save", "guilds", "save:guilds", "cmd:guild"),
        ("save", "file by a god", "save:god_file", "cmd:edit"),
        (
            "save",
            "player reports",
            "save:reports",
            "cmd:bug_idea_typo",
        ),
        ("client", "prompt", "client:prompt", "cmd:prompt"),
    ];
    let obs: Vec<_> = entries
        .iter()
        .map(|(kind, name, reg, trig)| {
            Observation::paired(
                *kind,
                *name,
                TEST,
                *reg,
                *trig,
                "paired_story_matched",
                "paired_story_matched",
            )
        })
        .collect();
    shows_behaviors(TEST, &obs);
}

/// Each coin and each thing is somebody's, and each reads what they read there.
#[test]
fn an_auction_ends_the_same() {
    let not_yet = [];
    let told = tell_all(auction, &not_yet);
    let both = paired([&told]);
    assert!(both.0.contains("auction"));
    both.shows_paired_commands("stories::an_auction_ends_the_same");
    let arena = "Arena PKILL is turned On! Go House!";
    let offered = "A new item has been received";
    for one in &told.tellings {
        let writing = one.seed != SEEDS[0];
        let read = |step: &str| &one.read[&(step.to_owned(), DEE.to_owned())];
        assert_eq!(read("a description").contains("Terminate with"), writing);
    }
    told.are_read_in(
        &[
            ("nothing is for sale", ANN, "Auction WHAT?"),
            ("nothing is for sale", ANN, "Either you aren't carrying"),
            ("nothing is for sale", ANN, "You cannot auction that!"),
            ("nothing is for sale", ANN, "What kind of minimum bid"),
            ("nothing is for sale", BOB, "There isn't anything"),
            ("nothing is for sale", GOD, "you can stop"),
            ("something is for sale", ANN, offered),
            ("propcid answers", CID, arena),
            ("propgod answers", GOD, "Reconnecting."),
            ("a sale", CID, "A bid of 200 gold"),
            ("a sale", GOD, "A bid of 200 gold"),
            ("a sale", ANN, "One auction at a time"),
            ("a sale", ANN, "bid on your own item"),
            ("a sale", BOB, "Bid how much?"),
            ("a sale", BOB, "You must bid at least 100"),
            ("a sale", BOB, "You don't have that much money!"),
            ("more is bid", GOD, "You have changed the name of a player."),
            ("more is bid", GOD, "That's not a legal character name!"),
            (
                "more is bid",
                GOD,
                "There is already a player by that name.",
            ),
            ("more is bid", ANN, "Saving."),
            ("more is bid", ANN, "bid on your own item"),
            ("more is bid", CID, "A bid of 400 gold"),
            ("it is sold", CID, "hands you thing 8"),
            ("it is sold", BOB, "sold to Propcid for 400"),
            ("only for the strong", BOB, "you're too low level"),
            ("nobody wants it", ANN, "Item Kept by Auction Inc."),
            ("a god stops it", BOB, "Your money has been returned."),
            ("propbob loses the link", ANN, "to return thing 6 to you"),
            ("propann loses the link", BOB, "Someone stole the seller!"),
            (
                "cid bids",
                ANN,
                "A bid of 500 gold has been received on thing 5.",
            ),
            ("cid melts", CID, "melts into a formless pool!"),
            ("a pool is slain", GOD, "You chop"),
            ("a pool is slain", CID, "Pick one: "),
            ("a pool has died", ANN, "thing 5 sold to Propcid for 500"),
            ("a pool has died", ANN, "Auction Concluded."),
            ("what the dead have bought", CID, "thing 5"),
            (
                "the auctioneer has it",
                GOD,
                "god doesn't even know where...",
            ),
            (
                "the auctioneer has it",
                GOD,
                "In room: Nowhere ,In object: None",
            ),
            ("the auctioneer has it", GOD, "Equipment Status: NONE"),
            ("a monster removes it", BOB, "The item has vanished!"),
            ("a monster removes it", BOB, "Your money has been returned."),
            ("bob is slain", BOB, "Pick one: "),
            ("paid at the menu", BOB, "Your money has been returned."),
            ("the coins remain", BOB, "300 gold"),
            ("a god is slain", DEE, "Pick one: "),
            ("sold at the menu", ANN, "sold to Propdee for 500"),
            ("sold at the menu", DEE, "hands you thing 3."),
            ("what a god receives", DEE, "thing 3"),
            ("the last sale", DEE, "Saving."),
            ("the game ends", ANN, "A bid of 200 gold"),
        ],
        &[
            ("nothing is for sale", BOB, "[AUCTION]"),
            ("propbob answers", BOB, arena),
            ("propcid answers", CID, offered),
            ("propgod answers", GOD, offered),
            ("propgod answers", GOD, arena),
            ("a pool has died", GOD, "acting in non-existent room"),
            ("a pool has died", CID, "hands you"),
            ("sold at the menu", GOD, "acting in non-existent room"),
            ("what the dead have bought", CID, "thing 8"),
        ],
    );
    told.are_logged(&[
        "Propann is called Azalea now.",
        "Azalea is called Propann now.",
        "Propdee is called Apropknot now.",
        "Apropknot is called Propdee now.",
    ]);
}

#[test]
fn sales_in_any_order_end_the_same() {
    let not_yet = [];
    let told = tell_all(any_sales, &not_yet);
    told.are_read(&[
        "sold to Prop",
        "Item Kept by Auction Inc.",
        "disappearance of the buyer",
        "Someone stole the seller!",
        "Your money has been returned.",
        "has been stopped by God.",
    ]);
    conformance::inventory::behavior::shows_behaviors(
        "stories::sales_in_any_order_end_the_same",
        &[conformance::inventory::behavior::Observation::paired(
            "loop",
            "auction",
            "stories::sales_in_any_order_end_the_same",
            "loop:auction_tick",
            "pulse_auction",
            "auction_sales_matched",
            "auction_sales_matched",
        )],
    );
}

#[test]
fn a_vote_ends_the_same() {
    let not_yet = [];
    let told = tell_all(vote, &not_yet);
    let both = paired([&told]);
    for word in ["vote", "nominate"] {
        assert!(both.0.contains(word), "no pair for {word}");
    }
    both.shows_paired_commands("stories::a_vote_ends_the_same");
    for one in &told.tellings {
        // The earlier tie may have awarded either player a point already.
        let points = |step: &str| {
            let read = &one.read[&(step.to_owned(), BOB.to_owned())];
            let (before, _) = read
                .split_once(" hero points")
                .expect("Bob checks his points");
            let (_, number) = before.rsplit_once("You have ").unwrap();
            number.parse::<i32>().unwrap()
        };
        assert_eq!(points("bob is back"), points("bob leads") + 1);
    }
    told.are_read_in(
        &[
            ("nobody is nominated", GOD, "But no candidates"),
            ("nobody is nominated", GOD, "is not present in this world"),
            ("nobody is nominated", GOD, "You must nominate a player"),
            ("nobody is nominated", ANN, "Wanna try typing that again?"),
            ("two are nominated", GOD, "Player Propann added to nominees"),
            ("all have voted", GOD, "has already been nominated"),
            ("nobody is nominated", ANN, "No vote in session"),
            ("a tie", BOB, "You cannot vote for yourself!"),
            ("all have voted", GOD, "a vote is already in progress"),
            ("all have voted", GOD, "cancelled by the Gods"),
            ("all have voted", ANN, "you have already voted once"),
            ("chance decides", ANN, "Winner chosen by random"),
            ("bob can still win", GOD, "1 votes: Propbob"),
            ("bob wins", ANN, "Winner Propbob Winner"),
            ("propbob loses the link", ANN, "Winner Propbob Winner"),
            ("ann is gone", GOD, "The Winner has left TW"),
        ],
        &[("bob can still win", GOD, "Thank you for your vote")],
    );
    conformance::inventory::behavior::shows_behaviors(
        "stories::a_vote_ends_the_same",
        &[conformance::inventory::behavior::Observation::paired(
            "loop",
            "vote",
            "stories::a_vote_ends_the_same",
            "loop:vote_tick",
            "pulse_vote",
            "vote_outcome_matched",
            "vote_outcome_matched",
        )],
    );
}

#[test]
fn deaths_are_the_same() {
    let not_yet = [];
    let carried = tell_all(carried_to_the_trap, &not_yet);
    carried.are_read_in(
        &[
            ("the count", ANN, "Ford"),
            ("the count", BOB, "Ford"),
            ("the count", BOB, "woven bag"),
            ("the current", ANN, "You drift east"),
            ("the current", ANN, "Weir"),
            ("the current", ANN, "woven bag"),
            ("two banks", ANN, "thing 1"),
            ("two banks", BOB, "Ford"),
            ("both clocks", ANN, "You drift east"),
            ("both clocks", ANN, "Ledge"),
            ("the end", ANN, "Pick one: "),
        ],
        &[
            ("the top", ANN, "Ford"),
            ("the current", BOB, "You drift"),
            ("two banks", BOB, "woven bag"),
            ("both clocks", ANN, "Pick one: "),
            ("the end", BOB, "Pick one: "),
        ],
    );
    // The current began last and took Ann first. The random teleport
    // went off too, in an empty room, and asked for its next time.
    for telling in &carried.tellings {
        assert!(telling.drawn.contains(&("both clocks".to_owned(), (1, 10))));
    }
    carried.are_logged(&["hit a death trap: 374"]);

    // Bob goes first and wakes the area. A teleport takes the new
    // head of the line before Ann. A current keeps its old order.
    let ford = tell_all(through_the_ford, &not_yet);
    ford.are_read_in(
        &[
            ("rides", BOB, "You hop on your mount's back."),
            ("afterwards", BOB, "Not while riding"),
            ("the loaf", GOD, "The Ford [3110]"),
        ],
        &[("first turn", BOB, "brass dummy")],
    );
    ford.are_read_in(
        &[("first turn", ANN, "now follows")],
        &[("first turn", BOB, "now follows")],
    );
    for one in &ford.tellings {
        let river = one.seed == SEEDS[0];
        let read = |step: &str, who: &str| &one.read[&(step.to_owned(), who.to_owned())];
        for who in [ANN, BOB] {
            let first = read("first turn", who);
            assert_eq!(first.contains("You drift east"), river, "{first}");
        }
        for seen in [read("first turn", ANN), read("afterwards", BOB)] {
            let on_the_bank = seen
                .lines()
                .any(|line| line.contains("brass dummy") && !line.contains("now follows"));
            assert_eq!(on_the_bank, !river, "{seen}");
        }
        let first = read("the passenger", GOD);
        assert_eq!(first.contains("The Ford [3110]"), river, "{first}");
        assert_eq!(first.contains("[0]"), !river, "{first}");
        for (step, takes) in [("downstream", river), ("above", !river)] {
            let there = read(step, GOD);
            assert_eq!(there.contains("You get a loaf of bread"), takes, "{there}");
            assert_eq!(there.contains("You don't see bread"), !takes, "{there}");
        }
        for (step, found) in [("below", !river), ("downstream", river)] {
            let there = read(step, GOD);
            assert_eq!(there.contains("Ok."), found, "{there}");
            assert_eq!(there.contains("I don't see that here."), !found, "{there}");
        }
    }

    let run = "bob runs there";
    let told = tell_all(deaths, &not_yet);
    for one in &told.tellings {
        let read = &one.read[&("seven charges".to_owned(), CID.to_owned())];
        assert_eq!(read.matches("You are corroded by large broach!").count(), 7);
        let read = &one.read[&("every way it hurts".to_owned(), GOD.to_owned())];
        for (name, _, how) in DEVICES {
            let text = format!("You are almost {how} by a {name}!");
            assert!(read.contains(&text), "{text}");
        }
    }
    told.are_read_in(
        &[
            ("seven charges", CID, "You get large broach."),
            ("a god saves", GOD, "You feel sleepy,but you recover"),
            (
                "a god saves",
                GOD,
                "You feel strange, but the effect fades.",
            ),
            ("only the first tries", GOD, "Bank of Sanctuary"),
            ("only the first tries", GOD, "You get a wire."),
            ("the whole room", HAL, "Pick one: "),
            ("the whole room", GOD, "You are almost pierced by a needle!"),
            ("the whole room", CID, "You are pierced by a needle!"),
            ("the way is clear", CID, "Bank of Sanctuary"),
            ("the way is clear", CID, "You feel very sleepy ..... zzzzzz"),
            ("the prism works", GOD, "slowly fade out of existence."),
        ],
        &[("only the first tries", GOD, "You hear a strange noise...")],
    );
    told.are_read_in(
        &[
            (run, BOB, "You take off, running"),
            (run, BOB, "Pick one: "),
        ],
        &[
            (run, BOB, "you can not run in this direction"),
            (run, BOB, "too tired to run any further"),
        ],
    );

    // The trap is dark, so it has no place yet on an empty map. Let Ann see it once too.
    let mut lit = deaths(1);
    lit.name = "daylight";
    lit.world = |label| {
        let world = (deaths(1).world)(label);
        edit(&world, "tinyworld.wld", 374, |room| {
            assert!(room.contains("134 2663 0\n"));
            room.replacen("134 2663 0\n", "134 2662 0\n", 1)
        });
        world
    };
    let (seen, extra) = tell(&lit);
    assert!(seen.missing.iter().map(String::as_str).eq(not_yet));
    for one in told.tellings.into_iter().chain([extra]) {
        assert_eq!(one.panels.len(), 1, "Bob refused the offer");
        let messages = &one.panels[ANN];
        let kinds: Vec<_> = messages
            .iter()
            .map(|message| message.split_once(' ').unwrap().0)
            .collect();
        let entering = ["Char.Name", "Room.Info", "Char.Vitals", "Char.Appearance"];
        assert!(kinds.starts_with(&entering));
        let died = kinds.iter().position(|kind| *kind == "Char.Died").unwrap();
        assert_eq!(kinds[died - 1], "Room.Info");
        assert_eq!(messages[died], r#"Char.Died {"num":374}"#);
        assert!(kinds[died + 1..].starts_with(&entering));
        assert_eq!(messages[0], messages[died + 1]);
        assert_eq!(kinds.iter().filter(|kind| **kind == "Char.Name").count(), 2);
        assert_eq!(kinds.iter().filter(|kind| **kind == "Char.Died").count(), 1);
    }
    use conformance::inventory::behavior::{Observation, shows_behaviors};
    const TEST: &str = "stories::deaths_are_the_same";
    let entries: &[(&str, &str, &str, &str)] = &[
        (
            "input",
            "GMCP and telnet commands",
            "telnet:gmcp",
            "gmcp_negotiate",
        ),
        (
            "client",
            "no echo for passwords",
            "telnet:will_echo",
            "login:password",
        ),
        ("client", "GMCP offer", "telnet:gmcp_offer", "connect"),
        (
            "client",
            "GMCP Char.Appearance",
            "gmcp:Char.Appearance",
            "login",
        ),
        ("client", "GMCP Char.Died", "gmcp:Char.Died", "player_death"),
        ("client", "GMCP Room.Info", "gmcp:Room.Info", "enter_room"),
        (
            "client",
            "GMCP Char.Vitals",
            "gmcp:Char.Vitals",
            "vitals_update",
        ),
        ("client", "GMCP Char.Name", "gmcp:Char.Name", "login"),
    ];
    let obs: Vec<_> = entries
        .iter()
        .map(|(kind, name, reg, trig)| {
            Observation::paired(
                *kind,
                *name,
                TEST,
                *reg,
                *trig,
                "gmcp_and_telnet_matched",
                "gmcp_and_telnet_matched",
            )
        })
        .collect();
    shows_behaviors(TEST, &obs);
}

#[test]
fn fights_are_the_same() {
    let not_yet = [];
    let told = tell_all(fights, &not_yet);
    told.are_read(&[
        "Poison courses through your veins!",
        "You couldn't escape!",
        "You flee head over heels.",
        "Retreat yes, but which way?",
        "You make a strategic retreat...",
        "is dead!",
        "You have your hands full right now",
    ]);
    for one in &told.tellings {
        let takes_both = one.seed == SEEDS[0];
        let read = &one.read[&("ann strikes".to_owned(), ANN.to_owned())];
        for (text, wanted) in [
            ("You will now loot gold", takes_both),
            ("You will no longer loot things", !takes_both),
            ("You get a loaf of bread from the corpse of ", takes_both),
        ] {
            assert_eq!(
                read.contains(text),
                wanted,
                "seed {}, {text}: {read}",
                one.seed
            );
        }
    }
    let when = "the dragon breathes";
    let trapped = "You couldn't escape!";
    told.are_read_in(
        &[
            ("ann strikes", ANN, "has forced you to 'autoloot'."),
            ("ann strikes", ANN, "You will now loot things"),
            ("ann strikes", ANN, "You get gold coins from the corpse of "),
            (when, EVE, "rears back and inhales..."),
            (when, EVE, trapped),
            (when, FAY, trapped),
            (when, GOD, "A billowing green cloud of poison gas"),
            ("fay breathes", FAY, "You breath..."),
            // All four spells in its first set have equal merit against Eve. Lava storm
            // takes the highest level. It cannot cast it yet, but each of two attempts
            // costs half of 30. It received 200 before it took up its class.
            ("what it spent", GOD, "Fighting: Propeve"),
            ("what it spent", GOD, "Mana p.:[170/260+"),
        ],
        &[
            ("a dragon comes", GOD, "rears back and inhales..."),
            (when, GOD, trapped),
            ("the apprentice fights", GOD, "Lava erupts from below."),
        ],
    );
}

#[test]
fn whoever_is_hit_by_a_meteor_is_gone() {
    let not_yet = [];
    let told = tell_all(meteors, &not_yet);
    let crater = "There is a large crater in the ground, it's still smoking...";
    let reads = [
        ("ann is a wolf", ANN, "You polymorph into"),
        // It falls where the wolf is, and not where her own body waits.
        ("ann is hit", EVE, crater),
        ("ann is hit", EVE, "won't be seeing Propann again."),
        ("ann is hit", EVE, "[Deleting players.d/p/propann]"),
        ("bob is hit", EVE, "won't be seeing Propbob again."),
        ("cid is hit", EVE, "won't be seeing Propcid again."),
        ("the god is hit", EVE, "won't be seeing Propgod again."),
        ("the god is hit", EVE, "[Deleting gods.d/p/propgod]"),
        ("dee is hit", EVE, "won't be seeing Propdee again."),
    ];
    told.are_read_in(&reads, &[]);
    for telling in &told.tellings {
        let dark = telling.seed != SEEDS[0];
        if dark {
            let at = &telling.read[&("the waiting body".to_owned(), DEE.to_owned())];
            assert!(at.contains("grabs thing 11."), "{at}");
        }
        let hit = &telling.read[&("ann is hit".to_owned(), EVE.to_owned())];
        let fade = "Some magic fades away from thing 12.";
        assert_eq!(hit.matches(fade).count(), usize::from(dark), "{hit}");
        let room = &telling.read[&("after the clock".to_owned(), EVE.to_owned())];
        assert_eq!(
            room.contains("Park Cafe"),
            telling.seed == SEEDS[0],
            "{room}"
        );
    }
    // Nobody has these names any more.
    told.are_read(&[
        "Did I get that right, Propbob",
        "Did I get that right, Propgod",
    ]);
}

#[test]
fn arms_do_the_same() {
    let not_yet = [];
    let texts = [
        "You chill ",
        "shield of poison engulfs you",
        " is poisoned!",
        "You are entrapped in sticky webs!",
        "You pull free from the sticky webbing!",
    ];
    let told = tell_all(arms, &not_yet);
    paired([&told]).shows_paired_commands("stories::arms_do_the_same");
    told.are_read(&texts);
}

#[test]
fn slayings_are_the_same() {
    let not_yet = [];
    let told = tell_all(|seed| slayings(seed, city), &not_yet);
    told.are_read(&[
        "The corpse of Propann is lying here.",
        " from the corpse of ",
    ]);
    // The first of three servers says it.
    told.are_logged(&["Saving player corpse: the corpse of Propann"]);
}

/// Unlike the C++ server, which deleted the corpse backup as soon as any single
/// item was picked up, coordinated saves preserve untouched remaining items in
/// `corpsedata.dat` across restarts until the corpse is emptied and saved.
#[test]
fn partial_corpse_loot_preserves_untouched_items() {
    let mut ann = in_room(GUARDS, ANN);
    ann.objects = vec![item(1, -1), bag()];
    ann.points.gold = 1000;
    let god = Save {
        trust: 9,
        god_info: [1, -1],
        log_flags: 0,
        ..in_room(GUARDS, GOD)
    };
    let history = History::new("partial-corpse", SEEDS[0], city)
        .player(ANN, ann, false)
        .player(GOD, god, false)
        .log_in(ANN)
        .log_in(GOD)
        .step("slay", &[(GOD, "kill propann")], 5)
        .restart()
        .log_in(GOD)
        // Take only `thing 1` and save; untouched `bag` must stay in corpsedata.dat.
        .step(
            "saved partial loot",
            &[
                (GOD, "look in corpse"),
                (GOD, "get thing corpse"),
                (GOD, "save"),
            ],
            6,
        )
        .restart()
        .log_in(GOD)
        .step(
            "remnant returns",
            &[
                (GOD, "inventory"),
                (GOD, "look in corpse"),
                (GOD, "get bag corpse"),
                (GOD, "save"),
            ],
            7,
        )
        // Once emptied and saved, the corpse copy is removed.
        .restart()
        .log_in(GOD)
        .step(
            "emptied corpse is gone",
            &[(GOD, "inventory"), (GOD, "look"), (GOD, "look in corpse")],
            6,
        )
        .stop();

    let recorded = record(&history, &Side::of(Build::Port));
    let text = |step: &str| {
        let at = history
            .steps
            .iter()
            .position(|one| one.name == step)
            .unwrap();
        recorded.text_of(GOD, at)
    };
    let partial = text("saved partial loot");
    assert!(partial.contains("You get thing 1 from"), "{partial}");
    let remnant = text("remnant returns");
    assert!(
        remnant.contains("You get thing 4 from"),
        "untouched bag was lost across restart: {remnant}"
    );
    assert!(
        !remnant.contains("You get thing 1 from"),
        "already-saved item came back: {remnant}"
    );
    let gone = text("emptied corpse is gone");
    assert!(
        gone.contains("thing 1") && gone.contains("thing 4"),
        "{gone}"
    );
    assert!(
        !gone.contains("The corpse of Propann is lying here."),
        "{gone}"
    );
    assert!(
        !recorded
            .world
            .lib()
            .join(conformance::corpse::COPY)
            .exists()
    );
    recorded.world.delete();
}

#[test]
fn slayings_without_a_corpse_template() {
    fn missing(label: &str) -> World {
        let world = city(label);
        edit(&world, "tinyworld.obj", 21, |_| String::new());
        world
    }
    let not_yet = [];
    let without = tell_all(|seed| slayings(seed, missing), &not_yet);
    without.are_logged(&["Object (V) 21 does not exist in database."]);
    without.are_read_in(
        &[("her corpse is there again", GOD, " from the corpse of ")],
        &[],
    );
}

#[test]
fn slayings_with_a_sounding_corpse_template() {
    // A sounding item 21. The first interval comes from its file despite its becoming a container.
    fn with_sounds(label: &str) -> World {
        let world = city(label);
        // An older row with no last visit prompts a fresh read on each boot.
        // This bell waits for 90 pulses in the world and 95 in the save.
        let mut iris = in_room(GUARDS, "iris");
        iris.logon = 0;
        let (_, sound, pulses) = SOUNDING[1];
        iris.objects = vec![Object {
            vnum: sound,
            type_flag: 23,
            value: [pulses + 5, 0, 0, 0],
            ..item(1, -1)
        }];
        fs::write(world.save_path("iris"), iris.encode()).unwrap();
        fs::write(world.lib().join("trackchar.list"), b"---\nIris\n$\n").unwrap();
        edit(&world, "tinyworld.obj", 21, |item| {
            let old = "\n~\n25 1209979008 16385\n0 0 0 0\n";
            assert!(item.contains(old), "{item}");
            item.replace(old, "\nA quiet rattle.\n~\n23 1209979008 16385\n45 0 0 0\n")
        });
        world
    }
    fn cold(label: &str) -> World {
        let world = with_sounds(label);
        fs::create_dir_all(world.lib().join("world")).unwrap();
        edit(&world, "tinyworld.zon", 480, |zone| {
            assert!(zone.contains("3147 10 6"));
            zone.replace("3147 10 6", &format!("3147 10 1\nO 0 {BREAD} -1 {PARK}"))
        });
        edit(&world, "tinyworld.wld", PARK, |_| {
            format!(
                "#{PARK}\nFord~\nA short way down.~\n134 8 -1 117 {GUARDS} 1 7 110 1\nD1\n~\n~\n0 -1 {GUARDS}\nS\n"
            )
        });
        world
    }
    let not_yet = [];
    let sounding = tell_all(|seed| slayings(seed, with_sounds), &not_yet);
    another_server_carries_on(cold);
    // The timer draws even if nothing is heard.
    for telling in &sounding.tellings {
        assert!(telling.drawn.contains(&("time passes".to_owned(), (0, 5))));
        for (step, copy) in [
            ("the server starts", false),
            ("the server starts again", true),
            ("the copy is gone", false),
        ] {
            let heard = |delay| telling.drawn.contains(&(step.to_owned(), (0, delay)));
            assert!(heard(SOUNDING[1].2), "{step}");
            assert_eq!(heard(45), copy, "{step}");
        }
    }
    use conformance::inventory::behavior::{Observation, shows_behaviors};
    const TEST: &str = "stories::slayings_with_a_sounding_corpse_template";
    let entries: &[(&str, &str, &str, &str)] = &[
        ("timer", "sound of an object", "timer:obj_sound", "pulse"),
        (
            "timer",
            "room that moves people",
            "timer:room_teleport",
            "pulse",
        ),
        ("timer", "river", "timer:river_flow", "pulse"),
        ("save", "character", "save:character", "save_and_reload"),
        ("save", "character, read", "save:character_read", "reload"),
        ("save", "rooms by a god", "save:god_rooms", "cmd:zsave"),
    ];
    let obs: Vec<_> = entries
        .iter()
        .map(|(kind, name, reg, trig)| {
            Observation::paired(
                *kind,
                *name,
                TEST,
                *reg,
                *trig,
                "slayings_and_timers_matched",
                "slayings_and_timers_matched",
            )
        })
        .collect();
    shows_behaviors(TEST, &obs);
}

/// One extra history on the same files through two changes of server.
/// A removed copy stays removed. An empty zone starts asleep each time,
/// and the two appointments on the Ford begin only on its next visit.
fn another_server_carries_on(setup: fn(&str) -> World) {
    let mut ann = in_room(GUARDS, ANN);
    // Cover the postage so she still carries the original gold when she dies.
    ann.points.gold = 1_500;
    let sack = bag();
    let inside = Object {
        owner: sack.ident,
        ident: 5,
        ..key()
    };
    let chart = Object {
        name: b"chart".to_vec(),
        short: b"chart".to_vec(),
        description: b"A chart lies here.".to_vec(),
        ..item(2, -1)
    };
    ann.objects = vec![sack, inside, chart];
    let mut god = Save {
        trust: 10,
        god_info: [1, -1],
        log_flags: 0,
        ..in_room(GUARDS, GOD)
    };
    god.points.gold = 1_000;
    // Give them access to the same board on all three visits, including
    // the one when the area that usually supplies it is still asleep.
    let load = format!("load o full {BOARD}");
    let board = [(GOD, load.as_str()), (GOD, "drop board")];
    let clocks = [(GOD, "events p river"), (GOD, "events p teleport")];
    let write = (GOD, "rsave 3112 3112 crossing");
    let from_first = [clocks[0], clocks[1], (GOD, "rload 3112 3112 crossing")];
    let from_second = [clocks[0], clocks[1], (GOD, "load room 3112 3112 crossing")];
    let ford = [(GOD, "goto 3112"), (GOD, "get bread"), (GOD, "goto 3110")];
    let history = History::new("the-ford", SEEDS[0], setup)
        .counting_saves()
        .player(ANN, ann, false)
        .player(GOD, god, false)
        .log_in(ANN)
        .step("outward post", &[(ANN, "post chart propgod")], 3)
        .log_in(GOD)
        .step(
            "the body",
            &[(GOD, "kill propann"), (GOD, "look in corpse")],
            5,
        )
        .step("the zone woke", &ford, 5)
        .step("two timers", &clocks, 4)
        .step(
            "first notice",
            &[
                board[0],
                board[1],
                (GOD, "write first crossing"),
                (GOD, "look east from the ford"),
                (GOD, "@"),
                (GOD, "read 1"),
                (GOD, "at 3112 edit name West Ford"),
                write,
            ],
            8,
        )
        .restart()
        .log_in(GOD)
        .step("no timers", &from_first, 4)
        .step(
            "her things",
            &[
                (GOD, "get bag corpse"),
                (GOD, "look in bag"),
                (GOD, "save"),
                (GOD, "fedit news"),
                (GOD, "The ford is open."),
                (GOD, "@"),
            ],
            6,
        )
        .step(
            "return post",
            &[
                (GOD, "check"),
                (GOD, "receive"),
                (GOD, "receive"),
                (GOD, "post chart propann"),
            ],
            6,
        )
        .step("nobody woke it", &ford, 5)
        .step(
            "two new timers",
            &[clocks[0], clocks[1], (GOD, "fsave"), (GOD, "news")],
            4,
        )
        .step(
            "second notice",
            &[
                board[0],
                board[1],
                (GOD, "read 1"),
                (GOD, "write second crossing"),
                (GOD, "look west from the ford"),
                (GOD, "@"),
                (GOD, "read 2"),
                (GOD, "at 3112 edit name East Ford"),
                write,
            ],
            9,
        )
        .restart()
        .log_in(GOD)
        .step("no timers again", &from_second, 4)
        .step(
            "one bag",
            &[(GOD, "look"), (GOD, "look in bag"), (GOD, "news")],
            5,
        )
        .log_in(ANN)
        .step("ann comes too", &[(GOD, "transfer propann")], 3)
        .step("the zone woke again", &ford, 5)
        .step(
            "home with the chart",
            &[(ANN, "check"), (ANN, "receive"), (ANN, "receive")],
            5,
        )
        .step(
            "both notices",
            &[board[0], board[1], (GOD, "read 1"), (GOD, "read 2")],
            6,
        )
        .stop();

    names_nobody_by_half(&history);
    let original = record(&history, &Side::of(REFERENCE));
    let mixed = record(&history, &Side::changing_back(REFERENCE, Build::Port));
    // The middle server writes. Check the acknowledgement, then open
    // the file independently. The final C++ server must read it too.
    let saved = history
        .steps
        .iter()
        .position(|step| step.name == "two new timers")
        .unwrap();
    for game in [&original, &mixed] {
        let reply = game.text_of(GOD, saved);
        assert!(reply.contains("NEWS saved."));
        assert!(reply.contains("The ford is open."));
        let news = fs::read(game.world.lib().join("news")).unwrap();
        assert_eq!(news, b"The ford is open.\n\r");

        // The middle server replaced the room file. The old room, its
        // working exit and both clock settings must be in the backup.
        let rooms = game.world.lib().join("world");
        let before = fs::read_to_string(rooms.join("crossing.bak")).unwrap();
        let after = fs::read_to_string(rooms.join("crossing")).unwrap();
        assert!(before.starts_with("#3112\nWest Ford~\nA short way down.~\n"));
        assert!(before.ends_with(" 8 -1 117 3110 1 7 110 1\nD1\n~\n~\n0 -1 3110\nS\n"));
        assert_eq!(after, before.replacen("West Ford", "East Ford", 1));
    }
    if let Some(first) = findings(&original, &mixed).first() {
        panic!("{first}");
    }
    // C++ reports the counter in the position rule. The Rust executable
    // reports the commands it carried out instead.
    let mut cpp: Vec<_> = mixed.calls.iter().map(|one| one.cpp.is_some()).collect();
    cpp.dedup();
    assert_eq!(cpp, [true, false, true]);
    assert!(mixed.calls.iter().all(|one| one.rust.is_none()));
    assert!(!mixed.seen.called.is_empty());
    assert!(mixed.seen.missing.is_empty());
    let copies: Vec<_> = mixed
        .observed
        .iter()
        .filter_map(|(at, result)| {
            if at.field != conformance::corpse::COPY
                || !matches!(
                    at.step_name.as_str(),
                    "the body" | "the server starts again" | "her things" | "one bag"
                )
            {
                return None;
            }
            match result {
                Ok(Value::Said(state)) => Some(state.as_str()),
                _ => None,
            }
        })
        .collect();
    assert_eq!(copies, ["a copy", "a copy", "none", "none", "none"]);
    let heard = |who: &str, step: &str| {
        let at = history
            .steps
            .iter()
            .position(|one| one.name == step)
            .unwrap();
        mixed.text_of(who, at)
    };
    let text = |step: &str| heard(GOD, step);
    the_chart_comes_back(&mixed, &heard);
    // Each new process read the ordinary world at boot. Only reopening
    // this builder file can give the Ford the name from the last game.
    assert!(text("nobody woke it").contains("West Ford"));
    assert!(text("the zone woke again").contains("East Ford"));
    for step in ["first notice", "second notice"] {
        let reply = text(step);
        assert!(
            reply.contains("Saving") && reply.contains("Done"),
            "{reply}"
        );
    }
    for (step, times) in [
        ("two timers", 1),
        ("no timers", 0),
        ("two new timers", 1),
        ("no timers again", 0),
    ] {
        let read = text(step);
        assert_eq!(read.matches("Pulse Events: (").count(), 2, "{step}: {read}");
        for label in [" river 3112", " teleport 3112"] {
            assert_eq!(read.matches(label).count(), times, "{step}: {read}");
        }
    }
    for (step, wakes) in [
        ("the zone woke", true),
        ("nobody woke it", false),
        ("the zone woke again", true),
    ] {
        let read = text(step);
        assert_eq!(
            read.contains("You get a loaf of bread"),
            wakes,
            "{step}: {read}"
        );
    }
    assert!(text("her things").contains(" from the corpse of "));
    assert!(text("one bag").contains("The ford is open."));
    for step in ["her things", "one bag"] {
        let read = text(step);
        assert!(read.contains("thing 0"), "{step}: {read}");
    }
    assert!(!text("one bag").contains("The corpse of Propann is lying here."));
    both_notices_remain(&mixed, text);
    original.world.delete();
    mixed.world.delete();
}

fn both_notices_remain(mixed: &Record, text: impl Fn(&str) -> String) {
    let east = "look east from the ford";
    let west = "look west from the ford";
    assert!(text("first notice").contains(east));
    for step in ["second notice", "both notices"] {
        let reply = text(step);
        let (_, after) = reply
            .split_once(east)
            .unwrap_or_else(|| panic!("{step}: {reply}"));
        assert!(after.contains(west), "{step}: {reply}");
    }
    let file = mixed.world.lib().join(format!("{BOARD}.messages"));
    let bytes = fs::read(file).unwrap();
    let found = game::boards::file::read(&bytes);
    assert!(found.damage.is_none());
    let notices: Vec<_> = found
        .messages
        .iter()
        .map(|m| std::str::from_utf8(m.text()).unwrap().trim_end())
        .collect();
    assert_eq!(notices, [east, west]);
    assert_eq!(bytes, game::boards::file::write(&found.messages));
}

/// Both games must return the chart once, carry the same bag through
/// restart and leave no second copy on disk when pickup and collection
/// share one save.
#[test]
fn the_same_save_takes_the_bag_and_the_post() {
    let mut ann = in_room(GUARDS, ANN);
    // Cover the postage so she still carries the original gold when she dies.
    ann.points.gold = 1_500;
    let sack = bag();
    let inside = Object {
        owner: sack.ident,
        ident: 5,
        ..key()
    };
    let chart = Object {
        name: b"chart".to_vec(),
        short: b"chart".to_vec(),
        description: b"A chart lies here.".to_vec(),
        ..item(2, -1)
    };
    ann.objects = vec![sack, inside, chart];
    let mut god = Save {
        trust: 10,
        god_info: [1, -1],
        log_flags: 0,
        ..in_room(GUARDS, GOD)
    };
    god.points.gold = 1_000;
    let history = History::new("one-save", SEEDS[0], city)
        .counting_saves()
        .player(ANN, ann, false)
        .player(GOD, god, false)
        .log_in(ANN)
        .step("outward post", &[(ANN, "post chart propgod")], 3)
        .log_in(GOD)
        .step(
            "the body",
            &[(GOD, "kill propann"), (GOD, "look in corpse")],
            5,
        )
        .restart()
        .log_in(GOD)
        .step(
            "return post",
            &[
                (GOD, "get bag corpse"),
                (GOD, "look in bag"),
                (GOD, "check"),
                (GOD, "receive"),
                (GOD, "receive"),
                (GOD, "post chart propann"),
            ],
            9,
        )
        .restart()
        .log_in(GOD)
        .step("one bag", &[(GOD, "look"), (GOD, "look in bag")], 5)
        .log_in(ANN)
        .step("ann comes too", &[(GOD, "transfer propann")], 3)
        .step(
            "home with the chart",
            &[(ANN, "check"), (ANN, "receive"), (ANN, "receive")],
            5,
        )
        .stop();

    names_nobody_by_half(&history);
    let original = record(&history, &Side::of(REFERENCE));
    let mixed = record(&history, &Side::changing_back(REFERENCE, Build::Port));
    if let Some(first) = findings(&original, &mixed).first() {
        panic!("{first}");
    }
    // C++ reports the counter in the position rule. The Rust executable
    // reports the commands it carried out instead.
    let mut cpp: Vec<_> = mixed.calls.iter().map(|one| one.cpp.is_some()).collect();
    cpp.dedup();
    assert_eq!(cpp, [true, false, true]);
    assert!(mixed.calls.iter().all(|one| one.rust.is_none()));
    assert!(!mixed.seen.called.is_empty());
    assert!(mixed.seen.missing.is_empty());
    let copies: Vec<_> = mixed
        .observed
        .iter()
        .filter_map(|(at, result)| {
            if at.field != conformance::corpse::COPY
                || !matches!(
                    at.step_name.as_str(),
                    "the body" | "the server starts again" | "return post" | "one bag"
                )
            {
                return None;
            }
            match result {
                Ok(Value::Said(state)) => Some(state.as_str()),
                _ => None,
            }
        })
        .collect();
    assert_eq!(copies, ["a copy", "a copy", "none", "none", "none"]);
    let heard = |who: &str, step: &str| {
        let at = history
            .steps
            .iter()
            .position(|one| one.name == step)
            .unwrap();
        mixed.text_of(who, at)
    };
    let text = |step: &str| heard(GOD, step);
    the_chart_comes_back(&mixed, &heard);
    assert!(text("return post").contains(" from the corpse of "));
    for step in ["return post", "one bag"] {
        assert!(text(step).contains("thing 0"), "{step}");
    }
    assert!(!text("one bag").contains("The corpse of Propann is lying here."));
    original.world.delete();
    mixed.world.delete();
}

fn the_chart_comes_back(mixed: &Record, heard: &impl Fn(&str, &str) -> String) {
    for (who, sent, got, from) in [
        (ANN, "outward post", "home with the chart", "Propgod"),
        (GOD, "return post", "return post", "Propann"),
    ] {
        assert!(heard(who, sent).contains("You give her 500 coins, and a chart."));
        let reply = heard(who, got);
        assert!(reply.contains("You have 1 items waiting in storage."));
        let line = format!("She hands you chart from {from}.");
        assert_eq!(reply.matches(line.as_str()).count(), 1, "{reply}");
        assert!(reply.contains("Sorry, I have nothing in storage for you."));
    }
    // Each time both players have left, the chart is in the next
    // recipient's post, or in Ann's hands. It never has two owners.
    let boxes: Vec<_> = mixed
        .observed
        .iter()
        .filter_map(|(_, seen)| match seen {
            Ok(Value::Files(files)) => {
                Some([ANN, GOD].map(|name| files.contains_key(&format!("mail/p/{name}.mail"))))
            }
            _ => None,
        })
        .collect();
    assert_eq!(boxes, [[false, true], [true, false], [false, false]]);
    let charts = |who: &str| {
        mixed
            .observed
            .iter()
            .filter(|(at, _)| at.who == who && at.step_name == "the server stops")
            .filter_map(|(_, seen)| match seen {
                Ok(Value::Save(save)) => {
                    Some(save.objects.iter().filter(|o| o.name == b"chart").count())
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(charts(ANN), [0, 0, 1]);
    assert_eq!(charts(GOD), [0, 0, 0]);
}

#[test]
fn the_dead_return_the_same() {
    let not_yet = [];
    let returns = "You collapse from the effort";
    tell_all(returns_from_the_dead, &not_yet).are_read_in(
        &[
            (
                "a god kills them",
                GOD,
                "The corpse of Propann is lying here.",
            ),
            (
                "a god kills them",
                GOD,
                "The corpse of Propdee is lying here.",
            ),
            (
                "a god kills them",
                GOD,
                "Your victim is no longer among us.",
            ),
            ("a god kills them", GOD, "You aren't nosy right now"),
            ("a god kills them", GOD, " pc corpse corpse "),
            ("before the bell", BOB, "before the bell"),
            ("one is away", BOB, returns),
            ("one plays", CID, returns),
            ("one plays", DEE, "You feel strangely disembodied"),
            ("after the bell", DEE, "after the bell"),
            ("they are back", ANN, "123456789"),
            ("they are back", DEE, "123456789"),
        ],
        &[
            ("before the bell", DEE, "before the bell"),
            ("what is left", GOD, "The corpse of"),
            ("what is left", GOD, " pc corpse "),
        ],
    );
}

/// Players and gods read "Huh?!?" for these, so nobody can type them in [`commands`].
fn is_for_programs(what: &Called) -> bool {
    // With `mpstat` a god reads them.
    matches!(what, Called::Command(handler) if *handler != Handler::Mpstat
        && format!("{handler:?}").starts_with("Mp"))
}

/// All programs that a round of a fight and a killing set off, in both languages, and in the order of the
/// server: what a monster does when it is hurt and in each round, what the ring of somebody does then and
/// when it comes off, what a monster does that has killed, and two that a monster does as it dies.
///
/// A ghost ends another fight and its own in the middle of a round, and somebody leaves theirs. What would
/// come after that in the same round does not.
///
/// Whoever dies does so once, and leaves a corpse: the boxer would purge whom it has just killed, and a
/// mourner strikes at somebody who says that they have been killed.
///
/// The zone has programs for the players who die in it. It spares two, and sees to one of them. The other
/// wakes up in the temple. The third one is dead, leaves a corpse, and reads the menu.
/// Another is spared after the temple is gone, and wakes up in the Void.
///
/// The victims are as weak as the one of [`fights`], so they die whatever is drawn.
fn programs_of_fights(seed: u64) -> History {
    fn world(label: &str, answer: &str) -> World {
        let resets = [545, 546, 549, 550, 551, 552].map(|kind| format!("M 0 {kind} 1 {CAFE}"));
        // The one who leaves has a ring, too.
        let ring = format!("E 1 {RING} 5 1");
        let (leaver, bystander) = resets.split_at(5);
        // Another one of them stands alone, and kills whoever begins with it.
        let killer = format!("M 0 552 2 {PARK}");
        let others = bystander.iter().chain([&killer]);
        let resets: Vec<&str> = (leaver.iter().chain([&ring]).chain(others))
            .map(String::as_str)
            .collect();
        let world = world_with(label, &resets);
        // One blow of a lasting one kills a weak one: with two, somebody else may be the one who does.
        let weak = "2 20 20 10 1d1+0";
        let lasting = "50 20 -30 30000 1d1+10";
        for (kind, name, is) in [
            (545, "boxer", lasting),
            (546, "victim", weak),
            (549, "ghost", lasting),
            (550, "weakling", weak),
            (551, "leaver", lasting),
            (552, "bystander", lasting),
            (553, "victim", weak),
        ] {
            edit(&world, "tinyworld.mob", kind, |monster| {
                let monster = toughen(monster).replace("dummy~", &format!("{name}~"));
                let own = "50 20 -30 30000 1d1+0";
                assert!(monster.contains(own), "{monster}");
                let monster = monster.replace(own, is);
                // The synthetic attacker must kill even a fully healed wolf in one hit.
                let monster = if kind == 552 {
                    monster.replace("1d1+10", "1d1+2000")
                } else {
                    monster
                };
                // A timid one helps nobody, so only who is struck fights, whatever the dice say.
                let (stays, timid) = ("\n2 0 0 A 1\n", "\n130 0 0 A 1\n");
                assert!(monster.contains(stays), "{monster}");
                match is == lasting {
                    true => monster.replace(stays, timid),
                    false => monster,
                }
            });
        }
        edit(&world, "tinyworld.wld", CAFE, |room| {
            with_ways(room, "012345", &[])
        });
        // A shape survives only in arena rooms 33300 through 33399.
        edit(&world, "tinyworld.wld", 33300, |_| {
            "#33300\nThe Field~\nA game of flags.~\n0 32776 0\nS\n".to_owned()
        });
        for (file, text) in PROGRAMS_OF_FIGHTS {
            let text = text.replace("ARENA_ANSWER", answer);
            fs::write(world.lib().join(file), text).unwrap();
        }
        world
    }
    let healthy = |name| {
        let mut save = in_room(CAFE, name);
        (save.points.hit, save.points.max_hit) = (3_000, 3_000);
        save
    };
    let weak = |name| {
        let mut save = in_room(PARK, name);
        (save.points.hit, save.points.max_hit) = (5, 5);
        save
    };
    let mut ann = healthy(ANN);
    (ann.level, ann.max_level) = ([50; 16], [50; 16]);
    (ann.abilities[0], ann.abilities[1], ann.abilities[4]) = (18, 100, 18);
    ann.objects = vec![Object {
        vnum: RING,
        name: b"ring".to_vec(),
        // It can be taken, and is for a finger.
        wear_flags: 1 | 2,
        ..item(0, 1)
    }];
    // Ann holds it only after the fight and its programs have been seen.
    ann.objects.push(berserk_charm(-1));
    // A god elsewhere hears of a killing and a saved corpse through the log.
    let mut reader = Save {
        trust: 9,
        god_info: [1, -1],
        log_flags: 1 << 3,
        ..in_room(GUARDS, GOD)
    };
    reader.flags |= PlayerFlags::CONTINUOUS.0 as i32;
    // Only 1 spares somebody in death_prog. In arena_prog any nonzero answer suffices.
    let makes: fn(&str) -> World = if seed == SEEDS[0] {
        |label| world(label, "1")
    } else {
        |label| world(label, "2")
    };
    let mut eve = expert(PARK, EVE, Class::Mage, &[Skill::PolymorphSelf]);
    (eve.points.hit, eve.points.max_hit) = (4, 500);
    let mut gus = expert(PARK, GUS, Class::Mage, &[Skill::PolymorphSelf]);
    (gus.points.hit, gus.points.max_hit) = (4, 500);
    let mut jan = expert(
        PARK,
        JAN,
        Class::Mage,
        &[Skill::PolymorphSelf, Skill::Explode],
    );
    jan.class |= 1 << Class::Shifter as i32;
    (jan.level, jan.max_level) = ([65; 16], [65; 16]);
    (jan.points.hit, jan.points.max_hit) = (4, 500);
    let mut ida = expert(PARK, IDA, Class::Mage, &[Skill::PolymorphSelf]);
    (ida.points.hit, ida.points.max_hit) = (4, 500);
    ida.flags |= PlayerFlags::CONTINUOUS.0 as i32;
    // The follower draws at most two places. Put the same program in each.
    ida.objects = [1, 1, 2, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 12, 13, 14, 16]
        .into_iter()
        .enumerate()
        .map(|(i, bit)| Object {
            vnum: RING,
            name: b"ring".to_vec(),
            value: [0; 4],
            wear_flags: 1 | (1 << bit),
            ..item(i as i16, -1)
        })
        .collect();
    let mut story = History::new("programs-of-fights", seed, makes)
        .player(GOD, reader, false)
        .player(ANN, ann, false)
        .player(BOB, healthy(BOB), false)
        .player(CID, healthy(CID), false)
        .player(DEE, weak(DEE), false)
        .player(EVE, eve, false)
        .player(FAY, weak(FAY), false)
        .log_in(ANN)
        .log_in(BOB)
        .log_in(CID)
        // Before anybody fights the boxer, who would not strike the victim then.
        .step("a monster kills", &[(BOB, "say strike them")], 60)
        .step("one is killed", &[(ANN, "hit weakling")], 100)
        .step(
            "a ghost and a bystander go",
            &[(CID, "hit bystander"), (BOB, "hit ghost")],
            40,
        )
        .step("one leaves", &[(CID, "hit leaver")], 40)
        .log_in(GOD)
        .log_in(DEE)
        .step("dee dies", &[(DEE, "hit bystander")], 100)
        .step("dee goes on", &[(DEE, "score")], 5)
        .log_in(EVE)
        .step("a wolf", &[(EVE, "cast 'polymorph self' wolf"); 3], 65)
        .step("eve dies", &[(EVE, "hit bystander")], 100)
        .step("eve goes on", &[(EVE, "score")], 5)
        .log_in(FAY)
        .step("fay dies", &[(FAY, "hit bystander")], 100)
        .step("a fight goes on", &[(ANN, "hit boxer")], 60)
        .step(
            "the ring comes off",
            &[(ANN, "remove ring"), (ANN, "wear ring")],
            60,
        )
        .step("time passes", &[(ANN, "look")], 320)
        .step("who began it", &[(GOD, "stat propann")], 4)
        .step("a charm", &[(ANN, "hold thing"), (GOD, "goto 0")], 4)
        // Transfer leaves the fight for the next round to end in the peaceful Void.
        .step("at peace in the Void", &[(GOD, "transfer propann")], 16)
        .player(GUS, gus, false)
        .log_in(GUS)
        .step(
            "on the field",
            &[
                (GOD, "goto 33300"),
                (GOD, "transfer propgus"),
                (GOD, "load m 552"),
            ],
            8,
        )
        .step(
            "a field wolf",
            &[(GUS, "cast 'polymorph self' wolf"); 3],
            65,
        )
        .step("a wolf stays", &[(GUS, "hit bystander")], 100)
        .step("still a wolf", &[(GUS, "return")], 8)
        .player(IDA, ida, false)
        .log_in(IDA)
        .step(
            "the attacker follows",
            &[(GOD, "goto 3112"), (GOD, "force bystander follow propgod")],
            8,
        )
        .step(
            "an orc fights",
            &[(IDA, "cast 'polymorph self' orc"); 4],
            75,
        )
        .step(
            "ready to fight",
            &[(IDA, "wear all"), (IDA, "follow propgod")],
            8,
        )
        .step("the follower takes a ring", &[(IDA, "hit bystander")], 100)
        .player(JAN, jan, false)
        .log_in(JAN)
        .step(
            "another wolf",
            &[(JAN, "cast 'polymorph self' wolf"); 3],
            65,
        )
        .step("back to the field", &[(GOD, "goto 33300")], 4);
    // A fatal cost of Explode makes the dying speaker the killer too.
    // Stop at the first piece each of these two seeds produces.
    let last = if seed == SEEDS[0] { 6 } else { 9 };
    for turn in 1..=last {
        story = story
            .step(
                &format!("another attempt {turn}"),
                &[(GOD, "transfer propjan"), (GOD, "@set hitpts propjan 1")],
                4,
            )
            .step(&format!("the wolf pays {turn}"), &[(JAN, "explode")], 27);
    }
    story
        .step("the temple goes", &[(GOD, "purge room 3001")], 5)
        .player(HAL, weak(HAL), false)
        .log_in(HAL)
        .step("hal is spared", &[(HAL, "hit bystander")], 100)
        .step("hal looks", &[(HAL, "look room")], 4)
        // The guest passes the same speaker twice, first seated and then asleep.
        .step(
            "a guest in the park",
            &[(GOD, "goto 3112"), (GOD, "load m 545"), (GOD, "load m 553")],
            8,
        )
        .step("a last welcome", &[(GOD, "say strike them")], 60)
        .stop()
}

#[test]
fn gods_in_what_goes_come_back_first() {
    let not_yet = [];
    let back = "You return to your original form.";
    // The follower has followed the monster, and not them.
    let (free, of_them) = ("no longer follows", "no longer follows you");
    tell_all(gods_in_what_goes, &not_yet).are_read_in(
        &[
            ("it is purged", GOD, "You grin evilly."),
            ("it is purged", GOD, back),
            ("it is purged", ANN, free),
            ("it dies", GOD, back),
            ("it dies", ANN, free),
        ],
        &[("it is purged", GOD, of_them), ("it dies", GOD, of_them)],
    );
}

#[test]
fn programs_of_fights_do_the_same() {
    let not_yet = [];
    let told = tell_all(programs_of_fights, &not_yet);
    let first = "The first goodbye left two points.";
    let point = "The dying speaker counted one point.";
    told.are_read_in(
        &[
            ("one is killed", ANN, first),
            ("one is killed", ANN, "I still see some life."),
            ("one is killed", ANN, point),
        ],
        &[("one is killed", BOB, first), ("one is killed", BOB, point)],
    );
    let menu = "Pick one: ";
    told.are_read_in(
        &[
            // Ann, a player, struck the boxer first. Only ACT_PATTACK is set.
            ("a fight goes on", ANN, "Flags 262144."),
            ("who began it", GOD, "NPC flags: P-ATTACK"),
            ("fay dies", FAY, menu),
            ("dee dies", DEE, "The city sees to you."),
            ("a wolf", EVE, "You polymorph into"),
            ("eve dies", EVE, "The wolf speaks at full strength."),
            ("eve dies", EVE, "I kept the wolf's strength."),
            ("eve dies", EVE, "I wake with one point."),
            ("a field wolf", GUS, "You polymorph into"),
            ("a wolf stays", GUS, "The wolf speaks at full strength."),
            (
                "a wolf stays",
                GUS,
                "I kept the wolf's strength on the field.",
            ),
            ("a wolf stays", GUS, "The field gives me seven."),
            ("a wolf stays", GUS, "I wake with one point on the field."),
            ("still a wolf", GUS, "You return to your original form."),
            ("the attacker follows", GOD, "starts following you."),
            ("an orc fights", IDA, "You polymorph into"),
            ("another wolf", JAN, "You polymorph into"),
            ("the wolf pays 1", JAN, "You are hurt from the effort"),
            ("the wolf pays 1", JAN, "The wolf speaks at full strength."),
            ("ready to fight", IDA, "You now follow Propgod."),
            (
                "the follower takes a ring",
                IDA,
                "The orc speaks at full strength.",
            ),
            (
                "the follower takes a ring",
                IDA,
                "You are already standing.",
            ),
            ("the follower takes a ring", IDA, "You sit down."),
            ("the follower takes a ring", IDA, "sitting down."),
            ("the follower takes a ring", IDA, "You go to sleep."),
            ("the follower takes a ring", IDA, "In your dreams, or what?"),
            ("the follower takes a ring", IDA, "You wake, and sit up."),
            ("the follower takes a ring", IDA, "You stand up."),
            ("the follower takes a ring", IDA, "The ring heard the orc."),
            ("the follower takes a ring", IDA, "The ring gives me seven."),
            ("the follower takes a ring", IDA, "The city heard the ring."),
            (
                "the follower takes a ring",
                IDA,
                "You stop following Propgod.",
            ),
            ("eve dies", EVE, "A man in black appears before you"),
            ("hal is spared", HAL, "A man in black appears before you"),
            ("hal is spared", HAL, "You are floating in nothing!!!"),
            ("hal looks", HAL, "You are floating in nothing!!!"),
            ("fay dies", GOD, "[Propfay killed by "),
            (
                "fay dies",
                GOD,
                "[Saving player corpse: the corpse of Propfay]",
            ),
        ],
        &[
            ("dee dies", DEE, menu),
            ("eve dies", EVE, menu),
            ("eve dies", EVE, "You are floating in nothing!!!"),
            ("hal is spared", HAL, menu),
            ("hal is spared", HAL, "The city sees to you."),
            ("dee dies", DEE, "A man in black appears before you"),
            ("eve dies", EVE, "The city sees to you."),
        ],
    );
    for one in &told.tellings {
        let (step, text) = if one.seed == SEEDS[0] {
            (
                "the wolf pays 6",
                "You laugh as you sever a Wolf's rear end!",
            )
        } else {
            ("the wolf pays 9", "You remove a Wolf's arm!")
        };
        let heard = &one.read[&(step.to_owned(), JAN.to_owned())];
        assert!(heard.contains(text), "{heard}");
        let guest = &one.read[&("a last welcome".to_owned(), GOD.to_owned())];
        assert!(guest.contains(" is in top form."), "{guest}");
        let (cast, passing) = guest.split_once("Helen is sitting here.").expect(guest);
        let (works, reply) = cast.split_once("is less vulnerable now.").expect(guest);
        assert!(works.contains("Ok."), "{guest}");
        assert!(reply.contains("I heard that spell."), "{guest}");
        assert_eq!(guest.matches("I heard that spell.").count(), 1, "{guest}");
        assert!(
            !guest.contains("The magic fizzles against the dead body"),
            "{guest}"
        );
        let (awake, sleeping) = passing.split_once("Helen is sleeping here.").expect(guest);
        let (old, after) = awake.split_once("A last welcome.").expect(guest);
        assert!(old.contains("My old welcome still carries."), "{guest}");
        assert_eq!(guest.matches("My old welcome still carries.").count(), 1);
        assert!(after.contains("I still have a voice."), "{guest}");
        assert_eq!(guest.matches("I still have a voice.").count(), 1, "{guest}");
        assert!(!sleeping.contains("A last welcome."), "{guest}");
        assert!(!sleeping.contains("I still have a voice."), "{guest}");
        assert_eq!(guest.matches("A last welcome.").count(), 1, "{guest}");
        let read = &one.read[&("the follower takes a ring".to_owned(), IDA.to_owned())];
        assert!(!read.contains("umm, dead."), "{read}");
        let (_, seated) = read.split_once("You sit down.").expect(read);
        let (seated, _) = seated.split_once("You go to sleep.").expect(read);
        assert!(seated.contains("516(516) hit,"), "{seated}");
        assert!(seated.contains("sitting down."), "{seated}");
        assert!(
            seated.contains("You see nothing special.")
                || seated.contains("It is very dark in here..."),
            "{seated}"
        );
        assert!(
            !seated.contains("You can't see anything but stars!"),
            "{seated}"
        );
        let (_, second) = read.split_once("The ring gives me seven.").expect(read);
        let (first, zone) = second.split_once("The ring saw 7 points.").expect(read);
        assert!(
            first.contains("from an Orcish Raider's dead corpse."),
            "{read}"
        );
        assert!(
            zone.contains("from the last raider's dead corpse."),
            "{read}"
        );
        assert!(zone.contains("After the ring I have 7 points."), "{read}");
    }
    told.are_read_in(
        &[
            ("at peace in the Void", GOD, "arrives with a blinding flash"),
            ("at peace in the Void", ANN, "You come to your senses."),
        ],
        &[("at peace in the Void", GOD, "comes to")],
    );
    told.are_read(&[
        "Ouch, ",
        "Take this, ",
        "I see you, ",
        "The ring grows warm for ",
        "The ring grows cold.",
        "You have killed me, ",
        "Remember me, ",
        "I see you standing.",
        "That was ",
        "Nobody strikes a ghost.",
        "I am off.",
        "The city sees to you.",
        "A man in black appears before you",
    ]);
    let goes_on = |one: &Telling| one.is_read("I should be gone.");
    assert!(
        !told.tellings.iter().any(goes_on),
        "somebody who was purged goes on"
    );
    let read = "Programs: older language: monsters 6, newer one: monsters 8, items 1, rooms 1, \
                zones 2. Files that are not there: 0.";
    told.are_logged(&[read]);
}

/// Whoever goes away with a gift is saved with it before somebody else gets the next one.
#[test]
fn gifts_do_the_same() {
    let [told] = Witnesses::Gifts.tell([gifts]);
    told.are_read_in(
        &[
            ("a note on the orc", ANN, "The note went with the orc."),
            ("a note on the orc", BOB, "The orc lives in 3131."),
            ("a note on the orc", BOB, "My own home is 3111."),
            ("two orcs get bread", BOB, "and hold it."),
            ("one is gone with it", ANN, "His saved home is 3131."),
            ("out of the orc", BOB, "You return to your original form."),
        ],
        &[("a note on the orc", BOB, "My own home is 3131.")],
    );
    told.are_read_in(
        &[
            ("a refusal", GOD, "Heard useless"),
            ("a refusal", GOD, "Heard nice"),
            ("a refusal", GOD, "gives you thing 1."),
            ("back in hand", GOD, "Held at returned"),
            ("back in hand", GOD, "thing 1"),
            ("a farewell", GOD, "Heard useless"),
            ("a farewell", GOD, "The teacher bows out."),
            ("kept", GOD, "thing 1"),
            ("the small orc", GOD, "looks at thing 1 curiously."),
            ("still in hand", GOD, "thing 1"),
            ("the right charm", GOD, "You need to be more experienced"),
            (
                "the other charm",
                GOD,
                "Thank you, but that's useless to me.",
            ),
            ("the other owl", GOD, "You give a red charm to a blue owl"),
            ("keeps the gift", GOD, "a blue charm"),
        ],
        &[
            ("a refusal", GOD, "Held at "),
            ("a farewell", GOD, "Heard nice"),
            ("a farewell", GOD, "gives you thing 1."),
            ("the other owl", GOD, "I think I'll be nice today."),
            ("keeps the gift", GOD, "a red charm"),
        ],
    );
    told.are_read(&[
        "Bingo! You got ",
        "A light, ",
        "Thank you for ",
        "You have lost ",
        "So much, ",
        "So little.",
        "You polymorph into",
    ]);
    for one in &told.tellings {
        let read = &one.read[&("one is gone with it".to_owned(), BOB.to_owned())];
        let has_a_loaf = (1..=3).any(|loaf| read.contains(&format!("thing {loaf}")));
        assert!(has_a_loaf, "{read}");
    }
}

/// Whoever connects one of these commands adds it to the programs of this story, and whoever has the
/// server ask for a program where it did not before, a program and a step that sets it off.
#[test]
fn programs_do_the_same() {
    let not_yet = [];
    let told = tell_all(programs, &not_yet);
    let pupils = tell_all(leaving_school, &not_yet);
    let healed = "May the Gods be with you.";
    let ready = "You are now powerful enough to leave the academy.";
    pupils.are_read_in(
        &[("ask the healer", ANN, healed), ("go down", BOB, ready)],
        &[("past the healer", BOB, healed), ("go down", ANN, ready)],
    );
    let orders = tell_all(hunter_orders, &not_yet);
    let answer = "is now going to find & defend your flag.";
    for (team, job) in [("red", "Defend Red Flag"), ("blue", "Defend Blue Flag")] {
        orders.are_read_in(&[(team, DEE, answer), (team, DEE, job)], &[]);
    }
    paired([&told]).shows_paired_commands("stories::programs_do_the_same");
    // A number in a weather program is an hour. The same monster remembers two
    // o'clock when three strikes. The one waiting for 100 never speaks.
    for telling in &told.tellings {
        let read = &telling.read[&("time passes".to_owned(), ANN.to_owned())];
        assert_eq!(read.matches("The watch saw 2 then 3.").count(), 1);
        assert!(!telling.is_read("The hour strikes."));
    }
    let teams = "you can not hit that player.";
    let god = "I really dont think thats a good idea!";
    told.are_read_in(
        &[
            ("the referee comes", GOD, "Arena Pkill is now turned on"),
            ("two colours", ANN, teams),
            ("one colour", ANN, god),
            ("the referee looks", GOD, "Mpstate: 7"),
            ("the referee looks", GOD, "Total     : 7"),
            ("the referee looks", GOD, "Known     : A Mixed Tale"),
            ("the referee looks", GOD, "Affected by:"),
        ],
        &[("two colours", ANN, god), ("one colour", ANN, teams)],
    );
    told.are_read_in(
        &[
            ("they talk", BOB, "Born with home 0."),
            ("they talk", BOB, "First home 20."),
            ("they talk", BOB, "First arrival in 20."),
            ("they talk", BOB, "Now at home 3131."),
            ("they talk", BOB, "Standing in 3131."),
            ("they talk", BOB, "Missing home 48001."),
            ("they talk", BOB, "Still in 3131."),
            ("a monster keeps a number", ANN, "I remember both numbers."),
        ],
        &[],
    );
    told.are_read_in(
        &[
            ("what only monsters can", FAY, "You are paralyzed"),
            ("what only monsters can", FAY, "\tA wind goes by."),
            ("what only monsters can", ANN, "\tThe wind is for you."),
            ("what only monsters can", ANN, "My sword is gone."),
            ("what only monsters can", ANN, "My visitor is gone."),
        ],
        &[],
    );
    // Taking the bread moves them. A bag they carry is still at hand.
    told.are_read_in(
        &[
            ("on the floor", CID, "The loaf brought you to the bank."),
            ("in the bag", HAL, "The loaf brought you to the bank."),
            (
                "the bag comes too",
                DEE,
                "The loaf brought you to the bank.",
            ),
            ("the bag comes too", DEE, "You get thing 2 from thing 4."),
        ],
        &[
            ("on the floor", CID, "You get thing 2."),
            ("in the bag", HAL, "You get thing 2 from thing 4."),
        ],
    );
    told.are_read_in(
        &[
            ("a line is taken", ANN, "73blue:---:~::"),
            ("a line is taken", ANN, "7::::"),
            ("a line is taken", ANN, "A Mixed Tale:19:%old: 8"),
            ("the zone refuses", BOB, "Somebody is looking for you."),
            ("the zone refuses", ANN, "unable to find traces"),
            ("the tracker kneels", BOB, "Somebody is looking for you."),
            ("the tracker kneels", ANN, "kneel upon one knee"),
            ("the tracker kneels", ANN, "unable to find traces"),
            ("the zone lets her", BOB, "Somebody is looking for you."),
            ("the zone lets her", ANN, "quarry to the east"),
            ("still hunting", ANN, "faint trail to the east"),
            ("no longer hunting", ANN, "found your target"),
            ("a line is taken", ANN, "The result is: 173\n\r"),
            ("a line is taken", BOB, "The result is: 1\n\r"),
        ],
        &[],
    );
    let never = never_done(&told.seen, Called::all().filter(is_for_programs));
    assert!(
        never.is_empty(),
        "The server in Rust does these commands of programs, and nothing compares them with C++: \
         {never:?}. Have a program type each, in PROGRAMS in conformance/tests/suite/stories.rs."
    );
    // A program that is not found is silent in the game.
    let read = "Programs: older language: monsters 2, newer one: monsters 2, items 1, rooms 1, \
                zones 4. Files that are not there: 0.";
    told.are_logged(&[read]);
    conformance::inventory::behavior::shows_behaviors(
        "stories::programs_do_the_same",
        &[conformance::inventory::behavior::Observation::paired(
            "loop",
            "weather and calendar",
            "stories::programs_do_the_same",
            "loop:weather_calendar",
            "hour_tick",
            "programs_and_clock_matched",
            "programs_and_clock_matched",
        )],
    );
}

#[test]
fn the_game_ends_when_a_god_says_so() {
    let told = tell_all(ends, &[]);
    // That is a pulse after they were told so.
    let everybody = "but nobody is gone";
    let reads = [
        ("in twelve minutes", BOB, "in 12 minutes."),
        (
            "in twelve minutes",
            FAY,
            "[Automatic shutdown started by Propgod for 12 minutes.]",
        ),
        ("in twelve minutes", GOD, "There is already a shutdown"),
        ("in twelve minutes", GOD, "in 12.0 minutes."),
        ("in twelve minutes", GOD, " affect "),
        ("in twelve minutes", GOD, " auto shutdown"),
        ("a quarter of one later", GOD, "in 11.8 minutes."),
        ("and half of one later", GOD, "in 11.2 minutes."),
        ("ten are left", BOB, "in 10 minutes."),
        ("five are left", BOB, "in 5 minutes."),
        ("one is left", BOB, "in 1 minute."),
        (everybody, BOB, "You wake, and sit up."),
        (everybody, BOB, "You stand up."),
        (everybody, CID, "You can't wake up!"),
        (everybody, EVE, "forced you to 'return'"),
        (everybody, DEE, "Saving"),
        ("one is paralysed", HAL, "Your limbs freeze in place!"),
        (everybody, HAL, "forced you to 'return'"),
        (everybody, ANN, "Rebooting..."),
        (everybody, GOD, "in 0.0 minutes."),
        (everybody, BOB, "has been canceled."),
        (
            "a letter waits",
            BOB,
            "She smiles and melts into the earth.",
        ),
        ("a letter waits", GOD, "Ok, they're now a guildmaster."),
        ("before the day away", CID, "Spell : 'sleep'"),
        ("before the day away", ANN, "quest     "),
        ("before the day away", ANN, "guild desc [slot number]"),
        ("the notice", GOD, "look after yourselves"),
        ("the next day", ANN, "guild desc [slot number]"),
        ("the next day", ANN, "Total guilds: 0 of 25"),
        (
            "the next day",
            CID,
            "You have nothing affecting you at this time.",
        ),
        ("the next day", CID, "You have 1 items waiting in storage."),
        ("the next day", CID, "She hands you thing 1 from "),
        ("one delivery", CID, "Nope... nothing for you."),
        // Two copies would be listed as a heap, without the armor's condition.
        ("one delivery", CID, "thing 1 (excellent condition)"),
    ];
    // Without the patch an early warning came, and whoever could not move got up.
    let reads_not = [
        (everybody, HAL, "forced you to 'wake'"),
        ("in twelve minutes", DEE, "[Automatic shutdown started by"),
        ("the next day", ANN, "quest     "),
        ("one delivery", BOB, "thing 1"),
    ];
    told.are_read_in(&reads, &reads_not);
    told.are_logged(&[
        "Automatic shutdown started by Propgod for 12 minutes.",
        "Shutdown canceled by Propfay.",
        "Reboot by Propgod.",
        "Shutdown by Propgod.",
    ]);
    conformance::inventory::behavior::shows_behaviors(
        "stories::the_game_ends_when_a_god_says_so",
        &[conformance::inventory::behavior::Observation::paired(
            "timer",
            "shutdown at a time",
            "stories::the_game_ends_when_a_god_says_so",
            "timer:auto_shutdown",
            "cmd:shutdown_timer",
            "shutdown_timer_matched",
            "shutdown_timer_matched",
        )],
    );
}

#[test]
fn gods_do_players_a_favor() {
    let told = tell_all(favors, &[]);
    let (well, again) = ("how they are now", "bob begins again");
    let reads = [
        ("experience", GOD, "Max exp reimb is 100000."),
        ("experience", GOD, "Value is too high."),
        (
            "experience",
            GOD,
            "That character doesn't need reimbursing!",
        ),
        ("experience", GOD, "Only players need to be reimbursed"),
        ("experience", FAY, "That player is not around"),
        ("levels", GOD, "Character is now advanced."),
        ("levels", FAY, "Thou art not godly enough."),
        ("levels", BOB, "welcomes Propann to level 11!"),
        ("health", CID, "You have been fully healed by Propgod!"),
        ("health", GOD, "reroll is broken."),
        ("curses", ANN, "You can't let go of it"),
        ("curses", GOD, "briefly glows blue"),
        ("nobody begins again", GOD, "They have that class already."),
        (
            "nobody begins again",
            GOD,
            "Target must be level 125, not 124",
        ),
        (again, BOB, "You find yourself suddenly weaker"),
        (again, ANN, "Propbob is suddenly filled with potential."),
        (again, GOD, "The char must be a pure class."),
        ("things", BOB, "The gods take pity and reequip you."),
    ];
    let reads_not = [("health", ANN, "reroll"), (well, DEE, "You are hungry.")];
    told.are_read_in(&reads, &reads_not);
    told.are_logged(&["Propbob was just remorted by Propgod"]);
}

#[test]
fn a_god_sets_everything_by_hand() {
    // At 3 in the morning, with about half a minute before the ship comes.
    let landing = |seed| {
        let mut god = Save {
            trust: 9,
            god_info: [1, -1],
            log_flags: 0,
            ..in_room(3144, GOD)
        };
        // A pirate can attack before the observer tries the new exit.
        god.flags |= PlayerFlags::NOHASSLE.0 as i32;
        History::new("gangway", seed + 184, empty_world)
            .player(GOD, god, false)
            .log_in(GOD)
            .step("the crier", &[(GOD, "@set pirate 1")], 112)
            .step("on the pier", &[(GOD, "look"), (GOD, "east")], 6)
            .stop()
    };
    tell_all(landing, &NOT_YET_IN_GODS).are_read_in(
        &[
            ("the crier", GOD, "The Town Crier shouts"),
            ("on the pier", GOD, "A mean looking pirate"),
            ("on the pier", GOD, "Walking the Gang Plank"),
        ],
        &[],
    );
    // Like the ordinary command story, this one asks the game to consider a monster.
    let told = tell_all(by_hand, &NOT_YET_IN_COMMANDS);
    let hurts = "with a freezing storm of ice!";
    let ice = "the surroundings are blasted with ice!";
    let (off, races) = ("the ring is off", "races");
    let stronger = "average damage is slightly greater than yours";
    let peace = "Impolite magic is banned here.";
    let reads = [
        ("for everybody", ANN, "Trains are GO!"),
        ("before the night", GUS, "The gods take pity"),
        ("before the night", GUS, "You are not a newbie."),
        ("gus begs in the night", GOD, "Chaos variables: ON"),
        ("a storm that spares", GOD, "Chaos variables: OFF"),
        ("a storm that spares", GOD, "Area FX: Safe"),
        ("a deadly storm", GOD, "Area FX: Deadly"),
        ("another that spares", GOD, "Area FX: Safe"),
        ("a storm that spares", IDA, ice),
        ("a deadly storm", IDA, ice),
        ("a deadly storm", IDA, hurts),
        ("another that spares", IDA, ice),
        ("peace in the bank", GOD, peace),
        ("peace is lifted", GOD, "Nobody here by that name."),
        ("peace is back", GOD, peace),
        (
            "guilds of a monster and a shape",
            GOD,
            "Guild: [5] -  Flags: [6]",
        ),
        ("guilds of a monster and a shape", GOD, "GuildLevel[3]"),
        ("guilds of a monster and a shape", GOD, "Guild: [7]"),
        ("guilds of a monster and a shape", GOD, "GuildLevel[4]"),
        ("guilds of a monster and a shape", GOD, "Action pointer: 0"),
        ("guilds of a monster and a shape", GOD, "Action pointer: 1"),
        ("laid low", GOD, "50000("),
        ("laid low", GOD, stronger),
        ("hit points", GOD, "average damage"),
        ("down without dying", CID, "-11("),
        ("down without dying", CID, "umm, dead."),
        ("down without dying", CID, "you are DEAD!!!"),
        ("down without dying", DEE, "is lying here, dead."),
        ("restored from there", CID, "You have been fully healed"),
        ("cid is back up", CID, "standing."),
        ("a warrior wolf", EVE, "18/60 STR"),
        ("strength", GOD, "Str must be 18 to set this."),
        ("levels", GOD, "just tried to change your level."),
        (races, GOD, "A mortal can only have a player race."),
        (races, DEE, "blazing"),
        ("cid is a god", FAY, "The IMPs laugh at you."),
        (
            "cid is a god",
            GOD,
            "Only a player in their own body can be",
        ),
        ("cid has the commands", CID, "Pft!"),
        (
            "cid has the commands",
            CID,
            "Frozen. (freeze again to unfreeze)",
        ),
        ("cid has the commands", CID, "Unfrozen."),
        ("cid tries again", CID, "Wanna try typing that again?"),
        ("others begin as gods", FAY, "You are snooping: Propcid"),
        (
            "others begin as gods",
            FAY,
            "You may not listen to them any more.",
        ),
        ("they see their new rank", FAY, "You aren't nosy right now"),
        ("others begin as gods", BOB, "You eat Ambrosia that"),
        ("others begin as gods", GOD, "You restore them."),
        (off, ANN, "thing"),
    ];
    let not = [
        ("a storm that spares", IDA, hurts),
        ("another that spares", IDA, hurts),
        ("peace is lifted", GOD, peace),
        ("hit points", GOD, stronger),
    ];
    told.are_read_in(&reads, &not);
    told.are_logged(&["Chaos variables turned on.", "Pkill turned off."]);

    let told = tell_all(an_eruption, &NOT_YET_IN_GODS);
    let hour = "two in the morning";
    let out = "You are belted with debis from a volcanoe!";
    let inside = "You hear the cries of people caught by the volcano!";
    told.are_read_in(
        &[
            ("the order", GOD, "at 2am game time."),
            (hour, ANN, out),
            (hour, BOB, inside),
        ],
        &[(hour, ANN, inside), (hour, BOB, out)],
    );
    told.are_logged(&["begin Volcano effect"]);
}

/// Only a start with -p counts the keys in Amber's and Della's bags.
/// At a reset only a key that stays strictly below the limit can remain.
/// Follow Della's key as she plays, quits in the saddle and comes back.
fn keys_at_start(counting: bool) {
    fn keys(label: &str) -> World {
        let world = world_with(
            label,
            &[
                &format!("O 0 {KEY} 3 {GUARDS}"),
                &format!("O 0 {KEY} 4 {PARK}"),
            ],
        );
        // A whole word with which only this thing can be removed between resets.
        edit(&world, "tinyworld.obj", KEY.into(), |object| {
            let (_, rest) = object.split_once('~').unwrap();
            format!("#{KEY}\ntrialkey~{rest}")
        });
        // The Void has its own sleeping zone. Bread always arrives.
        // Another cup arrives only when the saved cup is not counted yet.
        let zones = world.lib().join("tinyworld.zon");
        let mut files =
            format!("#0\nStore~\n3 99 0\nO 0 3102 2 0\nO 0 {BREAD} -1 0\nS\n").into_bytes();
        files.extend(fs::read(&zones).unwrap());
        fs::write(zones, files).unwrap();
        let mut iris = in_room(GUARDS, "iris");
        let sack = bag();
        let cup = Object {
            vnum: 3102,
            type_flag: ItemKind::DrinkContainer as u8,
            owner: sack.ident,
            ..item(1, -1)
        };
        iris.objects = vec![sack, cup];
        fs::write(world.save_path("iris"), iris.encode()).unwrap();
        let mut amber = in_room(GUARDS, "amber");
        let (_, sound, pulses) = SOUNDING[0];
        let bell = Object {
            vnum: sound,
            type_flag: 23,
            value: [pulses + 5, 0, 0, 0],
            ..item(6, -1)
        };
        let sack = bag();
        let inside = Object {
            owner: sack.ident,
            ident: 5,
            ..key()
        };
        amber.objects = vec![sack, inside, bell];
        amber.aliases.clear();
        let mut bytes = amber.encode();
        // Both reads skip the missing alias.
        *bytes.last_mut().unwrap() = 1;
        assert!(game::save::read(&bytes).is_err());
        fs::write(world.save_path("amber"), bytes).unwrap();

        // The second item ends too soon. The first gets a report line
        // with -p but is never counted.
        let mut belle = in_room(GUARDS, "belle");
        belle.objects = vec![key()];
        belle.aliases.clear();
        // Keep the aliases readable. A full load then reaches the key.
        let (mut bytes, fields) = belle.encode_with_fields();
        let count = fields.iter().find(|f| f.name == "object count").unwrap();
        bytes[count.start] = 2;
        assert!(game::save::read(&bytes).is_err());
        fs::write(world.save_path("belle"), bytes).unwrap();
        world
    }

    const DELLA: &str = "della";
    let [_, _, _, mut god] = people([GUARDS; 4]);
    god.trust = 10;
    god.log_flags = 0;
    let mut rider = knows(
        in_room(GUARDS, DELLA),
        Class::Ranger,
        &[Skill::Mount, Skill::Ride],
    );
    (rider.level, rider.max_level) = ([60; 16], [60; 16]);
    (rider.points.hit, rider.points.mana, rider.points.moves) = (9_000, 9_000, 9_000);
    rider.points.max_hit = 9_000;
    rider.points.gold = 50_000;
    rider.rent_cost = 0;
    let sack = bag();
    let inside = Object {
        owner: sack.ident,
        ident: 5,
        ..key()
    };
    rider.objects = vec![sack, inside];
    let history = History::new("one-key", 1, keys)
        .player(DELLA, rider, false)
        .player(GOD, god, false)
        .log_in(GOD)
        .step("the floor", &[(GOD, "get all")], 3);
    let at_four = [
        (GOD, "goto 3112"),
        (GOD, "purge trialkey"),
        (GOD, "goto 3110"),
    ];
    let recheck = |history: History, name| {
        let below = [(GOD, "zreset"), (GOD, "get all")];
        history.step(name, &[&below[..], &at_four[..]].concat(), 8)
    };
    let history = if counting {
        let here = history
            .counting_saves()
            .step("the park", &at_four, 6)
            .log_in(DELLA)
            .step("riding", &[(DELLA, "cast 'mount'")], 27)
            .step(
                "in the saddle",
                &[(DELLA, "sit"), (DELLA, "look in bag")],
                4,
            );
        let away = recheck(here, "live key").step("quits riding", &[(DELLA, "quit")], 4);
        let back = recheck(away, "saved key")
            .step("returns", &[(DELLA, "1")], 5)
            .step("on foot", &[(DELLA, "stand"), (DELLA, "look in bag")], 4);
        recheck(back, "live again")
            .step("a second ride", &[(DELLA, "cast 'mount'")], 27)
            .step(
                "the mounts leave",
                &[(GOD, "goto della"), (GOD, "purge")],
                5,
            )
            .step("left standing", &[(DELLA, "stand")], 3)
    } else {
        history.step("the park", &[(GOD, "goto 3112"), (GOD, "get all")], 5)
    };
    let history = history
        .step("still asleep", &[(GOD, "goto 0"), (GOD, "get all")], 5)
        .step(
            "the first mortal",
            &[(GOD, "load player iris"), (GOD, "get all")],
            5,
        )
        .step("broken aliases", &[(GOD, "load player amber")], 3)
        .step("cut after a key", &[(GOD, "load player belle")], 3)
        .stop();
    let there = record(&history, &Side::of(REFERENCE));
    let here = record(&history, &Side::of(Build::Port));
    let differences = findings(&there, &here);
    if let Some(first) = differences.first() {
        panic!("counting {counting}: {first}");
    }
    for story in [&there, &here] {
        let text = |who, name| {
            let at = history
                .steps
                .iter()
                .position(|step| step.name == name)
                .unwrap();
            story.text_of(who, at)
        };
        let read = text(GOD, "the floor");
        assert_eq!(read.contains("You see nothing here."), counting, "{read}");
        assert_eq!(read.contains("You get "), !counting, "{read}");
        if counting {
            let park = text(GOD, "the park");
            assert!(
                park.contains("Ok.") && !park.contains("I don't see that here."),
                "{park}"
            );
            for step in ["live key", "saved key", "live again"] {
                let read = text(GOD, step);
                assert!(
                    read.contains("The zone is now loaded and reset."),
                    "{step} {read}"
                );
                assert!(read.contains("You see nothing here."), "{step} {read}");
                assert!(
                    read.contains("Ok.") && !read.contains("I don't see that here."),
                    "{read}"
                );
            }
            for step in ["riding", "a second ride"] {
                assert!(text(DELLA, step).contains("You hop on your mount's back."));
            }
            assert!(text(DELLA, "quits riding").contains("Goodbye, friend.."));
            assert!(text(DELLA, "in the saddle").contains("Not while riding"));
            for step in ["in the saddle", "on foot"] {
                assert!(text(DELLA, step).contains("thing 0"), "{step}");
            }
            for step in ["on foot", "left standing"] {
                assert!(
                    text(DELLA, step).contains("You are already standing."),
                    "{step}"
                );
            }
        } else {
            assert!(text(GOD, "the park").contains("You get "));
        }
        let before = text(GOD, "still asleep");
        assert!(before.contains("You see nothing here."), "{before}");
        let after = text(GOD, "the first mortal");
        assert!(after.contains("out of the smoke steps"), "{after}");
        assert_eq!(
            after.matches("You get ").count(),
            if counting { 1 } else { 2 },
            "{after}"
        );
        for (step, turns) in [("broken aliases", 0), ("cut after a key", 1)] {
            let read = text(GOD, step);
            assert!(read.contains("No player by that name."), "{step} {read}");
            let made = story
                .observed
                .iter()
                .filter_map(|(at, seen)| match seen {
                    Ok(Value::Draws(draws)) if at.step_name == step => Some(draws),
                    _ => None,
                })
                .flatten()
                .filter(|draw| draw.between == Some((0, 199)))
                .count();
            assert_eq!(made, turns, "{step}");
        }
        let lines = |file: &str, name: &[u8]| {
            let log = fs::read(story.world.lib().join(file)).unwrap();
            log.split(|b| *b == b'\n')
                .filter(|row| row.starts_with(name))
                .count()
        };
        assert_eq!(
            lines("PLAYERS.LOG", b"Amber "),
            if counting { 2 } else { 1 }
        );
        assert_eq!(lines("PLAYERS.LOG", b"Belle "), usize::from(!counting));
        assert_eq!(
            lines("OBJECTSBYPLAYER.LOG", b"Amber "),
            if counting { 6 } else { 0 }
        );
        assert_eq!(
            lines("OBJECTSBYPLAYER.LOG", b"Belle "),
            1 + usize::from(counting)
        );
    }
    for file in [
        "PLAYERS.LOG",
        "OBJECTSBYPLAYER.LOG",
        "OBJECTSBYOBJECT.LOG",
        "OBJECTSBYSITE.LOG",
    ] {
        let reports = |story: &Record| fs::read(story.world.lib().join(file)).unwrap();
        assert_eq!(reports(&there), reports(&here), "{file}");
    }
    there.world.delete();
    here.world.delete();
}

/// Both ways of giving rank refuse a monster.
#[test]
fn only_a_player_can_be_a_god() {
    keys_at_start(false);
    keys_at_start(true);

    let [_, _, _, mut god] = people([GUARDS; 4]);
    god.trust = 10;
    god.log_flags = 0;
    god.hostname = b"prior.example.invalid".to_vec();
    god.rent_cost = 0;
    god.points.gold = 100_000;
    god.points.bank = 0;
    god.points.exp = -1;
    let words = b"old relic in more than forty bytes \xe4 of keywords";
    let relic = Object {
        vnum: -1,
        name: words.to_vec(),
        ..item(1, -1)
    };
    god.objects = vec![key(), relic];
    fn with_an_old_save(label: &str) -> World {
        let world = city(label);
        fs::write(world.save_path("belle"), cut()).unwrap();
        world
    }
    fn cut() -> Vec<u8> {
        // The character was renamed. The file stops in the last item.
        let mut saved = in_room(GUARDS, "amber");
        saved.hostname = b"away.example.invalid".to_vec();
        saved.points.exp = 1234;
        saved.objects = vec![key()];
        saved.aliases.clear();
        let mut file = saved.encode();
        file.truncate(file.len() - 2);
        file
    }
    let history = History::new("check-settings", 1, with_an_old_save)
        .player(GOD, god, false)
        .log_in(GOD)
        .step(
            "rank",
            &[(GOD, "wizset all dummy"), (GOD, "@set trust dummy 5")],
            2,
        )
        .step("last visit", &[(GOD, "laston belle")], 1)
        .step("leave a page", &[(GOD, "page belle hello")], 4)
        .stop();
    let there = record(&history, &Side::of(REFERENCE));
    let refusal = "Only a player in their own body can be a god.";
    // The scan takes b before p. The name, password and menu read Propgod again.
    // Laston and Page read only the other character, under the old internal name.
    let key = game::world::number::ItemNumber(KEY.into());
    let index = conformance::world::shipped().items.place(key).unwrap();
    let player = format!("{:<15} {:<15} {:<3}\n", "Propgod", u32::MAX, 20).repeat(5);
    let old = format!("{:<15} {:<15} {:<3}\n", "Amber", 1234, 20);
    let player = format!("{old}{player}{old}{old}");
    let mut by_player = format!(
        "{:<15} {:<40} {index:<7}\n{:<15} ",
        "Propgod", "thing", "Propgod"
    )
    .into_bytes();
    by_player.extend_from_slice(words);
    by_player.extend_from_slice(b" -1     \n");
    let mut by_object = format!("{:<40}    {:<15}\n", "thing", "Propgod").into_bytes();
    by_object.extend_from_slice(words);
    by_object.extend_from_slice(b"    Propgod        \n");
    let mut by_site = b"thing, prior.example.invalid(Propgod)\n".to_vec();
    by_site.extend_from_slice(words);
    by_site.extend_from_slice(b", prior.example.invalid(Propgod)\n");
    let here = record(&history, &Side::of(Build::Port));
    for whole in [&there, &here] {
        let read = |name: &str| {
            let at = history.steps.iter().position(|s| s.name == name).unwrap();
            whole.text_of(GOD, at)
        };
        assert_eq!(read("rank").matches(refusal).count(), 2);
        let visit = read("last visit");
        let page = read("leave a page");
        assert!(visit.contains("Belle was last seen Sun Sep 13 12:26:40 2020."));
        assert!(visit.contains("and was logged in from away.example.invalid."));
        assert!(!visit.contains("Amber was last seen"));
        assert!(!visit.contains("No pages for mortals"));
        assert!(page.contains("No pages for mortals\n\r"));
        assert!(!page.contains("was last seen"));
        assert!(!page.contains("No such player"));
        assert_eq!(fs::read(whole.world.save_path("belle")).unwrap(), cut());
        let lib = whole.world.lib();
        for (file, expected) in [
            ("PLAYERS.LOG", player.as_bytes()),
            ("OBJECTSBYPLAYER.LOG", by_player.as_slice()),
            ("OBJECTSBYOBJECT.LOG", by_object.as_slice()),
            ("OBJECTSBYSITE.LOG", by_site.as_slice()),
        ] {
            let observed = fs::read(lib.join(file)).unwrap();
            assert!(observed == expected, "different report {file}");
        }
        assert!(!lib.join("PLAYERSITES.LOG").exists());
    }
    here.world.delete();
    there.world.delete();
}

/// The complete story starts afresh for each seed. Check every command
/// and every expected omission separately in both worlds.
#[test]
fn commands_of_gods_do_the_same() {
    let both = check_gods(SEEDS[0]);
    both.shows_paired_commands("stories::commands_of_gods_do_the_same");
}

#[test]
fn instazone_accepts_a_given_name_without_a_short_description() {
    // SetShort can leave a player with a name to log in by and no short description.
    // The latter would make an empty file name. Giving one still works.
    let blank = |seed| {
        let [_, _, _, god] = people([GUARDS; 4]);
        let mut story = History::new("no short description", seed, city_of_gods)
            .player(GOD, god, false)
            .log_in(GOD)
            .step("default", &[(GOD, "instazone 399 399")], 2)
            .step("chosen", &[(GOD, "instazone 399 399 sketch")], 2)
            .stop();
        story.players[0].save.as_mut().unwrap().short_descr.clear();
        story
    };
    let failed = "Couldn't make file.. try again later";
    tell_with(blank, &NOT_YET_IN_GODS, &[SEEDS[0]])
        .are_read_in(&[("default", GOD, failed)], &[("chosen", GOD, failed)]);
}

/// Each pair has one number. Only its name distinguishes one entry
/// from the other, whichever of them a search by number would find.
#[test]
fn load_keeps_the_kind_chosen_by_name() {
    fn twins(label: &str) -> World {
        // VMOB_EROK assigns PracticeMaster to just one fox. The
        // procedure of the astral berry likewise belongs to one bell.
        const FOX: i32 = 699;
        const BELL: i32 = 552;
        let world = world_with(label, &[&format!("X 0 {BELL} {GUARDS}")]);
        fs::create_dir_all(world.lib().join("mail/p")).unwrap();
        let pair = |number, beast| {
            let one = |color| {
                format!(
                    "#{number}\n{color}{beast}~\na {color} {beast}~\nA {color} {beast}.\n~\nGrey.\n~\n\
                     3 0 0 S\n1 20 10 1d1+4 1d2+0\n10 50\n8 8 0\n"
                )
            };
            one("red") + &one("blue")
        };
        let bell = |name| {
            format!(
                "#{BELL}\n{name}bell~\na {name} bell~\nA small bell lies here.~\n~\n\
                 12 0 1\n0 0 0 0\n1 1 0\n0 0 0\n"
            )
        };
        edit(&world, "tinyworld.mob", FOX, |_| pair(FOX, "fox"));
        edit(&world, "tinyworld.mob", DUMMY, |_| pair(DUMMY, "swan"));
        edit(&world, "tinyworld.obj", BELL, |_| {
            bell("red") + &bell("blue")
        });
        let bells = ">command_prog(knock, ch=$n) {\n \
            %one = LoadObjOnChar(ch, \"redbell\")\n \
            %two = LoadObjOnChar(ch, \"bluebell\")\n \
            SendToChar(\"First came \" + GetShort(one) + \".\", ch)\n \
            SendToChar(\"Then came \" + GetShort(two) + \".\", ch)\n \
            return 1\n}\n";
        give_room_script(&world, GUARDS, "two-bells", bells);
        // A shop buys either bell but makes only the one its number finds.
        let files = world.lib();
        let reply = "%s Very well.~\n".repeat(7);
        let shop = format!(
            "#0~\n{BELL}\n-1\n-1\n-1\n-1\n1.0\n1.0\n12\n12\n12\n12\n12\n\
             {reply}1\n0\n{DUMMY}\n0\n{GUARDS}\n0\n12\n13\n28\n2000\n$~\n"
        );
        fs::write(files.join("tinyworld.shp"), shop).unwrap();
        // A program read by number belongs to only one of each pair.
        fs::write(files.join("mobprogs/mobprog.ini"), format!("{FOX} fox\n")).unwrap();
        fs::write(
            files.join("mobprogs/fox.prg"),
            ">speech_prog p copper\nmpsend here A fox listens.\n~\n@\n",
        )
        .unwrap();
        fs::write(files.join("progs/mobprog.ini"), format!("{FOX} fox\n")).unwrap();
        fs::write(
            files.join("progs/mobprogs/fox.prg"),
            ">speech_prog(violet, ch=$n) {\n SendToChar(\"A fox answers.\", ch)\n}\n",
        )
        .unwrap();
        fs::write(files.join("progs/objprog.ini"), format!("{BELL} bell\n")).unwrap();
        fs::write(
            files.join("progs/objprogs/bell.prg"),
            ">drop_prog(100, ch=$n) {\n SendToChar(\"A bell rings.\", ch)\n}\n",
        )
        .unwrap();
        world
    }
    let trial = |seed| {
        let [_, bob, _, mut god] = people([GUARDS; 4]);
        god.points.gold = 2000;
        god.flags |= PlayerFlags::CONTINUOUS.0 as i32;
        History::new("two of a number", seed, twins)
            .player(BOB, bob, false)
            .player(GOD, god, false)
            .log_in(GOD)
            .step(
                "the names",
                &[
                    (GOD, "load m redfox"),
                    (GOD, "load m bluefox"),
                    (GOD, "load o full redbell"),
                    (GOD, "load o bluebell"),
                ],
                12,
            )
            .step(
                "the assignments",
                &[
                    (GOD, "stat redfox"),
                    (GOD, "stat bluefox"),
                    (GOD, "stat redbell"),
                    (GOD, "stat bluebell"),
                ],
                10,
            )
            .step("asked by a program", &[(GOD, "knock")], 3)
            .step(
                "which one",
                &[
                    (GOD, "mpstat redfox"),
                    (GOD, "mpstat bluefox"),
                    (GOD, "opstat redbell"),
                    (GOD, "opstat bluebell"),
                ],
                10,
            )
            .step("a call", &[(GOD, "say copper"), (GOD, "say violet")], 8)
            .step(
                "letters waiting",
                &[
                    (GOD, "post redbell propbob"),
                    (GOD, "post bluebell propbob"),
                    (GOD, "show objects redbell"),
                    (GOD, "show objects bluebell"),
                ],
                12,
            )
            // The bells look alike on the ground. Give the foxes the
            // same short name too. Both pairs must still show separately.
            .step(
                "alike",
                &[
                    (GOD, "string c bluefox short a red fox"),
                    (GOD, "drop all"),
                    (GOD, "look"),
                ],
                8,
            )
            // Only the bell found by number goes. Resetting again must
            // leave the other one on the floor, whichever it is.
            .step(
                "they go",
                &[
                    (GOD, "zreset"),
                    (GOD, "zreset"),
                    (GOD, "show objects redbell"),
                    (GOD, "show objects bluebell"),
                    (GOD, "look"),
                    (GOD, "purge"),
                ],
                14,
            )
            .step(
                "the shop opens",
                &[
                    (GOD, "load m redswan"),
                    (GOD, "load m blueswan"),
                    (GOD, "stat redswan"),
                    (GOD, "stat blueswan"),
                ],
                12,
            )
            .step(
                "the two bells",
                &[
                    (GOD, "load o full redbell"),
                    (GOD, "load o full bluebell"),
                    (GOD, "sell redbell"),
                    (GOD, "sell bluebell"),
                    (GOD, "buy redbell"),
                    (GOD, "buy bluebell"),
                    (GOD, "list"),
                ],
                16,
            )
            .stop()
    };
    tell_with(trial, &NOT_YET_IN_GODS, &[SEEDS[0]]).are_read_in(
        &[
            ("the names", GOD, "You load a red fox."),
            ("the names", GOD, "You load a blue fox."),
            ("the names", GOD, "You now have a red bell."),
            ("the names", GOD, "You now have a blue bell."),
            ("the assignments", GOD, "Mobile Special procedure : Exists"),
            ("the assignments", GOD, "Mobile Special procedure : None"),
            ("the assignments", GOD, "Special procedure : exists"),
            ("the assignments", GOD, "Special procedure : No\n"),
            ("asked by a program", GOD, "First came a red bell."),
            ("asked by a program", GOD, "Then came a blue bell."),
            ("which one", GOD, "Has no mobprograms2 attached"),
            ("which one", GOD, "Has no objprogams2 attached"),
            ("a call", GOD, "A fox listens."),
            ("a call", GOD, "A fox answers."),
            ("letters waiting", GOD, "500 coins, and a a red bell."),
            ("letters waiting", GOD, "500 coins, and a a blue bell."),
            ("letters waiting", GOD, "   2    -1  redbell"),
            ("letters waiting", GOD, "   2    -1  bluebell"),
            ("alike", GOD, "A bell rings."),
            ("alike", GOD, "A small bell lies here."),
            ("alike", GOD, "A red fox."),
            ("alike", GOD, "A blue fox."),
            ("they go", GOD, "The zone is now loaded and reset."),
            ("they go", GOD, "   2    -1  "),
            ("the shop opens", GOD, "Items in inventory: 0,"),
            ("the shop opens", GOD, "Items in inventory: 1,"),
            ("the two bells", GOD, "The shopkeeper now has a red bell."),
            ("the two bells", GOD, "The shopkeeper now has a blue bell."),
            ("the two bells", GOD, "You buy a red bell."),
            ("the two bells", GOD, "You buy a blue bell."),
            ("the two bells", GOD, "You can buy:"),
        ],
        &[
            ("alike", GOD, "A small bell lies here.[2]"),
            ("alike", GOD, "fox. [2]"),
        ],
    );
}

#[test]
fn commands_of_gods_do_the_same_again() {
    check_gods(SEEDS[1]).shows_paired_commands("stories::commands_of_gods_do_the_same_again");
}

fn check_gods(seed: u64) -> Paired {
    let told = tell_with(gods, &NOT_YET_IN_GODS, &[seed]);
    let both = paired([&told]);
    for word in ["slownames", "wizset", "edit", "rload", "zreset"] {
        assert!(both.0.contains(word), "no pair for {word}");
    }
    let count = program_words().count();
    for command in program_words() {
        let word = command.name();
        assert!(both.0.contains(word), "no pair for {word}");
    }
    for one in &told.tellings {
        for who in [ANN, GOD] {
            let said = &one.read[&("they are no monsters".to_owned(), who.to_owned())];
            // The god still listens to Ann. Each of her refusals also arrives with a prefix.
            let copies = if who == GOD { count } else { 0 };
            assert_eq!(said.matches("% Huh?!?").count(), copies, "{who}");
            assert_eq!(said.matches("Huh?!?").count(), count + copies, "{who}");
        }
    }
    for step in ["at the bank", "still at the bank"] {
        told.are_read_in(
            &[
                (step, DEE, "Special procedure : Exists"),
                (step, DEE, "Your balance is "),
                (step, DEE, "Rings 7"),
            ],
            &[],
        );
    }
    told.are_read_in(&[("reading the bank", DEE, "Done.")], &[]);
    told.are_read_in(
        &[
            ("blank door", GOD, "The  is closed."),
            ("blank door", GOD, "I see no latch there."),
            ("blank door", EVE, "The  seems to be closed."),
            ("read door", GOD, "You see nothing special."),
            ("read door", GOD, "Direction up . Keyword : None"),
            ("read door", GOD, "UNDEFINED"),
        ],
        &[
            ("blank door", GOD, "You see nothing special."),
            ("blank door", GOD, "Direction up . Keyword : None"),
            ("blank door", GOD, "UNDEFINED"),
        ],
    );
    told.are_read_in(
        &[
            ("unwritten name", GOD, "Room name: , Of zone : 148."),
            ("unwritten description", GOD, "Description:"),
        ],
        &[("unwritten description", GOD, "(null)")],
    );
    let notice = "scrambles reality.";
    told.are_read_in(
        &[
            ("reading the occupied room", DEE, notice),
            ("still in the room", EVE, "Third room"),
            ("still in the room", DEE, "Third room"),
        ],
        &[
            ("reading the occupied room", GOD, notice),
            ("reading the occupied room", EVE, notice),
        ],
    );
    // An immortal monster still shows its levels, without calling itself a player.
    told.are_read_in(
        &[("player", FAY, "Your levels:"), ("player", FAY, "Ma:125")],
        &[("player", FAY, "a multiclass player.")],
    );
    // The steps on which more depends than that both servers say the same.
    for one in &told.tellings {
        // Cid arrived while names were on. The others arrived before
        // then and all keep their own addresses after the second switch.
        let text = &one.read[&("numbers again".to_owned(), GOD.to_owned())];
        let listed = |number: &str, name: &str, host: &str| {
            text.lines().any(|row| {
                let mut fields = row.split_ascii_whitespace();
                fields.next() == Some(number)
                    && fields
                        .next()
                        .is_some_and(|who| who.eq_ignore_ascii_case(name))
                    && row.ends_with(host)
            })
        };
        assert!(listed(
            "[46]",
            CID,
            " : caller.example.east.west.south.north.central.marketplace.sanctuar"
        ));
        assert!(listed("[40]", ANN, " : 127.0.0.1"));
        assert_eq!(
            text.matches(" : caller.example.east.west.south.north.central.marketplace.sanctuar")
                .count(),
            1
        );

        let text = one.read[&("path".to_owned(), GOD.to_owned())].replace('\r', "");
        let route = "shortest route to the sanctuary grocer\ned\n";
        assert_eq!(text.matches(route).count(), 2);
        assert!(text.contains(&format!("15\n{route}")));
        assert_eq!(text.matches("shortest route to Propbob\ne\n").count(), 2);
        // Only the ordinary name asks the zone. The exact one is case-sensitive.
        let bob = &one.read[&("path".to_owned(), BOB.to_owned())];
        assert_eq!(bob.matches("Somebody is looking for you.").count(), 1);
    }
    let finds_dee = "a lesser god finds dee in the drunk";
    let reads = [
        ("string", GOD, "You have to supply a name!"),
        ("string", GOD, "That field is undefined for monsters."),
        ("string", EVE, "You can't change that field for players."),
        ("string", EVE, "That field is for monsters only."),
        ("a needle", GOD, "a golden needle"),
        ("an unwritten item", FAY, "Long description:\n\rNone"),
        ("the first hand", GOD, "New field."),
        ("the next hand", DEE, "That person is writing a message"),
        ("the next hand", DEE, "Modifying description."),
        ("both hands answers", GOD, "A phoenix"),
        ("both hands answers", DEE, "in flight"),
        ("the field goes", FAY, "Field deleted."),
        ("the field goes", EVE, "New field."),
        ("the field goes", GOD, "You have nothing left to write on."),
        ("the field goes", DEE, "You have nothing left to write on."),
        ("the new field", GOD, "A lily."),
        ("the new field", GOD, "No field with that keyword."),
        ("the new field", GOD, "A needle is here."),
        ("still unwritten", GOD, "You see nothing special about"),
        ("a title sheet", FAY, "Title: None"),
        ("ann chooses", GOD, "the news"),
        ("a blank description", DEE, "Inventory:"),
        ("one more line answers", GOD, "String too long - Truncated."),
        ("what is there", GOD, "The other hand"),
        ("what is there", GOD, "finishes it."),
        ("whoever listens", FAY, "You have nothing left to write on."),
        ("whoever listens", DEE, "You have nothing left to write on."),
        (
            "choosing a property",
            EVE,
            "You just don't have the skills quite yet.",
        ),
        ("load", EVE, "You want a player loaded, go log him in..."),
        ("choosing a property", GOD, "a long sword of Timus"),
        ("choosing a property", GOD, "a long sword of the Wretched"),
        ("choosing a property", GOD, "a long sword of Rage"),
        (
            "choosing a property",
            GOD,
            "Couldn't find a random load with that name.",
        ),
        (
            "choosing a property",
            GOD,
            "Couldn't find a chaos load with that load.",
        ),
        (
            "choosing a property",
            GOD,
            "That chaos load couldn't be found.",
        ),
        ("choosing a property", GOD, "a long sword of Solaar"),
        ("choosing a property", GOD, " object sound "),
        (
            "goto",
            GOD,
            "You must supply a room number or a name or type goto home.",
        ),
        ("goto", GOD, "Sorry, that room # is too large."),
        ("@set", GOD, "fountlev   fountgold"),
        ("@set", GOD, "I don't see that person here"),
        ("create", GOD, "create <start> <end>"),
        ("create", GOD, "Room numbers go from 0 to 49999."),
        (
            "create",
            GOD,
            "You can create at most 13500 rooms at a time.",
        ),
        ("create", GOD, "You form much order out of Chaos"),
        ("create", GOD, "[40000] NONE"),
        ("create", GOD, "[40001] NONE"),
        ("rload", GOD, "Load? Fine!  Load we must, But what?"),
        ("rload", GOD, "You don't appear to have an area..."),
        ("rload", GOD, ".++"),
        ("rload", GOD, ".--"),
        ("rload", GOD, "could not all be found."),
        ("rload", EVE, "Illegal file name"),
        ("rload", GOD, "No rooms were changed."),
        ("rload", GOD, "Third room"),
        ("edit", GOD, "Must be in the format"),
        ("edit", GOD, "Format for a range"),
        ("edit", GOD, "No room exists with that number."),
        ("edit", GOD, "That exit doesn't seem to exist."),
        ("edit", GOD, "look without sound."),
        ("edit", EVE, "look with sound."),
        ("edit", EVE, "You have nothing left to write on."),
        ("edit", GOD, "Deleting exit."),
        (
            "room name answers",
            EVE,
            "Memory Available: [80]  Used: [0]  Remaining: [80]",
        ),
        (
            "room description answers",
            EVE,
            "Memory Available: [1024]  Used: [0]  Remaining: [1024]",
        ),
        (
            "a room text ends",
            EVE,
            "You have nothing left to write on.",
        ),
        ("a room text ends", EVE, "No room exists with that number."),
        ("three bells", DEE, "You have nothing left to write on."),
        ("three bells", DEE, "The Room of Bells"),
        ("rsave", GOD, "Save? Fine!  Save we must, But what?"),
        ("rsave", GOD, "I don't know those room #s."),
        ("rsave", GOD, "Can't write to disk now..try later"),
        ("rsave", GOD, "Done"),
        ("instazone", GOD, "Instazone <start_room> <end_room>"),
        ("swapzone", GOD, "Systax: swap [zone_num]"),
        ("swapzone", GOD, "Zone nubmer out of range"),
        ("swapzone", GOD, "I cannot swap that zone right now."),
        ("zreset", GOD, "That's not a real zone."),
        ("zreset", GOD, "The zone is now loaded and reset."),
        ("zexit", GOD, "That is not a valid zone number"),
        // The last room of the zone has a way into Sanctuary Proper.
        ("zexit", GOD, "399            3054 Sanctuary Proper"),
        ("a long line", GOD, "Line too long. Truncated to:"),
        ("a long line", GOD, "Time up:    "),
        ("a long line", GOD, "Input:      448 "),
        (
            "bob is turned out",
            BOB,
            "You have been Denied Access. Bye.",
        ),
        ("bob is turned out", FAY, "Output:     "),
        ("turned away answers", BOB, "You have been denied access."),
        ("turned away answers", FAY, "Output:     "),
        ("stats", GOD, "Time up:    "),
        ("stats", GOD, "Collector is already stopped"),
        ("stats", GOD, "Collector:  running"),
        ("stats", GOD, "Collector is already running."),
        ("stats", GOD, "You must stop the collector first."),
        ("stats", GOD, "Collector:  stopped"),
        ("stats", GOD, "Stats [stop|start [freq]|reset]"),
        ("slownames", GOD, "Names will be looked up!"),
        ("numbers again", GOD, "Names will not be looked up!"),
        // Each command finds her there, or it would not have asked whom it may touch.
        (finds_dee, GOD, "I think "),
        (finds_dee, GOD, "Maybe you shouldn't do that."),
        (finds_dee, GOD, "I don't think so!"),
        (finds_dee, GOD, "might object to that"),
        (finds_dee, GOD, "No, that's violent."),
        ("wizset", EVE, "Pft!"),
        ("find", GOD, "find !disconnect"),
        ("find", GOD, "Couldn't find nobody's group"),
        ("find", GOD, "-connected-"),
        ("find", GOD, "Need to supply a character"),
        ("a drunk is above bob", DEE, "Unfrozen."),
        ("they are no monsters", ANN, "Huh?!?"),
        ("they are no monsters", GOD, "Huh?!?"),
        ("path", GOD, "find path to who?"),
        ("path", GOD, "can't find 'em"),
        ("path", GOD, "shortest route to Propbob"),
        ("path", GOD, "shortest route to the sanctuary grocer"),
        ("meteor", GOD, "kills and deletes a PLAYER!"),
        ("meteor", GOD, "ow fishy fish fish!"),
        ("meteor", DEE, "Propgod tried to delete you."),
        // The prompt of a monster.
        ("a god is a monster", GOD, "*H:"),
        ("eve listens to a monster", EVE, "is already in use"),
        ("eve listens to a monster", EVE, "You failed."),
        ("dee listens to a monster", DEE, "Ok."),
        (
            "dee listens to a monster",
            DEE,
            "You are snooping: a brass dummy",
        ),
        ("nobody listens", DEE, "You are snooping: Propgod"),
        ("a monster goes and comes back", DEE, "% "),
        ("a monster bans", DEE, "*H:"),
        ("a monster bans", DEE, "Site banned."),
        ("a ruling on a monster", GOD, "Character Denied."),
        (
            "back to a borrowed monster answers",
            DEE,
            "You have been denied access.",
        ),
        ("ban", GOD, "Site banned."),
        ("unban", GOD, "Site unbanned."),
        ("a god decides", GOD, "second.example.org"),
        ("a god decides", GOD, "good.example.org"),
        ("wizrep", EVE, "You cannot look at that file!"),
        ("wizrep", GOD, "the dummy stands around"),
        ("stat", GOD, "Stats on who or what?"),
        ("stat", GOD, "Object name: [board"),
        ("stat", EVE, "Room name: "),
        (
            "teleport",
            EVE,
            "You are not godly enough to use that room!",
        ),
        ("nobody is there", EVE, "Trying to send a mortal"),
        ("two are there", EVE, "There's a private conversation"),
        ("load", GOD, "You load the secretary."),
        ("load", GOD, "There is no such monster."),
        ("load", GOD, "There is no such object."),
        ("load", GOD, "You now have a long sword."),
        ("load", EVE, "You load the secretary."),
        ("load", EVE, "You now have a danish pastry."),
        ("load", EVE, "REAL power"),
        ("load", EVE, "not a TACO"),
        ("load", EVE, "the skills quite yet"),
        ("load", EVE, "you cannot do this"),
        ("load", EVE, "go log him in"),
        ("purge", GOD, "I'm sorry, Dave."),
        ("purge", EVE, "I'm sorry, Dave."),
        (
            "a god goes to the quest",
            DEE,
            "instructions for the Capture the Flag",
        ),
        (
            "the quest starts",
            DEE,
            "You load The Red Team Scorekeeper.",
        ),
        ("the quest starts", DEE, "You now have The Blue Flag."),
        ("the quest starts", DEE, "You load The Blue Hunter."),
        // By patch 0270.
        ("at", GOD, "The object is not available."),
        ("nohassle", DEE, "NOHASSLE removed."),
        ("nohassle", GOD, "You can now be hassled again."),
        ("poofin", GOD, "Mortals cannot see you now."),
        ("rewiz", GOD, "[Loading Player: Prophal]"),
        ("rewiz", GOD, "[Version 33 player files: "),
        ("shutdown", GOD, "in 40000000 minutes."),
        ("users", DEE, "Sorry, but you cannot do that here!"),
        ("users", BOB, "Wanna try typing that again?"),
        ("events", GOD, "events <pulse|real> [mask]"),
        ("events", GOD, "Pulse Events: ("),
        ("events", GOD, "Real Events: ("),
        ("shutdown", GOD, " auto shutdown"),
    ];
    told.are_read_in(
        &reads,
        &[
            ("dee is a drunk", DEE, "find !disconnect"),
            ("wizrep", EVE, "the dummy stands around"),
            ("both hands answers", GOD, "Before"),
            ("a blank description", DEE, "You see nothing special about"),
            ("what is there", GOD, "First draft"),
        ],
    );
    told.are_logged(&[
        "Propgod loaded random item.",
        "Rand. Obj: (816) (Timus).",
        "Rand. Obj: (813) (Solaar).",
    ]);
    let never = never_done(&told.seen, of_gods().into_iter());
    assert!(
        never.is_empty(),
        "are refused in the story `gods`: {never:?}"
    );
    both
}

/// Who reads what is left for the gods, and who can take it away.
#[test]
fn a_message_is_for_whom_it_names() {
    let not_yet = [];
    let (left, comes) = ("Your message has been left", "propfay answers");
    let reads = [
        ("for any god", ANN, left),
        ("for any god", ANN, "You already have a page waiting"),
        ("for any god", BOB, left),
        ("for one", ANN, left),
        ("for one", ANN, "You already have a page waiting"),
        ("for one", GOD, "[Page: Propann propgod hello]"),
        ("for one", EVE, "[Page: Propgod propeve this is $n]"),
        ("for no god", ANN, "No pages for mortals...\n"),
        ("for no god", ANN, "No pages for mortals\n"),
        ("for no god", ANN, "No such player"),
        ("for no god", BOB, "Propcid was last seen "),
        ("for no god", GOD, "a little privacy"),
        ("for no god", EVE, "Propcid was last seen "),
        ("for a god in a monster", GOD, "Propcid was last seen "),
        ("a mortal asks", BOB, "No messages for mortals..."),
        ("a mortal asks", BOB, "Only imps are allowed"),
        ("gods ask", GOD, "propfay"),
        ("gods ask", EVE, "    is anybody there"),
        ("gods ask", EVE, "    No Message..."),
        ("gods ask", EVE, "    this is $n"),
        (
            "for a god in a monster",
            GOD,
            "[Page: Propann propgod is it you]",
        ),
        ("for a god in a monster", GOD, "What would a mob care"),
        ("in the same body answers", GOD, "Csocketed."),
        ("in the same body answers", GOD, "Reconnecting."),
        ("in the same body answers", GOD, "    is it you"),
        ("in the same body answers", GOD, "Last connected from: "),
        ("in the same body answers", GOD, "*H:"),
        ("in a borrowed body", GOD, "You are carrying:"),
        ("a god is back", GOD, "You return to your original form."),
        ("a god is back", GOD, "thing 42"),
        ("it is answered", GOD, "No appropriate pages."),
        ("it is taken back", ANN, "No appropriate pages."),
        // Else she would read all that follows in her own body.
        ("eve is a wolf", EVE, "You polymorph into"),
        (
            "for a god in a shape",
            EVE,
            "[Page: Propann propeve are you a wolf]",
        ),
        ("for a god in a shape", EVE, "    are you a wolf"),
        ("a gift in the store", GOD, "grabs thing 42."),
        ("the wolf saves", EVE, "thing 42"),
        ("propeve answers", EVE, "Last connected from: "),
        ("propeve answers", EVE, "    are you a wolf"),
        (comes, FAY, "    last"),
        ("before the link goes", GOD, "Coins: [100000]"),
        ("before the link goes", GOD, "Mana p.:[798/"),
        ("her waiting body", GOD, "Timer [37]"),
        ("her waiting body", GOD, "Mana p.:[768/"),
        ("before the wolf saves", GOD, "Coins: [100000]"),
        ("before the wolf saves", GOD, "Mana p.:[768/"),
        (
            "the god changes the amount in the store",
            GOD,
            "Coins: [29]",
        ),
        ("after the wolf saves", GOD, "Coins: [1776]"),
        ("after the wolf saves", GOD, "Exp: [123456]"),
        ("after the wolf saves", GOD, "Hit p.:[1/"),
        ("after the wolf saves", GOD, "Mana p.:[123/"),
        ("the wolf saves", EVE, "Saving."),
        ("after the wolf saves", GOD, "Timer [0]"),
        ("after the wolf saves", GOD, "Timer [18]"),
        ("eve comes back", EVE, "You return to your original form."),
        ("in her own body", GOD, "Timer [0]"),
        ("in her own body", GOD, "Coins: [1776]"),
        ("in her own body", GOD, "Mana p.:[123/"),
    ];
    let reads_not = [
        ("for no god", ANN, left),
        ("for no god", BOB, "logged in from"),
        ("for no god", GOD, "logged in from"),
        ("for no god", GOD, "Object (V) 32060"),
        ("for no god", EVE, "logged in from"),
        ("for a god in a monster", GOD, "logged in from"),
        ("in the same body answers", GOD, "PRESS RETURN"),
        ("in a borrowed body", GOD, "thing 42"),
        ("a mortal asks", BOB, "No appropriate pages."),
        ("gods ask", EVE, "propfay"),
        ("propfay connects", DEE, "Page"),
        ("before the gift is saved", EVE, "thing 42"),
        ("for one", DEE, "Page"),
    ];
    tell_all(messages, &not_yet).are_read_in(&reads, &reads_not);
}

/// Which god reads what of the log.
#[test]
fn gods_read_of_the_log_what_they_want() {
    let not_yet = [];
    let saved = "[The save propjan has the name Propida in it.]";
    let any = "[Page: Propann any who reads $n]";
    let no_help = "[Error in fil_log! Couldn't open filepointer to help_request/unknown_topic.log]";
    let bell = "[Bell [Room #3110]]";
    let no_ring = "[The Hero Ring is missing!]";
    let missing = "had no argument in mpset]";
    let vanished = "couldn't find vanished in mpset]";
    let word = "[Illegal name format in mpset: no ~ at variable name]";
    let (cid, fay) = (
        "[Loading Propcid's equipment]",
        "[Loading Propfay's equipment]",
    );
    let reads = [
        ("of nothing yet", GOD, "All logs are off."),
        ("of some things", GOD, "setlog quilan:\ttoggles"),
        ("of some things", GOD, "Player logs turned off"),
        ("of some things", GOD, "PLAYER ERROR \n"),
        ("of all", DEE, "All logs are on."),
        ("of all", DEE, "PLAYER ERROR \n"),
        ("on a channel", EVE, "Your log channel is off."),
        ("no such topic", ANN, "No help on that topic."),
        ("no such topic", GOD, no_help),
        ("no such topic", DEE, no_help),
        ("shared description answers", GOD, "No help on that topic."),
        ("shared description answers", GOD, no_help),
        ("shared description answers", DEE, no_help),
        ("extra description answers", GOD, "No help on that topic."),
        ("extra description answers", DEE, no_help),
        ("cid answers", CID, "No help on that topic."),
        ("cid answers", GOD, no_help),
        ("for any god", GOD, any),
        ("for any god", DEE, any),
        ("with the channel", EVE, "Turning log channel on."),
        ("with the channel", EVE, "[Page: Propbob any you do]"),
        (
            "an old recipient",
            GOD,
            "[Bug in read_player: ch->player.hpsystem==0]",
        ),
        ("an old recipient", DEE, "[Changing to make current]"),
        ("an old recipient", GOD, saved),
        ("an old recipient", ANN, "a CURSED item"),
        ("a parcel", ANN, "She smiles and vanishes."),
        ("a parcel", BOB, "The elf smiles and hands you"),
        (
            "a monster",
            GOD,
            "VNum 545): mkill called with no argument]",
        ),
        ("a monster", EVE, missing),
        ("a monster", EVE, vanished),
        ("a monster", GOD, word),
        ("a monster", GOD, "Mpstate: -37"),
        ("a monster", GOD, "Affected by:"),
        ("the bell", GOD, bell),
        ("the bell", EVE, bell),
        ("it rings again", DEE, bell),
        ("he looks for the ring", EVE, no_ring),
        ("he has none", EVE, no_ring),
        ("in a monster", DEE, "[Page: Propann any or you]"),
        ("in a monster", GOD, "PLAYER ERROR \n"),
        ("propcid answers", GOD, cid),
        (
            "find again",
            GOD,
            "All characters in the database have been updated",
        ),
        (
            "find again",
            GOD,
            "[Object (V) 32060 does not exist in database.]",
        ),
        ("find again", DEE, "[Propcid: Made relic from whole cloth!]"),
        (
            "propcid answers",
            GOD,
            "[Object (V) 32060 does not exist in database.]",
        ),
        (
            "propcid answers",
            GOD,
            "[Propcid: Made relic from whole cloth!]",
        ),
        ("propcid answers", DEE, cid),
        ("propcid answers", EVE, cid),
        ("propfay answers", DEE, fay),
        ("propcid loses the link", GOD, "[Closing link to: Propcid.]"),
        (
            "propcid answers",
            GOD,
            "[Propcid(127.0.0.1) has connected.]",
        ),
        ("propcid answers", GOD, "[Rent 0 for "),
        (
            "propcid answers",
            GOD,
            "[Propcid(127.0.0.1) has reconnected.]",
        ),
        (
            "propcid answers",
            GOD,
            "[(127.0.0.1) failed to CSOCKET  Propcid.]",
        ),
        ("propcid answers", GOD, "[Losing player: Propcid]"),
        (
            "propcid answers",
            GOD,
            "[Propcid closing non-playing socket.]",
        ),
        (
            "propcid answers",
            GOD,
            "[Propcid was CSOCKETED by (127.0.0.1).]",
        ),
        (
            "propcid answers",
            GOD,
            "[Propcid(127.0.0.1) has Reconnected.]",
        ),
        ("cid goes", GOD, "[Propcid: Made relic from whole cloth!]"),
        (
            "cid answers",
            GOD,
            "[Propcid: Made relic from whole cloth!]",
        ),
        ("cid answers", GOD, "[Losing player: Propcid]"),
        (
            "propcid answers",
            GOD,
            "[Too many attempts: Propcid (127.0.0.1)]",
        ),
        ("the notice waits", GOD, " affect 3 20 7 0"),
        ("the notice is gone", GOD, "Pulse Events: ("),
        ("propfay answers", FAY, "Last connected from"),
        ("propfay answers", FAY, "[Adding Propfay to "),
        (
            "propdee answers",
            DEE,
            "[Propdee(127.0.0.1) has reconnected.]",
        ),
    ];
    let reads_not = [
        ("of nothing yet", GOD, "[Page"),
        ("an old recipient", ANN, saved),
        ("an old recipient", ANN, "hpsystem"),
        ("an old recipient", BOB, saved),
        ("an old recipient", GOD, " SENDS "),
        ("a parcel", GOD, " SENDS "),
        ("a mortal asks", BOB, "log"),
        ("no such topic", ANN, no_help),
        ("no such topic", EVE, no_help),
        ("extra description answers", GOD, no_help),
        ("the notice is gone", GOD, " affect 3 20 7 0"),
        ("cid answers", CID, no_help),
        ("for any god", EVE, any),
        ("in a monster", GOD, "[Page"),
        ("the bell", ANN, bell),
        ("a monster", GOD, missing),
        ("a monster", DEE, vanished),
        ("it rings again", GOD, bell),
        ("it rings again", EVE, bell),
        ("he looks for the ring", DEE, no_ring),
        ("he has none", GOD, no_ring),
        ("he has none", ANN, no_ring),
        ("propfay answers", FAY, fay),
        ("propfay answers", GOD, fay),
        ("find again", ANN, "whole cloth"),
        ("propfay answers", EVE, fay),
        ("propfay answers", GOD, "[Propfay"),
    ];
    let told = tell_all(the_log, &not_yet);
    told.are_read_in(&reads, &reads_not);
    told.are_logged(&["The Hero Ring is missing!"]);
}

/// Whoever a god takes away has all that they had, and is in no body but their own. They read nothing of it,
/// as their connection is closed first.
#[test]
fn whoever_is_purged_leaves_the_same() {
    let not_yet = [];
    let told = tell_all(whoever_is_purged, &not_yet);
    for one in &told.tellings {
        assert!(
            one.drawn
                .contains(&("the last room too".to_owned(), (0, 49_999)))
        );
        let read = &one.read[&("once from a save".to_owned(), DEE.to_owned())];
        assert_eq!(
            read.contains("Affected by:\n\r INFRAVISION"),
            one.seed == SEEDS[0]
        );
    }
    let reads = [
        ("monsters and things", DEE, "The world is cleaner."),
        ("more like one", DEE, "There was "),
        ("fay is a drunk", FAY, "*H:"),
        ("dee hears fay", FAY, "started snooping you."),
        ("fay is a drunk that goes", FAY, "molecules"),
        ("fay is there", FAY, "H:"),
        // It stands there without her.
        ("fay goes out of a drunk", DEE, "happy drunk"),
        ("cid may not", CID, "I'm sorry, Dave."),
        ("eve may not", EVE, "I'm sorry, Dave."),
        ("eve may not", EVE, "Ok."),
        ("eve is a wolf", EVE, "You polymorph into"),
        ("the wolf goes", DEE, "Ok."),
        ("eve is there", EVE, "R:3110"),
        ("ann goes", DEE, "Ok."),
        ("bob at the menu", DEE, "Load who?"),
        ("bob at the menu", DEE, "No player by that name."),
        ("bob at the menu", DEE, "They're already playing."),
        ("bob at the menu", ANN, "a cold chill up your spine."),
        ("bob at the menu", DEE, "They're at the menu."),
        ("bob in the smoke", DEE, "out of the smoke steps"),
        ("bob without a link", DEE, "They're already playing."),
        ("they are back", ANN, "thing 0"),
        ("they are back", BOB, "thing 1"),
        // He got it when the last save was over.
        ("they are back", BOB, "danish"),
        ("a room fills", DEE, "Roomprogs2:"),
        ("a room fills", DEE, "The bell rings. Note 7"),
        ("the bell remembers", DEE, "The room remembers 7"),
        ("the bell remembers", DEE, "The bell rings. Note 7"),
        ("it is gone", DEE, "Has no roomprogams2 attached to it."),
        ("the bell returns", DEE, "[Starting roomprog read]"),
        ("the bell returns", DEE, "Roomprogs2:"),
        ("the bell returns", DEE, "The bell rings. Note 7"),
        ("the bell returns", DEE, "A program is still running."),
        ("the bell returns", DEE, "The first stroke."),
        ("the bell returns", DEE, "Brass 2"),
        ("silver", DEE, "Couldn't break apart arguments!"),
        ("silver", DEE, "[Reading mobprog2 file 'silver']"),
        ("silver", DEE, "[Expecting rhs, but got none! (BROKEN)]"),
        (
            "silver",
            DEE,
            "[Invalid syntax in evaluate (MISSING): \"no_constant_17 ()\"]",
        ),
        ("silver", DEE, "[error caused by \"no_constant_17\"]"),
        (
            "silver",
            DEE,
            "[Incompatible types in Variable Compare: TAG - 0,  - 1]",
        ),
        ("silver", DEE, "[Division by 0]"),
        ("silver", DEE, "[Mis-matched ()'s - function VOID]"),
        (
            "silver",
            DEE,
            "[Operators are only allowed with integer-type variables (, {1,0}, '-')]",
        ),
        ("silver", DEE, "[Wrong type in negation operator: 1 (BACK)]"),
        ("silver", DEE, "[Unknown operator in math (): ?]"),
        ("silver", DEE, "[Improper types in Variable Add]"),
        ("silver", DEE, "[ -->Including file 'strike.prg']"),
        ("silver", DEE, "Silver 3"),
        (
            "silver",
            DEE,
            "[Couldn't read mobprog2 file '../lib/progs/mobprogs/missing.prg']",
        ),
        ("silver", DEE, "Silver 4"),
        ("brass", DEE, "[Starting mobprog read]"),
        ("brass", DEE, "Brass 5"),
        ("brass", DEE, "The sword whispers."),
        ("steel", DEE, "[Reading objprog2 file 'steel']"),
        ("steel", DEE, "The sword sings."),
        ("steel", DEE, "[Reading zoneprog2 file 'quarter']"),
        ("steel", DEE, "[  ->Assigning to zone '"),
        ("a room goes", ANN, "fluid fountain"),
        ("a room goes", DEE, "A drunk tumbles into the Void."),
        ("a room goes", DEE, "The secretary tumbles into the Void."),
        ("many rooms go", DEE, "36227 - 49998 (13772)"),
        ("once from a save", DEE, "Hit p.:[-3/"),
        ("once from a save", DEE, "AC:[146/10]  Coins: [1234]"),
        ("once from a save", DEE, "Money in bank: 4321."),
        ("once from a save", DEE, "Hitroll: [5]  Damroll: [-3]"),
        (
            "once from a save",
            DEE,
            "Apply saving throws: [3] [1] [-2] [0] [7]",
        ),
        ("an old save", DEE, "out of the smoke steps Propida!"),
        ("an old save", DEE, "Hit p.:[21474836/"),
        ("hal sits and gets up", HAL, "You're sitting already."),
        ("hal sits and gets up", HAL, "You are in a pretty bad shape"),
        ("the old bank", DEE, "Special procedure : Exists"),
        ("the old bank", DEE, "Your balance is "),
        ("the workshop is there", DEE, "Willow Court"),
        ("dee went on", DEE, "You are floating in nothing!!!"),
        ("the workshop goes", DEE, "Ok."),
        ("the way back", DEE, "You are floating in nothing!!!"),
        ("a bard", DEE, "Mobile has been updated"),
        ("a bard", DEE, "Wa:45"),
        ("a bard", DEE, "Ba:80"),
        (
            "a new room with the same number",
            DEE,
            "Special procedure : No",
        ),
        (
            "a new room with the same number",
            DEE,
            "Sorry, but you cannot do that here!",
        ),
    ];
    told.are_read_in(
        &reads,
        &[
            ("it is gone", DEE, "The bell rings."),
            ("a room fills", DEE, "The room remembers 7"),
            ("the bell returns", DEE, "The room remembers 7"),
            ("silver", DEE, "[Starting mobprog read]"),
            ("silver", DEE, "[Expecting rhs, but got none! (SAFE)]"),
            ("brass", DEE, "The first stroke."),
            ("steel", DEE, "The sword whispers."),
            ("dee went on", DEE, "Willow Court"),
            ("the way back", DEE, "Willow Court"),
        ],
    );
}

#[test]
fn every_number_of_a_thing_is_changed_the_same() {
    let told = tell_all(fiddling, &NOT_YET_IN_GODS);
    let reads = [
        ("coins", GOD, "Value is is now 17"),
        ("they get the coins", GOD, "There was 250 coins."),
        ("sword", GOD, "room field disabled"),
        ("sword", DEE, "id field disabled"),
    ];
    told.are_read_in(&reads, &[]);
}

#[test]
fn a_ban_that_cannot_be_written_is_none() {
    let not_yet = [];
    let failure = "The list of bans cannot be written, so nothing has changed.";
    tell_all(banning, &not_yet).are_read_in(
        &[
            ("a god bans", GOD, failure),
            ("a god bans", GOD, "evil.example.org"),
        ],
        &[
            ("a god bans", GOD, "Site banned."),
            ("a god bans", GOD, "Site unbanned."),
        ],
    );
    conformance::inventory::behavior::shows_behaviors(
        "stories::a_ban_that_cannot_be_written_is_none",
        &[conformance::inventory::behavior::Observation::paired(
            "save",
            "banned sites",
            "stories::a_ban_that_cannot_be_written_is_none",
            "save:ban_list",
            "cmd:ban",
            "ban_write_failure_matched",
            "ban_write_failure_matched",
        )],
    );
}

/// What the lines of [`commands`] and [`gods`] mean somebody or something by, besides the players.
const NAMES: [&str; 25] = [
    "all",
    "bag",
    "board",
    "bread",
    "coins",
    "cup",
    "door",
    "dummy",
    "followers",
    "grimoire",
    "home",
    "jug",
    "key",
    "potion",
    "room",
    "scroll",
    "seal",
    "self",
    "skyneedle",
    "stat",
    "sword",
    "thing",
    "torch",
    "wand",
    "water",
];

#[derive(Clone, Copy)]
enum OtherName {
    The,
    More,
    Nobody,
    Oneself,
    Second,
    TooLarge,
}

/// Add a line just before the original, in one way on the first seed and
/// another on the second. Keep each pair in its own world. A command aimed
/// at oneself can change who is still there for the next command.
fn named_otherwise(name: &'static str, story: History, pair: [OtherName; 2]) -> History {
    use OtherName::*;
    let players: Vec<_> = story.players.iter().map(|one| one.name.clone()).collect();
    let is_name = |word: &str| {
        // `2.torch` is a torch.
        let word = word.rsplit('.').next().unwrap_or(word);
        NAMES.contains(&word) || players.iter().any(|name| name == word)
    };
    let other = pair[usize::from(story.seed != SEEDS[0])];
    let story = story.trying_names(name, |line| {
        let words = line.split(' ').enumerate();
        let mut words = words.peekable();
        let mut typed = Vec::new();
        while let Some((place, word)) = words.next() {
            if place == 0 || !is_name(word) {
                typed.push(word.to_owned());
                continue;
            }
            typed.push(match other {
                The => format!("the {word}"),
                More if words.peek().is_none() => format!("{word} more"),
                More => word.to_owned(),
                Nobody => "nobody".to_owned(),
                Oneself => "self".to_owned(),
                Second => format!("2.{}", word.rsplit('.').next().unwrap_or(word)),
                TooLarge => "2147483648".to_owned(),
            });
        }
        let changed = typed.join(" ");
        // Keep the god in the game to try the rest. The original lines still
        // run. A separate story ends with a god purging themselves.
        if matches!(changed.as_str(), "chomp self" | "deny self" | "purge self") {
            return None;
        }
        (changed != line).then_some(changed)
    });
    assert!(
        story.first_name_trial().is_some(),
        "{name} has no extra lines"
    );
    story
}

/// Each pair has its own world for both seeds. See [`named_otherwise`].
fn commands_try(name: &'static str, pair: [OtherName; 2]) {
    tell_all(
        |s| named_otherwise(name, commands(s), pair),
        &NOT_YET_IN_COMMANDS,
    );
}

#[test]
fn names_are_read_the_same() {
    commands_try("names", [OtherName::The, OtherName::More]);
}

#[test]
fn commands_find_nobody_or_oneself() {
    commands_try("other names", [OtherName::Nobody, OtherName::Oneself]);
}

#[test]
fn commands_count_names_the_same() {
    commands_try("counted names", [OtherName::Second, OtherName::TooLarge]);
}

fn gods_try(name: &'static str, pair: [OtherName; 2]) {
    let told = tell_all(|s| named_otherwise(name, gods(s), pair), &NOT_YET_IN_GODS);
    // Trying a name early on must leave both gods around to try the late ones.
    told.are_read_in(
        &[
            ("wizset", EVE, "Pft!"),
            ("they are no monsters", GOD, "Huh?!?"),
        ],
        &[],
    );
}

#[test]
fn gods_read_names_the_same() {
    gods_try("names-of-gods", [OtherName::The, OtherName::More]);
}

#[test]
fn gods_find_nobody_or_themselves() {
    gods_try("who for gods", [OtherName::Nobody, OtherName::Oneself]);
}

#[test]
fn gods_count_names_the_same() {
    gods_try(
        "counted names for gods",
        [OtherName::Second, OtherName::TooLarge],
    );
}

/// What has an entry in [`OF_GODS`].
fn of_gods() -> Vec<Called> {
    let all = OF_GODS
        .iter()
        .map(|(name, _)| Command::find(name.as_bytes()));
    all.map(|it| Called::Command(it.expect("a command").handler()))
        .collect()
}

/// The statue in Fountain Square quotes the same price as it
/// takes. Whoever has thirty practices can still buy one.
fn at_the_statue(seed: u64) -> History {
    let [mut ann, mut bob, mut cid, god] = people([3005; 4]);
    (ann.points.exp, ann.practices) = (1_000_000, 30);
    (bob.points.exp, bob.practices) = (2_000_000, 30);
    (cid.points.exp, cid.practices) = (999_999, 2);
    with(
        History::new("one practice", seed, empty_world),
        [ann, bob, cid, god],
    )
    .log_in(ANN)
    .log_in(BOB)
    .log_in(CID)
    .log_in(GOD)
    .step("the statue", &[(GOD, "load m 699")], 3)
    .step("the price", &[(ANN, "list lessons"), (GOD, "list")], 4)
    .step(
        "only practices",
        &[
            (ANN, "buy"),
            (BOB, "buy practices now"),
            (CID, "buy a practice"),
        ],
        4,
    )
    .step(
        "one more after thirty",
        &[
            (ANN, "buy   Pr"),
            (BOB, "buy practices"),
            (CID, "buy practice"),
        ],
        4,
    )
    .step("no more", &[(ANN, "buy practices"), (BOB, "buy p")], 4)
    .step(
        "they keep it",
        &[(ANN, "save"), (BOB, "save"), (CID, "save")],
        4,
    )
    .step(
        "a secretary",
        &[(GOD, "load m 3142"), (GOD, "switch secretary")],
        5,
    )
    .step("in another body", &[(GOD, "buy practices")], 3)
    .step("back", &[(GOD, "return")], 3)
    .stop()
}

#[test]
fn pupils_learn_the_same() {
    let [told, practices] = Witnesses::Pupils.tell([pupils, at_the_statue]);
    practices.are_read_in(
        &[
            ("the price", GOD, "You are a god, I cannot help you."),
            ("only practices", ANN, "I can only sell practices."),
            ("only practices", BOB, "I can only sell practices."),
            ("only practices", CID, "I can only sell practices."),
            (
                "one more after thirty",
                ANN,
                "You now have an extra practice.",
            ),
            (
                "one more after thirty",
                BOB,
                "You now have an extra practice.",
            ),
            (
                "one more after thirty",
                CID,
                "You cannot afford my services.",
            ),
            ("no more", ANN, "You cannot afford my services."),
            ("no more", BOB, "You already have quite a few practices."),
            (
                "in another body",
                GOD,
                "Try returning to your original form first.",
            ),
            ("the price", ANN, "1 million experience points"),
        ],
        &[],
    );
    told.are_read_in(
        &[
            ("still a beginner", ANN, "You raise a level"),
            ("grown up", ANN, "You raise a level"),
            ("too little", ANN, "You haven't got enough experience!"),
            ("too little", DEE, "you have advanced to far"),
            ("nothing to learn", BOB, "already learned in this area"),
            ("nothing to learn", BOB, "too diversified"),
            ("nothing to learn", BOB, "I don't know of that skill"),
            ("nothing to learn", BOB, "You don't know of that skill"),
            ("nothing to learn", BOB, "You practice a while..."),
            ("until nothing is left", EVE, "You are now learned"),
            ("until nothing is left", EVE, "to be able to practice now"),
            ("too far for this one", HAL, "I cannot train you."),
            ("too far for this one", HAL, "I don't know of that skill"),
            ("too far for this one", CID, "You haven't got"),
            (
                "a shape learns nothing",
                CID,
                "return to your original form",
            ),
            ("a shape learns nothing", CID, "I don't teach monsters."),
            ("another shape", CID, "You polymorph into"),
            ("songs", FAY, "the following songs"),
            ("no pupils", FAY, "Which class?"),
            ("no pupils", FAY, "You do not have that class."),
        ],
        &[("too little", ANN, "You raise a level")],
    );
}

/// The second comb they carry, another offer with the book gone, and what they save.
fn visiting_mallune(seed: u64) -> History {
    let objects = [
        (18504, "comb"),
        (18507, "mirror"),
        (18522, "book"),
        (18504, "comb"),
        (18507, "mirror"),
        (3020, "blade"),
    ];
    let things = objects
        .into_iter()
        .enumerate()
        .map(|(i, (vnum, name))| Object {
            vnum,
            name: name.as_bytes().to_vec(),
            short: format!("a {name} {i}").into_bytes(),
            ..item(i as i16 + 1, -1)
        });
    let visitor = Save {
        trust: 9,
        god_info: [1, -1],
        log_flags: 0,
        objects: things.collect(),
        ..in_room(GUARDS, GOD)
    };
    History::new("mallune", seed, |label| {
        world_with(label, &["M 0 18652 1 3110"])
    })
    .player(GOD, visitor, false)
    .log_in(GOD)
    .step("nothing to give", &[(GOD, "give stone avatar")], 2)
    .step("a blade", &[(GOD, "give blade avatar")], 2)
    .step("a mantle", &[(GOD, "give 2.comb propgod")], 2)
    .step("no second book", &[(GOD, "give comb avatar")], 2)
    .step("kept", &[(GOD, "inventory"), (GOD, "save")], 4)
    .stop()
}

/// A Nazgul comes in from the next room to collect the One Ring.
/// It cannot wander back. Ann sees what becomes of it.
fn the_one_ring(seed: u64) -> History {
    let area = |label: &str| {
        let world = world_with(label, &["M 0 2 1 3110", "O 0 1105 1 3111"]);
        edit(&world, "tinyworld.obj", 3206, |_| {
            let gem = |color| {
                format!(
                    "#3206\n{color}gem~\na {color} gem~\nA {color} gem.~\n~\n\
                     11 0 16385\n0 0 0 0\n1 1 0\n0 0 0\n"
                )
            };
            gem("red") + &gem("blue")
        });
        edit(&world, "tinyworld.wld", GUARDS, |room| {
            with_ways(room, "012345", &[('1', ROAD)])
        });
        edit(&world, "tinyworld.wld", ROAD, |room| {
            with_ways(room, "012345", &[])
        });
        world
    };
    let mut ann = in_room(ROAD, ANN);
    // Her key puts an item in each log of belongings, as required by KNOWN.
    // The old keepsake retains a number in her save but has no
    // kind now. It cannot hide the ring on the floor from Get.
    let old = Object {
        vnum: 32767,
        name: b"redgem".to_vec(),
        short: b"an old keepsake".to_vec(),
        ..item(1, -1)
    };
    ann.objects = vec![key(), old];
    let [_, _, _, mut god] = people([ROAD; 4]);
    god.objects = vec![key()];
    History::new("one-ring", seed, area)
        .player(ANN, ann, false)
        .log_in(ANN)
        .step("Ann waits for the wraith", &[(ANN, "look")], 990)
        .step("what is left", &[(ANN, "look")], 2)
        .player(GOD, god, false)
        .log_in(GOD)
        .step(
            "two gems",
            &[(GOD, "load o full redgem"), (GOD, "load o full bluegem")],
            4,
        )
        .step(
            "the other gem",
            &[
                (GOD, "hold bluegem"),
                (GOD, "use bluegem"),
                (GOD, "remove bluegem"),
            ],
            5,
        )
        .step(
            "the hero's ring",
            &[
                (GOD, "hold redgem"),
                (GOD, "use redgem"),
                (GOD, "remove redgem"),
            ],
            5,
        )
        .step(
            "two on the ground",
            &[(GOD, "drop bluegem"), (GOD, "drop redgem")],
            4,
        )
        .step("no power", &[(ANN, "get bluegem")], 2)
        .step("gone", &[(ANN, "get redgem")], 2)
        .step("in her hand", &[(ANN, "inventory")], 2)
        .stop()
}

/// Every procedure that takes a command must be called in its own group of stories. A call
/// that happens to be made in some other story does not count.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Witnesses {
    Gifts,
    Pupils,
    Trade,
    Magic,
    Visitors,
}

impl Witnesses {
    fn for_procedure(which: Procedure) -> Self {
        use Procedure::*;
        match which {
            DungeonMaster | Lattimore => Self::Gifts,
            GuildMaster | PracticeMaster => Self::Pupils,
            Avatar | Altar | Bank | Board | Chests | Copier | Dump | Emperor | Fountain
            | Forger | GuildBank | HeroRing | Keeper | Morgue | Pawnshop | Receptionist
            | Renamer | Storeroom => Self::Trade,
            Berry | Blocker | Gateway | Lamp | PetShop | Prayers | Tormentor => Self::Magic,
            Mayor | Mender | PalmReader | Still => Self::Visitors,
        }
    }

    fn tell<const N: usize>(self, stories: [Story; N]) -> [Told; N] {
        let not_yet: &[&str] = &[];
        let told = tell_each(stories.map(|story| (story, not_yet)));
        let mut seen = Seen::default();
        for story in &told {
            seen.called.extend(story.seen.called.iter().cloned());
        }
        let here = Procedure::ALL
            .iter()
            .copied()
            .filter(|&which| Self::for_procedure(which) == self)
            .map(Called::Procedure);
        let never = never_done(&seen, here);
        assert!(
            never.is_empty(),
            "No story in this group compares these procedures with C++: {never:?}"
        );
        told
    }
}

#[test]
fn procedures_do_the_same() {
    let [told, visit] = Witnesses::Trade.tell([trade, visiting_mallune]);
    paired([&told, &visit]).shows_paired_commands("stories::procedures_do_the_same");
    for telling in &told.tellings {
        let chests = &telling.read[&("the chests".to_owned(), ANN.to_owned())];
        assert_eq!(chests.matches("Now now, that would be greedy!").count(), 2);
        let sale = &telling.read[&("the pawnshop".to_owned(), ANN.to_owned())];
        let paid = sale.split_once("Slick Willy gives you ").expect("a sale").1;
        let coins: u32 = paid
            .split_once(" coins!")
            .expect("payment")
            .0
            .parse()
            .unwrap();
        assert!(coins > 0);
        let report = &telling.read[&("after the sale".to_owned(), GOD.to_owned())];
        let total = report
            .split_once("Amount of gold earned at the Pawn Shop: ")
            .expect("accounts")
            .1;
        assert_eq!(
            total
                .split_whitespace()
                .next()
                .unwrap()
                .parse::<u32>()
                .unwrap(),
            coins
        );
    }
    let missing = "Couldn't open storeroom file strms/363.storeroom";
    for telling in &told.tellings {
        // Two at first use, then one per transfer attempt, including the last refusal.
        assert_eq!(telling.log.matches(missing).count(), 6);
        let line = &telling.read[&("on the floor".to_owned(), GOD.to_owned())];
        assert!(
            line.split_once("a glass bead")
                .is_some_and(|(_, rest)| rest.contains("a copper token"))
        );
    }
    told.are_read_in(
        &[
            (
                "the keep",
                GOD,
                "Your clan keep is storing the following items:",
            ),
            ("the keep", GOD, missing),
            ("the bank", ANN, "The board is empty!"),
            ("ann writes on the board", ANN, "Write your message."),
            ("nobody else has a pen", BOB, "someone has stolen the pen"),
            ("bob writes", BOB, "look out, it rains."),
            ("what is there", ANN, "of the rain"),
            ("what is there", ANN, "look up"),
            ("blue in front", GOD, "This is a bulletin board."),
            (
                "red in front",
                GOD,
                "you can't understand anything on the board.",
            ),
            (
                "the bank of the guilds",
                ANN,
                "It looks like a drink container.",
            ),
            ("deposit", GOD, "use withdraw or deposit instead"),
            ("deposit", GOD, "You drop a copper token."),
            ("deposit", GOD, "You drop a glass bead."),
            ("withdraw", GOD, "You get a copper token."),
            ("left behind", GOD, "a glass bead"),
            ("the fountain", ANN, "is filled."),
            ("the fountain", ANN, "You drink from the fountain."),
            ("the bank", ANN, "You don't have enough for that!"),
            ("the bank", ANN, "Thank you."),
            ("the bank of the guilds", DEE, "Get a guild."),
            ("the bank of the guilds", DEE, "You must specify a guild."),
            ("the bank of the guilds", DEE, "Get a guild!"),
            ("propeve", "propeve", "350 alignment change."),
            ("propfay", "propfay", "5 million coins per field."),
            ("propgil", "propgil", "Dropping an ivory broach"),
            ("propkim", "propkim", "You wanted to buy something?"),
        ],
        &[
            ("left behind", GOD, "a copper token"),
            ("the bank", ANN, "It looks like a drink container."),
        ],
    );
    visit.are_read_in(
        &[
            ("nothing to give", GOD, "You do not have that item."),
            ("a blade", GOD, "I don't want that, you keep it."),
            ("a mantle", GOD, "mirror 4 is removed swiftly"),
            ("a mantle", GOD, "as a thank you for your services"),
            // The last comb loaded was first in hand. The second one stays.
            ("kept", GOD, "comb 0"),
            ("kept", GOD, "mirror 1"),
            (
                "no second book",
                GOD,
                "You do not have everything that I asked for.",
            ),
        ],
        &[("no second book", GOD, "as a thank you for your services")],
    );
    // The bank sends them now and then, and 80 times in a telling somebody is wanted there.
    told.are_logged(&[
        "Launching bounty hunter 12010",
        "Problem loading bounty hunter: 10760",
    ]);
    let is_over = "The room suddenly returns back to it's original form.";
    told.are_read_in(
        &[
            ("the hero of the land", IVY, "bestows upon you the Hero's"),
            ("the hero of the land", IVY, "Have you seen such a one?"),
            ("the hero of the land", IVY, "a rush of power"),
            ("the hero of the land", IVY, "nothing happens"),
            ("the hero of the land", IVY, "disintegrates"),
            (
                "the wraith takes the ring",
                IVY,
                "Someone materializes in the room.",
            ),
            (
                "the wraith takes the ring",
                IVY,
                "Someone gets the Hero's ring.",
            ),
            (
                "the wraith takes the ring",
                IVY,
                "Someone grimaces happily.",
            ),
            ("the druids make a forest", IDA, "You now will convert"),
            ("the druids make a forest", JAN, "You now will convert"),
            ("there is a forest", HAL, "outdoor area is forest"),
            ("the druids go", HAL, is_over),
            ("the druids go", JAN, is_over),
            ("the forest is gone", HAL, "indoor area is inside"),
            (
                "the druids go",
                IDA,
                "Through this portal lies the real world.",
            ),
            (
                "the druids go",
                JAN,
                "Through this portal lies the real world.",
            ),
            ("after renting", IDA, "Bank of Sanctuary"),
            ("after renting", JAN, "Tower Inn and Reception"),
        ],
        &[
            ("the forest is gone", HAL, is_over),
            ("after renting", IDA, "Tower Inn and Reception"),
            ("after renting", JAN, "Bank of Sanctuary"),
        ],
    );
    use conformance::inventory::behavior::{Observation, shows_behaviors};
    const TEST: &str = "stories::procedures_do_the_same";
    let obs = |kind, name, reg, trig, step: &str, who: &str, marker: &str| {
        let count: usize = told
            .tellings
            .iter()
            .map(|t| {
                t.read[&(step.to_owned(), who.to_owned())]
                    .matches(marker)
                    .count()
            })
            .sum();
        assert!(
            count > 0,
            "{kind} {name}: missing {marker:?} in {step}/{who}"
        );
        let result = format!("tellings={};matches={count}", told.tellings.len());
        Observation::paired(kind, name, TEST, reg, trig, result.clone(), result)
    };
    shows_behaviors(
        TEST,
        &[
            obs(
                "room special",
                "Donation",
                "room Donation",
                "cmd:get",
                "the chests",
                ANN,
                "Now now, that would be greedy!",
            ),
            obs(
                "room special",
                "Fountain",
                "room Fountain",
                "cmd:drink",
                "the fountain",
                ANN,
                "You drink from the fountain.",
            ),
            obs(
                "room special",
                "bank",
                "room bank",
                "cmd:deposit",
                "the bank",
                ANN,
                "Thank you.",
            ),
            obs(
                "room special",
                "clan_altar",
                "room clan_altar",
                "cmd:donate",
                "propeve",
                "propeve",
                "350 alignment change.",
            ),
            obs(
                "room special",
                "clan_donation_shop",
                "room clan_donation_shop",
                "cmd:buy",
                "propkim",
                "propkim",
                "You wanted to buy something?",
            ),
            obs(
                "room special",
                "clan_forger",
                "room clan_forger",
                "cmd:forge",
                "propgil",
                "propgil",
                "Dropping an ivory broach",
            ),
            obs(
                "room special",
                "clan_restring_shop",
                "room clan_restring_shop",
                "cmd:restring",
                "propfay",
                "propfay",
                "5 million coins per field.",
            ),
            obs(
                "room special",
                "dump",
                "room dump",
                "cmd:drop",
                "deposit",
                GOD,
                "You drop a copper token.",
            ),
            obs(
                "room special",
                "guild_bank",
                "room guild_bank",
                "cmd:guild_bank",
                "the bank of the guilds",
                DEE,
                "Get a guild.",
            ),
            obs(
                "room special",
                "pawnshop",
                "room pawnshop",
                "cmd:sell",
                "the pawnshop",
                ANN,
                "Slick Willy gives you ",
            ),
            obs(
                "room special",
                "storeroom",
                "room storeroom",
                "cmd:list",
                "the keep",
                GOD,
                "Your clan keep is storing the following items:",
            ),
            obs(
                "object special",
                "board",
                "object board",
                "cmd:write",
                "ann writes on the board",
                ANN,
                "Write your message.",
            ),
            obs(
                "object special",
                "obj_hero_ring",
                "object obj_hero_ring",
                "cmd:wear",
                "the hero of the land",
                IVY,
                "a rush of power",
            ),
            Observation::paired(
                "client",
                "GMCP Room.Info",
                TEST,
                "gmcp:Room.Info",
                "move",
                "paired_gmcp_matched",
                "paired_gmcp_matched",
            ),
            Observation::paired(
                "client",
                "GMCP Char.Vitals",
                TEST,
                "gmcp:Char.Vitals",
                "vitals",
                "paired_gmcp_matched",
                "paired_gmcp_matched",
            ),
            Observation::paired(
                "client",
                "GMCP Char.Name",
                TEST,
                "gmcp:Char.Name",
                "login",
                "paired_gmcp_matched",
                "paired_gmcp_matched",
            ),
        ],
    );
}

#[test]
fn gateways_pets_and_wishes_do_the_same() {
    let [gateways, bought, wished] = Witnesses::Magic.tell([ways_to_other_rooms, pets, wishes]);
    paired([&gateways, &bought, &wished])
        .shows_paired_commands("stories::gateways_pets_and_wishes_do_the_same");
    assert!(
        gateways.tellings.iter().any(|one| {
            let there = &one.read[&("still here".to_owned(), GOD.to_owned())];
            let alone = &one.read[&("the far end is alone".to_owned(), DEE.to_owned())];
            there.matches("You feel a violent lurch").count() == 2
                && alone.matches("An unseen force keeps you out").count() == 2
                && alone.contains("The gateway flares suddenly")
        }),
        "no lasting pair was crossed both ways before one end was removed"
    );
    // These three items all answer through one Rust procedure. Each one needs a view
    // and a crossing of its own, in addition to the bad destinations.
    gateways.are_read_in(
        &[
            (
                "not these",
                ANN,
                "This portal is experiencing technical difficulties.",
            ),
            ("mirror", BOB, "As you gaze into the mirror,"),
            ("mirror", ANN, "You step through the mirror."),
            ("pool", BOB, "As you gaze into the pool,"),
            ("pool", ANN, "You wade into the pool of stones."),
            ("portal", BOB, "As you gaze into the portal,"),
            ("portal", ANN, "You step through the portal."),
            ("on the street", EVE, "tosses you onto the street."),
            ("on the street", EVE, "You stand up"),
            ("on the street", HAL, "onto the street."),
            (
                "stones with no way out",
                HAL,
                "illegal room 30006 for stones target.",
            ),
            (
                "stones with no way out",
                HAL,
                "This stone pool is experiencing technical difficulties.",
            ),
            (
                "the colors have no way out",
                HAL,
                "illegal room in color pools at index 4, room ",
            ),
            (
                "the colors have no way out",
                HAL,
                "This color pool is experiencing technical difficulties.",
            ),
            ("a berry", CID, "My, that berry had an unusual taste!"),
            (
                "a berry without the plane",
                HAL,
                "My, that berry had an unusual taste!",
            ),
            (
                "a berry without the plane",
                HAL,
                "You are floating in nothing!!!",
            ),
            ("after the berry", HAL, "You are floating in nothing!!!"),
        ],
        &[],
    );
    gateways.are_read_in(
        &[
            (
                "only one end",
                GOD,
                "An unseen force keeps you out of the gateway.",
            ),
            ("only one end", GOD, "The gateway flares suddenly"),
        ],
        &[("only one end", GOD, "You are floating in nothing")],
    );
    gateways.are_read_in(
        &[
            (
                "a god cannot be seen",
                FAY,
                "Your mind is not strong enough.",
            ),
            (
                "they stayed where they were",
                FAY,
                "Cityguard Head Quarters",
            ),
            ("they stayed where they were", DEE, "Park Cafe"),
        ],
        &[("a window", DEE, "Propfay has arrived")],
    );
    assert!(
        gateways.tellings.iter().any(|one| {
            one.read[&("a window".to_owned(), FAY.to_owned())].contains("Park Cafe")
        })
    );
    gateways.are_logged(&[
        "illegal room 99 for portal target.",
        "illegal room 30006 for stones target.",
        "illegal room in color pools at index 4, room ",
    ]);
    bought.are_read(&[
        " - a beagle",
        " - a mercenary",
        "There is no such pet!",
        "There is no room for that name on the sign.",
        "You don't have enough gold!",
        "May you enjoy your pet.",
        "bought a rottweiler as a pet.",
        "'My Name is Rex'",
        "SPCA rules",
    ]);
    wished.are_read_in(
        &[
            ("a monster speaks", ANN, "once before"),
            ("two beads", GOD, "red bead slowly fades into existence."),
            ("two beads", GOD, "blue bead slowly fades into existence."),
            ("who speaks now", ANN, "still here"),
        ],
        &[("who speaks now", ANN, "once after")],
    );
    bought.are_read_in(
        &[
            ("an orc", HAL, "You polymorph into"),
            ("two cubs", GOD, "A red cub."),
            ("two cubs", GOD, "A blue cub."),
            ("the cubs leave", ANN, "red cub leaves east."),
            ("the cubs leave", ANN, "blue cub leaves east."),
            ("no orc for sale", BOB, "There is no such pet!"),
        ],
        &[("no orc for sale", BOB, " - an orc")],
    );
    // Ann prays twice. The same loaf has two labels for her and none for Bob.
    for telling in &wished.tellings {
        let ann = &telling.read[&("prayers".to_owned(), ANN.to_owned())];
        let bob = &telling.read[&("prayers".to_owned(), BOB.to_owned())];
        let light = "You notice a faint light in Odin's eye.";
        let gift = "loaf of bread slowly fades into existence.";
        assert_eq!(ann.matches(light).count(), 2);
        assert!(!bob.contains(light));
        assert_eq!(ann.matches(gift).count(), 4);
        assert_eq!(bob.matches(gift).count(), 4);
        assert_eq!(ann.matches("gold and you are").count(), 2);
    }
    wished.are_read(&[
        "a prayer to Odin.",
        "You notice a faint light in Odin's eye.",
        "loaf of bread slowly fades into existence.",
        "This lamp messed up.",
        "The smoke becomes more dense, collating into a wolf.",
        "Your wish is my command, Master",
        "What is your bidding, my master?",
        "a wolf (charmed) is here, fighting Chryseis",
        "A wolf dissapates into a cloud of smoke, which is sucked into thing 1.",
        "polishes thing 1 to a bright shine.",
    ]);
    // Only the first wolf fought, and the room hears it come to its senses before it parts.
    for one in &wished.tellings {
        let read = &one.read[&("it goes back".to_owned(), ANN.to_owned())];
        let freed = "A wolf no longer follows you!";
        let (first, later) = read.split_once(freed).expect("the fighting wolf leaves");
        assert!(first.contains("A wolf comes to his senses."), "{read}");
        assert!(later.contains(freed), "{read}");
        assert!(!later.contains("comes to his senses."), "{read}");
    }
    wished.are_logged(&["Mobile (V) 32767 does not exist in database."]);
    use conformance::inventory::behavior::{Observation, shows_behaviors};
    const TEST: &str = "stories::gateways_pets_and_wishes_do_the_same";
    let read_in = |story: &Told, kind, name, reg, trig, step: &str, who: &str, marker: &str| {
        let count: usize = story
            .tellings
            .iter()
            .map(|t| {
                t.read[&(step.to_owned(), who.to_owned())]
                    .matches(marker)
                    .count()
            })
            .sum();
        assert!(count > 0, "{kind} {name}: missing {marker:?}");
        let result = format!("tellings={};matches={count}", story.tellings.len());
        Observation::paired(kind, name, TEST, reg, trig, result.clone(), result)
    };
    let read_any = |story: &Told, kind, name, reg, trig, marker: &str| {
        let count: usize = story.tellings.iter().filter(|t| t.is_read(marker)).count();
        assert!(count > 0, "{kind} {name}: missing {marker:?}");
        let result = format!("tellings={};matched_tellings={count}", story.tellings.len());
        Observation::paired(kind, name, TEST, reg, trig, result.clone(), result)
    };
    shows_behaviors(
        TEST,
        &[
            read_in(
                &gateways,
                "object special",
                "astral_berry",
                "object astral_berry",
                "cmd:eat",
                "a berry",
                CID,
                "My, that berry had an unusual taste!",
            ),
            read_any(
                &wished,
                "object special",
                "genie_lamp",
                "object genie_lamp",
                "cmd:rub",
                "Your wish is my command, Master",
            ),
            read_in(
                &gateways,
                "object special",
                "mirror",
                "object mirror",
                "cmd:enter",
                "mirror",
                ANN,
                "You step through the mirror.",
            ),
            read_in(
                &gateways,
                "object special",
                "portal",
                "object portal",
                "cmd:enter",
                "portal",
                ANN,
                "You step through the portal.",
            ),
            read_in(
                &gateways,
                "object special",
                "stones",
                "object stones",
                "cmd:enter",
                "pool",
                ANN,
                "You wade into the pool of stones.",
            ),
            read_any(
                &bought,
                "room special",
                "pet_shops",
                "room pet_shops",
                "cmd:buy",
                "May you enjoy your pet.",
            ),
            read_in(
                &wished,
                "room special",
                "pray_for_items",
                "room pray_for_items",
                "cmd:pray",
                "prayers",
                ANN,
                "You notice a faint light in Odin's eye.",
            ),
        ],
    );
}

#[test]
fn monsters_and_other_bodies_do_the_same() {
    let [bodies, monsters, wraith, office] = Witnesses::Visitors.tell([
        in_other_bodies,
        turns_of_monsters,
        the_one_ring,
        at_the_office,
    ]);
    paired([&bodies, &monsters, &wraith, &office])
        .shows_paired_commands("stories::monsters_and_other_bodies_do_the_same");
    office.are_read_in(
        &[
            ("before seven", GOD, "the office is open"),
            ("the mayor goes west", ANN, "awakens and groans loudly."),
            ("the mayor goes west", BOB, "Hello Honey!"),
            ("the mayor goes west", BOB, "smirks."),
        ],
        &[],
    );
    wraith.are_read(&["gets the Ring.", "grimaces happily."]);
    wraith.are_read_in(
        &[
            (
                "the other gem",
                GOD,
                "Use is normally only for wand's and staff's.",
            ),
            ("the hero's ring", GOD, "a rush of power"),
            ("no power", ANN, "You get a blue gem."),
            ("gone", ANN, "red gem disintegrates when you try"),
            ("in her hand", ANN, "a blue gem"),
            ("in her hand", ANN, "an old keepsake"),
        ],
        &[("in her hand", ANN, "a red gem")],
    );
    let fight = "the gardener fights";
    let spell = "Spell : 'faerie fire'";
    let glow = "You are briefly surrounded by a redish glow!";
    monsters.are_read_in(
        &[
            ("what is left", ANN, "This mobile has special powers"),
            (fight, BOB, "calls upon magical faeries for aid"),
            (fight, ANN, glow),
            (fight, BOB, "is briefly surrounded by a redish glow!"),
            ("who glows", ANN, spell),
        ],
        &[(fight, BOB, glow), ("who glows", BOB, spell)],
    );
    bodies.are_read_in(
        &[
            ("no store", GOD, "You are floating in nothing!!!"),
            (
                "another pool",
                CID,
                "Your flesh liquifies and melts into a formless pool!",
            ),
            ("the body waits", GOD, "Propcid"),
            (
                "solid again",
                CID,
                "You solidify and return to your original form.",
            ),
            ("the body has left", GOD, "You are floating in nothing!!!"),
        ],
        &[("the body has left", GOD, "Propcid")],
    );
    // The page checks six scores even if a skill fails. Require one
    // history in which Cid saw those scores inside both shapes.
    assert!(
        bodies.tellings.iter().any(|one| {
            let cid = |step: &str| &one.read[&(step.to_owned(), CID.to_owned())];
            cid("melt").contains(MELT[0])
                && cid("in a pool").contains("You have:")
                && cid("cocoon").contains(COCOON[0])
                && cid("in a cocoon").contains("You have:")
                && cid("in a cocoon").contains("You regenerate...")
                && cid("out again").contains("You come out of your regenerative cocoon.")
        }),
        "no scored pool and healing cocoon on the same connection"
    );
    for one in &bodies.tellings {
        let messages = &one.panels[CID];
        let names: Vec<_> = messages
            .iter()
            .filter(|message| message.starts_with("Char.Name "))
            .map(String::as_str)
            .collect();
        assert_eq!(names, [r#"Char.Name {"name":"Propcid"}"#]);
        assert!(
            messages
                .iter()
                .filter(|m| m.starts_with("Char.Vitals "))
                .count()
                > 1
        );
    }
    let change = "melts into a formless pool!";
    let follower = "now follows";
    bodies.are_read_in(
        &[("melt", CID, change), ("melt", BOB, follower)],
        &[("melt", CID, follower)],
    );
    for telling in &bodies.tellings {
        let witness = &telling.read[&("melt".to_owned(), BOB.to_owned())];
        let (before, _) = witness.split_once(follower).expect("the newcomer");
        assert!(before.contains(change), "{witness}");
        assert!(telling.drawn.contains(&("melt".to_owned(), (0, 4))));
        assert!(
            telling
                .drawn
                .contains(&("melt".to_owned(), (7_200, 28_800)))
        );
        let floor = &telling.read[&("in a pool".to_owned(), BOB.to_owned())];
        let (_, after_coins) = floor
            .split_once("A pile of gold coins.")
            .expect("the coins");
        let (_, after_token) = after_coins
            .split_once("A copper token lies here.")
            .expect("the token");
        assert!(after_token.contains("A thing lies here."), "{floor}");
    }
    let too_little = "You do not have the money to pay me.";
    bodies.are_read_in(
        &[
            ("one coin short", ANN, too_little),
            ("the readings", BOB, "STR: 9, WIS: 11, DEX: 12"),
            ("the readings", BOB, "INT: 10, DEX:  12, CON: 13 "),
            ("the readings", BOB, "CON: 13, INT: 10 , WIS: 11 "),
            ("all spent", BOB, too_little),
        ],
        &[
            ("the readings", BOB, too_little),
            ("one coin short", GOD, too_little),
            ("the readings", CID, "DEX:"),
        ],
    );
    bodies.are_read_in(
        &[
            ("repair", GOD, " 10 coins."),
            ("repair", GOD, "All fixed."),
            ("repair", BOB, "All fixed."),
            ("as new", GOD, "Your armor looks fine to me."),
        ],
        &[("as new", BOB, "All fixed.")],
    );
}
