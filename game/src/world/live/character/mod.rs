//! Monsters and players in the game.
//!
//! What a rule protects can change in one place only. Outside of `live/` nobody gets a
//! `&mut Character`, and nobody can put one in the place of another: whoever comes into the game is
//! a [`Newcomer`], and the [`World`] alone makes a character of that. Each part has its own module
//! in this folder, which alone can write the fields of the part:
//!
//! | Part | Module | What changes it |
//! |---|---|---|
//! | [`About`] | here | anybody, with [`World::about_mut`] |
//! | [`Traits`] | here | a zone and its hatreds, for the flags |
//! | What magic makes of a monster that it calls: its [`Build`] | `built` | the spells of company |
//! | [`Conditions`] | `conditions` | the hours, food and drink |
//! | [`Causes`] | `causes` | effects and flags that come and go |
//! | Whom they obey, and their [`Group`] | [`company`] | charms, and leaders who take others in |
//! | [`Feelings`] | `feelings` | whatever makes somebody hate or fear others |
//! | [`Energy`] | `energy` | mana and movement that are spent and come back |
//! | [`Life`] | `life`, and `reward` for who gets what for a kill | fights, and what kills |
//! | [`Monster`] | here | its name, with [`World::name_monster`] |
//! | What a player or a monster can do, and the classes of a monster | `knowing` | a special procedure, and what a fight teaches |
//! | [`Player`] | [`player`] | a save, and so far nothing else |
//! | Who told them something | here | whoever tells them something |
//! | Their idle timer | `idle` | the hour, `@set timer`, typing, reconnecting and receiving their things |
//! | What programs keep about them | `numbers` | `mpset` and taking a shape |
//! | [`Login`] | `login` | nothing: it comes from [`crate::session`] |
//!
//! What somebody owns is not here: [`money`](super::money) has all the gold there is.
//!
//! What the compiler does not stop: a file in this folder could put a whole part in the place of
//! another, and a file in `live/` a whole character.

use rules::abilities::Limit;
use rules::position::Position;

use self::chosen::Chosen;
use super::super::code::Coded;
use super::super::flags::MonsterFlags;
use super::super::number::{Direction, MonsterNumber};
use super::super::template::{KindRef, Sounds};
use super::super::text::Text;
use super::{CharacterId, Money, World};
use crate::calendar::UnixTime;
use crate::class::{Class, ClassSet, Classes};
use crate::effects::change::Flags;
use crate::save::record::Skills;

mod aliases;
mod built;
mod causes;
mod chosen;
pub mod company;
mod conditions;
mod energy;
mod feelings;
mod gate;
mod goes_along;
mod granted;
mod guild;
mod habits;
mod home;
mod hunt;
mod idle;
mod knowing;
pub(crate) mod lattimore;
pub(crate) mod lessons;
pub mod life;
mod login;
mod numbers;
pub mod player;
mod poofs;
mod raised;
mod reward;
mod search;
mod set;
mod start;

pub use aliases::Aliases;
pub use built::{Build, Strikes};
pub use causes::{Causes, EffectsMut, OwnFlags, Unbound};
pub use company::{CannotTakeIn, Charm, Group};
pub use conditions::{Condition, Conditions, Feels};
pub use energy::Energy;
pub use feelings::{Dislikes, Feeling, Feelings};
pub use granted::TooEarly;
pub(crate) use guild::GuildEntry;
pub use habits::Habits;
pub use hunt::{Hunt, Trace};
pub use knowing::CurrentSkills;
pub(crate) use life::MORGUE;
pub use life::{Buried, Death, Down, Life, Settled};
pub use login::Login;
pub(crate) use numbers::Note;
pub use player::Player;
pub use poofs::Poof;
pub use reward::Reward;
pub(crate) use search::Nudge;
pub use search::{Asked, Delivery, Search};
pub(crate) use set::Mark;
pub use start::Beginner;
pub(crate) use start::NO_ARMOR;

