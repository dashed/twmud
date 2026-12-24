//! The commands of speech and of channels, in the land of [`telling`](crate::telling) on the side of
//! `game`: what they need besides it, and what they leave behind.

use game::channels::{self, Blocked, Channel, Listening};
use game::commands::{CommandNumber, Handler};
use game::speech::{self, Aside, Speaking, Tone};
use game::world::live::{CharacterId, ItemId};
use game::world::text::Text;
use serde_json::Value;

use crate::land;
use crate::telling::{self, Event, Scene};

/// Who listens to what, and writes on what.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Voices {
    pub has_quests: bool,
    pub people: Vec<Listens>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Listens {
    /// `COM_*` in channels.h.
    pub blocks: i64,
    pub mana: i64,
    /// The item on which they write.
    pub paper: Option<usize>,
}

impl Voices {
    pub(crate) fn read(line: &str) -> Voices {
        let voices: Value = serde_json::from_str(line).expect("voices");
        let listens = |one: &Value| {
            let number = |n: usize| one[n].as_i64().unwrap();
            Listens {
                blocks: number(0),
                mana: number(1),
                paper: usize::try_from(number(2)).ok(),
            }
        };
        Voices {
            has_quests: voices[0].as_bool().unwrap(),
            people: voices[1].as_array().unwrap().iter().map(listens).collect(),
        }
    }
}

/// What the world of `game` does not have of those who speak.
pub(crate) struct Ours {
    blocked: Vec<Blocked>,
    papers: Vec<Option<ItemId>>,
    has_quests: bool,
}

impl Ours {
    pub(crate) fn new(scene: &Scene) -> Ours {
        let listeners = scene.listeners.iter();
        let mut blocked: Vec<_> = listeners
            .map(|one| Blocked::from_bits(one.blocks))
            .collect();
        blocked.resize(scene.land.characters.len(), Blocked::default());
        Ours {
            papers: vec![None; blocked.len()],
            blocked,
            has_quests: scene.has_quests,
        }
    }

    pub(crate) fn voices(&self, land: &land::Ours) -> Voices {
        let listens = |(who, id): (usize, &CharacterId)| {
            let is = land.world.character(*id).expect("they are there");
            Listens {
                blocks: self.blocked[who].bits().into(),
                mana: is.energy().mana().into(),
                paper: self.papers[who].map(|paper| land.item_number(paper)),
            }
        };
        Voices {
            has_quests: self.has_quests,
            people: land.characters.iter().enumerate().map(listens).collect(),
        }
    }
}

/// Somebody types one of these commands. False if it is another one.
pub(crate) fn obey(
    ours: &mut telling::Ours,
    who: CharacterId,
    handler: Handler,
    number: CommandNumber,
    argument: &[u8],
) -> bool {
    match handler {
        Handler::Say => speech::say(ours, who, argument, Tone::Plain),
        Handler::Rpsay => speech::say(ours, who, argument, Tone::InCharacter),
        Handler::Whisper => speech::aside(ours, who, argument, Aside::Whisper),
        Handler::Ask => speech::aside(ours, who, argument, Aside::Ask),
        Handler::Write => speech::write(ours, who, argument),
        Handler::Comm => {
            let channel = Channel::of(number).expect("a channel for each of these commands");
            channels::speak(ours, who, channel, argument);
        }
        Handler::Channels => channels::channels(ours, who),
        Handler::Deafen => channels::deafen(ours, who),
        Handler::Qcontrol => channels::control_quests(ours, who, argument),
        _ => return false,
    }
    true
}

impl Speaking for telling::Ours<'_> {
    fn overhear(&mut self, speaker: CharacterId, words: &[u8]) {
        let speaker = self.land.number(speaker);
        self.events.push(Event::Said(speaker, words.into()));
    }

    fn write_on(&mut self, who: CharacterId, paper: ItemId) {
        let who = self.land.number(who);
        self.voices.papers[who] = Some(paper);
    }
}

impl Listening for telling::Ours<'_> {
    fn blocked(&self, who: CharacterId) -> Blocked {
        self.voices.blocked[self.land.number(who)]
    }

    fn block(&mut self, who: CharacterId, blocked: Blocked) {
        let who = self.land.number(who);
        self.voices.blocked[who] = blocked;
    }

    fn title(&self, who: CharacterId) -> Text {
        self.land.about(who).title.clone()
    }

    fn guild(&self, who: CharacterId) -> Option<i32> {
        let listener = self.scene.listeners.get(self.land.number(who));
        let guild = listener.map(|one| one.guild);
        guild.filter(|guild| (1..=25).contains(guild))
    }

    fn has_quests(&self) -> bool {
        self.voices.has_quests
    }

    fn set_quests(&mut self, on: bool) {
        self.voices.has_quests = on;
    }
}