/// Somebody in the game.
///
/// Where they are is not here, nor whom they follow or ride and what they carry: that is between
/// things, and the [`World`] has it once. So it will be with who fights whom.
///
/// What others see and what counts in play is not here either, for whatever they wear changes it:
/// see [`World::flags_of`] and [`World::numbers_of`].
///
/// Each part has one owner, and only its file writes it. Nobody else can write one of them, put
/// somebody else in the place of who is there, or make somebody who did not come into the world:
///
/// ```compile_fail,E0616
/// use game::world::live::{Character, Energy};
/// fn refresh(who: &mut Character) {
///     who.energy = Energy::new(100, 100);
/// }
/// ```
/// ```compile_fail,E0594
/// use game::world::live::{Character, CharacterId, World};
/// fn swap(world: &mut World, who: CharacterId, other: Character) {
///     *world.character(who).unwrap() = other;
/// }
/// ```
/// ```compile_fail,E0624
/// use game::world::live::{Character, Newcomer};
/// fn conjure(newcomer: Newcomer) -> Character {
///     Character::new(todo!(), newcomer)
/// }
/// ```
///
/// A whole character cannot be cloned.
///
/// ```compile_fail,E0277
/// use game::world::live::Character;
/// fn twin(who: &Character) -> Character {
///     Clone::clone(who)
/// }
/// ```
#[derive(Debug)]
pub struct Character {
    who: Who,
    about: About,
    traits: Traits,
    conditions: Conditions,
    feelings: Feelings,
    causes: Causes,
    energy: Energy,
    life: Life,
    heard_from: Option<Text>,
    notes: numbers::Notes,
    hunt: hunt::Pursuit,
    duty: search::Duty,
    /// The way that a monster took when it wandered last.
    wandered: Option<Direction>,
    sees_unseen: i32,
    /// They can do nothing, because of a god: `freeze`. No save has it.
    frozen: bool,
    /// `specials.timer` belongs to this body, even without a connection.
    idle: idle::Hours,
}

/// All that somebody comes into the game with: a monster that was just made, or a player out of a
/// save.
#[derive(Clone, Debug)]
pub struct Newcomer {
    pub about: About,
    pub traits: Traits,
    pub conditions: Conditions,
    pub feelings: Feelings,
    pub causes: Causes,
    pub energy: Energy,
    pub life: Life,
    pub money: Money,
}

/// What anybody may write. The name is not here: see [`World::name_of`].
#[derive(Clone, Debug, PartialEq)]
pub struct About {
    pub short_description: Text,
    /// Absent on a player or while a new room line awaits its first word.
    pub long_description: Option<Text>,
    /// Opening the editor removes the old text. An explicit @ is present and empty.
    pub description: Option<Text>,
    pub sounds: Option<Sounds>,
}

impl About {
    /// What an editor, script or save reads even while the field is unwritten.
    pub fn description(&self) -> &[u8] {
        self.description
            .as_ref()
            .map(Text::as_bytes)
            .unwrap_or_default()
    }

    pub fn long_description(&self) -> &[u8] {
        self.long_description
            .as_ref()
            .map(Text::as_bytes)
            .unwrap_or_default()
    }
}

/// What somebody is, whatever happens to them. What changes it has a function of the [`World`] for
/// just that.
#[derive(Clone, Debug, PartialEq)]
pub struct Traits {
    pub flags: MonsterFlags,
    pub alignment: i32,
    pub race: i16,
    pub attacks: i16,
    pub default_position: Coded<Position>,
    /// Drawn for each: `tick`, below 200.
    pub beat: u8,
}

/// Which of these it is, with what the others do not have. It is so for good, but that a monster can
/// become the shape of a player.
#[derive(Debug, PartialEq)]
pub(super) enum Who {
    Player(Login, Box<Player>),
    Monster(Monster),
    /// [`World::take_shape`] makes these. Whose it is, only `live/bodies.rs` knows.
    Shape(Monster),
}

/// Time in the game and the start of the current session, independent of age.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayTime {
    pub since: UnixTime,
    /// Seconds in earlier sessions, in the signed field of the save.
    pub earlier: i32,
}

impl PlayTime {
    pub fn seconds(self, now: UnixTime) -> i64 {
        now.0
            .wrapping_sub(self.since.0)
            .wrapping_add(self.earlier.into())
    }
}

/// What only a monster has.
#[derive(Clone, Debug, PartialEq)]
pub struct Monster {
    pub(super) entry: KindRef<MonsterNumber>,
    /// The words that mean it.
    pub name: Text,
    plays: PlayTime,
    guild: player::GuildRank,
    town: i32,
    /// Its file says nothing of these two: see [`World::takes_up`] and [`World::is_given`].
    classes: ClassSet,
    /// Once the monster has had a lesson it keeps the space for
    /// skills, even if nothing it knows is left.
    skills: Option<Skills>,
    chosen: Chosen,
    gate: Option<gate::End>,
    /// What a god sees on the waiting body after the latest SwitchStuff.
    coins_in_store: super::money::Reading,
}

impl Monster {
    pub fn new(number: impl Into<KindRef<MonsterNumber>>, name: Text, now: UnixTime) -> Monster {
        Self::since(
            number.into(),
            name,
            PlayTime {
                since: now,
                earlier: 0,
            },
        )
    }

    fn since(entry: KindRef<MonsterNumber>, name: Text, plays: PlayTime) -> Monster {
        Monster {
            entry,
            name,
            plays,
            guild: player::GuildRank::default(),
            town: 0,
            classes: ClassSet::default(),
            skills: None,
            chosen: Chosen::default(),
            gate: None,
            coins_in_store: Default::default(),
        }
    }
}

/// What kind of body it is. The shape of a player is a monster here: see [`Character::is_player`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Player,
    Monster(MonsterNumber),
}

impl Character {
    /// What they own is for [`World::brings`].
    pub(super) fn new(who: Who, newcomer: Newcomer) -> (Character, Money) {
        let Newcomer {
            about,
            traits,
            conditions,
            feelings,
            causes,
            energy,
            life,
            money,
        } = newcomer;
        // Only a shape has it, and nobody comes as one: no file of monsters and no save can say so.
        let flags = traits.flags.without(MonsterFlags::POLYSELF);
        let traits = Traits { flags, ..traits };
        let character = Character {
            who,
            about,
            traits,
            conditions,
            feelings,
            causes,
            energy,
            life,
            heard_from: None,
            notes: numbers::Notes::default(),
            hunt: hunt::Pursuit::Idle(0),
            duty: search::Duty::Free,
            wandered: Some(Direction::North),
            sees_unseen: 0,
            frozen: false,
            idle: idle::Hours::default(),
        };
        (character, money)
    }

    /// Whoever was taken out of the world can come again, with this gold: what
    /// [`Left`](super::Left) has of theirs.
    pub fn with(self, money: Money) -> Newcomer {
        let Character {
            who: _,
            about,
            traits,
            conditions,
            feelings,
            causes,
            energy,
            life,
            heard_from: _,
            notes: _,
            // Whoever leaves the world is on nobody's trail.
            hunt: _,
            duty: _,
            wandered: _,
            // No save has these.
            sees_unseen: _,
            frozen: _,
            idle: _,
        } = self;
        Newcomer {
            about,
            traits,
            conditions,
            feelings,
            causes,
            energy,
            life,
            money,
        }
    }

    /// The flags that they have without any effect or item: those of their race, or of the record of
    /// a monster.
    pub fn own_flags(&self) -> Flags {
        self.causes.own_flags(self.traits.race)
    }

    /// What their abilities are cut to: see [`World::abilities_of`].
    pub(super) fn limit(&self) -> Limit {
        match &self.who {
            Who::Player(_, player) => player.limit(self.traits.race),
            Who::Monster(_) | Who::Shape(_) => Limit::GodOrMonster,
        }
    }

    pub fn kind(&self) -> Kind {
        self.monster_entry()
            .map_or(Kind::Player, |entry| Kind::Monster(entry.number()))
    }

    /// The precise kind of a monster or shape, even if its number is repeated.
    pub(crate) fn monster_entry(&self) -> Option<KindRef<MonsterNumber>> {
        match &self.who {
            Who::Player(..) => None,
            Who::Monster(one) | Who::Shape(one) => Some(one.entry),
        }
    }

    /// The name that a player logs in with, or the words that mean a monster: `player.name`.
    pub fn name(&self) -> &[u8] {
        match &self.who {
            Who::Player(login, _) => login.name().as_bytes(),
            Who::Monster(monster) | Who::Shape(monster) => monster.name.as_bytes(),
        }
    }

    /// Whose character it is. None for a monster, and for the shape of a player.
    pub fn login(&self) -> Option<&Login> {
        match &self.who {
            Who::Player(login, _) => Some(login),
            Who::Monster(_) | Who::Shape(_) => None,
        }
    }

    /// What else only a player has. None for a monster, and for the shape of a player: see
    /// [`World::player_of`].
    pub fn player(&self) -> Option<&Player> {
        match &self.who {
            Who::Player(_, player) => Some(player),
            Who::Monster(_) | Who::Shape(_) => None,
        }
    }

    /// Since when they play, in seconds, and for how many they did before that. A monster starts when
    /// it is made. A pool or cocoon takes its player's time along.
    pub fn plays(&self) -> PlayTime {
        match &self.who {
            Who::Player(_, player) => PlayTime {
                since: UnixTime(player.account.logon),
                earlier: player.account.played,
            },
            Who::Monster(is) | Who::Shape(is) => is.plays,
        }
    }

    /// The body of a player, also in the shape of a monster: `IS_PC`. A monster that a god has
    /// borrowed is a monster.
    pub fn is_player(&self) -> bool {
        self.player().is_some() || self.is_shape()
    }

    /// A god, or a monster that nobody can harm: `IS_IMMORTAL`. A god in another shape has the trust of
    /// the shape, which is none.
    pub fn is_immortal(&self) -> bool {
        match self.player() {
            Some(player) => player.is_god(),
            None => !self.is_shape() && self.traits().flags.has(MonsterFlags::IMMORTAL),
        }
    }

    /// The shape that a player has taken: `ACT_POLYSELF`.
    pub fn is_shape(&self) -> bool {
        matches!(self.who, Who::Shape(_))
    }

    /// A monster is the shape of the player with this name from now on, and both names mean it.
    pub(super) fn becomes_a_shape_of(
        &mut self,
        player: &[u8],
        classes: ClassSet,
        state: Option<i32>,
    ) {
        if let Who::Monster(Monster {
            entry,
            name,
            plays,
            town,
            ..
        }) = &self.who
        {
            let name = [name.as_bytes(), player].join(&b' ');
            let mut shape = Monster::since(*entry, Text::from(name), *plays);
            shape.classes = classes;
            shape.town = *town;
            self.who = Who::Shape(shape);
            self.traits.flags = self.traits.flags.with(MonsterFlags::POLYSELF);
            if let Some(state) = state {
                self.notes.write(Note::State(state));
            }
        }
    }

    /// Whether they are built like people: `IsHumanoid`. Whoever has the body of a player is.
    pub fn is_humanoid(&self) -> bool {
        // No reptiles, insects, birds, fish, frogs, beasts, plants, elementals (8 to 18), dragons (24),
        // spirits of heaven (27), gargoyles (35), halfbreeds (44) or rodents (46).
        self.player().is_some()
            || matches!(
                self.traits.race,
                0..=7 | 19..=23 | 25 | 26 | 28..=34 | 36..=43 | 45 | 47..=59
            )
    }

    /// `HasHands`
    pub fn has_hands(&self) -> bool {
        const PLANAR: i16 = 18;
        self.is_humanoid() || self.traits.race == PLANAR
    }

    pub fn about(&self) -> &About {
        &self.about
    }

    pub fn traits(&self) -> &Traits {
        &self.traits
    }

    /// Up to which trust they see gods who do not want to be seen, whatever trust they have themselves:
    /// `see_invis_level`.
    pub fn sees_unseen(&self) -> i32 {
        self.sees_unseen
    }

    pub fn conditions(&self) -> &Conditions {
        &self.conditions
    }

    pub fn feelings(&self) -> &Feelings {
        &self.feelings
    }

    pub fn causes(&self) -> &Causes {
        &self.causes
    }

    pub fn energy(&self) -> &Energy {
        &self.energy
    }

    pub fn life(&self) -> &Life {
        &self.life
    }

    /// The name of the player who told them something last since they came, for `reply`.
    pub fn heard_from(&self) -> Option<&Text> {
        self.heard_from.as_ref()
    }
}

impl World {
    /// What somebody does makes them so much better, or worse below 0, and leaves nobody beyond 1,000
    /// on either side: `lean` in fight.c.
    pub fn leans(&mut self, who: CharacterId, by: i32) {
        if let Some(who) = self.characters.get_mut(who) {
            let alignment = &mut who.traits.alignment;
            *alignment = alignment.saturating_add(by).clamp(-1000, 1000);
        }
    }

    /// The classes of somebody, and their level in each. None if they are gone.
    ///
    /// No monster comes with a class: the server drops what a file says of it, so that `HasClass` says
    /// no to each. Yet they have their level as that of a warrior. Some take up a class as they are made,
    /// with [`World::takes_up`]. A shape starts with the player's classes and keeps any changes to itself.
    pub fn classes_of(&self, who: CharacterId) -> Option<Classes> {
        let is = self.character(who)?;
        let set = match &is.who {
            Who::Player(_, player) => ClassSet(player.learned.classes),
            Who::Monster(monster) | Who::Shape(monster) => monster.classes,
        };
        Some(Classes {
            set,
            levels: is.life.levels(),
        })
    }

    /// Whether they are nothing but a pool on the floor, to which nobody can give anything: `ACT_LIQUID`.
    /// A shifter who has melted is, and some monsters are.
    pub fn is_a_pool(&self, who: CharacterId) -> bool {
        let is = self.character(who);
        is.is_some_and(|is| is.traits().flags.has(MonsterFlags::LIQUID))
    }

    /// `HasClass`
    pub fn has_class(&self, who: CharacterId, class: Class) -> bool {
        self.classes_of(who).is_some_and(|is| is.set.has(class))
    }

    /// A god lets somebody see gods who do not want to be seen, up to this trust, until they leave the
    /// game or are in another body. False if they are gone.
    pub fn lets_see(&mut self, who: CharacterId, up_to: i32) -> bool {
        let is = self.characters.get_mut(who);
        is.map(|is| is.sees_unseen = up_to).is_some()
    }

    /// The highest of all their classes: `GetMaxLevel`. Whoever is gone has 0, and nobody else.
    pub fn level_of(&self, who: CharacterId) -> u8 {
        self.character(who).map_or(0, |is| is.life.level())
    }

    /// What anybody may write.
    pub fn about_mut(&mut self, id: CharacterId) -> Option<&mut About> {
        Some(&mut self.characters.get_mut(id)?.about)
    }

    /// The name of a player, or the words that mean a monster. None if they are gone.
    pub fn name_of(&self, id: CharacterId) -> Option<&[u8]> {
        Some(self.character(id)?.name())
    }

    /// Other words mean this monster from now on. False if it is gone, and for a player: whose file
    /// a save is depends on their name.
    pub fn name_monster(&mut self, id: CharacterId, name: Text) -> bool {
        match self.characters.get_mut(id).map(|one| &mut one.who) {
            Some(Who::Monster(monster) | Who::Shape(monster)) => {
                monster.name = name;
                true
            }
            Some(Who::Player(..)) | None => false,
        }
    }

    /// Somebody with this name has told them something, or nobody has whom they could answer.
    pub fn hears_from(&mut self, id: CharacterId, name: Option<Text>) {
        if let Some(who) = self.characters.get_mut(id) {
            who.heard_from = name;
        }
    }

    /// They are neither good nor evil from now on.
    pub fn becomes_neutral(&mut self, id: CharacterId) {
        if let Some(who) = self.characters.get_mut(id) {
            who.traits.alignment = 0;
        }
    }

    /// A monster that wanders does not go the same way twice, one time after the other: whether it went
    /// this way the last time that it wandered. It has forgotten that then, and goes there the next time.
    /// One that has never wandered takes itself to have come from the south: `last_direction`.
    #[must_use = "it stays where it is then"]
    pub fn went_there(&mut self, id: CharacterId, way: Direction) -> bool {
        let who = self.characters.get_mut(id);
        who.is_some_and(|who| who.wandered.take_if(|last| *last == way).is_some())
    }

    /// It wanders this way now.
    pub fn goes_there(&mut self, id: CharacterId, way: Direction) {
        if let Some(who) = self.characters.get_mut(id) {
            who.wandered = Some(way);
        }
    }

    /// Whether this body can do nothing, because of a god.
    pub fn is_frozen(&self, id: CharacterId) -> bool {
        self.character(id).is_some_and(|who| who.frozen)
    }

    /// `freeze`
    pub fn freezes(&mut self, id: CharacterId, frozen: bool) {
        if let Some(who) = self.characters.get_mut(id) {
            who.frozen = frozen;
        }
    }
}

impl Newcomer {
    /// As [`Character::own_flags`].
    pub fn own_flags(&self) -> Flags {
        self.causes.own_flags(self.traits.race)
    }
}
