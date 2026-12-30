//! From a save into the world: what `LoadChar` in recept.c and `read_player` in db.player.c do
//! around reading the file.

use std::collections::BTreeMap;

use rules::abilities::{CutAbilities, Limit};
use rules::position::Position;

use crate::channels::Blocked;
use crate::channels::entry::Wanted;
use crate::class::{Class, Levels};
use crate::effects::change::Flags;
use crate::effects::numbers::{Numbers, Strength};
use crate::effects::saved::{self, Lost};
use crate::effects::{Effects, race};
use crate::gods::Field;
use crate::newcomers::{self, Parts};
use crate::random::Random;
use crate::save::record::{
    Character as Saved, Conditions as SavedConditions, Item as SavedItem, Skill,
};
use crate::save::{Holder, Items, LongText, Save, Skills, Writable};
use crate::session::{Arrival, CannotLoad, Name, Password, Sessions};
use crate::skills::{self, dodging};
use crate::slot::Slot;
use crate::world::code::{Code, Coded, ItemKind};
use crate::world::flags::{ItemFlags, MonsterFlags, PlayerFlags, WearFlags};
use crate::world::live::life::before_death;
use crate::world::live::player::{
    Account, GuildRank, Hands, Home, Learned, Player, Rank, Settings,
};
use crate::world::live::{
    About, Aliases, COINS, CannotPut, Causes, CharacterId, Conditions, Energy, Feelings, Item,
    ItemId, Life, Login, Money, Newcomer, OwnFlags, Place, RoomId, Traits, World,
};
use crate::world::number::ItemNumber;
use crate::world::text::Text;
use crate::zones::{Going, Zones};

use super::{away, item};

/// Somebody who is in the world, though in no room yet, and what is not as it was in the save.
#[derive(Clone, Debug, PartialEq)]
#[must_use = "the next save has what the rules made of the last one"]
pub struct Entered {
    pub who: CharacterId,
    /// Where they left the game: the number of a room, or -2 for no inn. Only their save knows it, and
    /// each new save is told anew.
    pub room: i32,
    pub adjustments: Vec<Adjustment>,
    /// What was reported while their equipment came into the game.
    pub(crate) notices: Vec<Vec<u8>>,
}

/// What the rules of the game made of a value that a save has. It is what the next save has.
///
/// What every login does is not here: armor, saving throws and bonuses are worked out anew, and the
/// orders of the effects and of the items turn round.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Adjustment {
    /// They knew more of it than anybody can, or it is not for their classes, or there is none.
    Skill { number: usize, was: u8, now: u8 },
    /// They are not under it any more.
    Effect(Lost),
    /// A mortal had flags that are for gods.
    GodFlags,
    /// They had more trust than there is.
    Trust,
    /// There was no rule for their hit points.
    HitPointRule,
    /// They were dead or had no mana or movement left: 1 of it.
    Exhausted,
    /// They had more hit points, or could have more, than the server can reckon with.
    HitPoints,
    /// They had less than nothing in hand or in the bank, or a pile of less than no coins: they have
    /// nothing there.
    Debt,
    /// A god has always 100,000 gold and nothing in the bank.
    GodGold,
    /// The class that lost a level at the last death does not exist.
    Death,
    /// This name was in it, and not theirs: see [`Writable::out_of`].
    Name(LongText),
    /// An item cannot be worn where it was, and is carried.
    TakenOff(Slot),
    /// A weapon that shoots was marked as one to wield or hold.
    Shoots,
    /// An item could not come into the world. Their next save is without it.
    LeftOut(ItemNumber, CannotPut),
}

/// The 256-byte buffers of read_player, ReadPlayer and boot_players leave room for a final zero.
/// The name and the short description in old files can be any bytes.
pub fn reading_notice(parts: &[&[u8]]) -> Vec<u8> {
    parts
        .iter()
        .flat_map(|part| part.iter().copied())
        .take(255)
        .collect()
}

impl Adjustment {
    /// What gods read of it, if the server tells them: `read_player` in db.player.c.
    pub fn lines(&self, name: &[u8]) -> Vec<Vec<u8>> {
        let about = |detail: &str| reading_notice(&[name, b" ", detail.as_bytes()]);
        match self {
            Adjustment::Skill { number, was, now } => {
                let Some(skill) = skills::Skill::from_number(*number as i32) else {
                    return vec![about(&format!("knows non-existent skill: {number}, {was}"))];
                };
                let called = skill.terms().name;
                let mut lines = Vec::new();
                if *was > skill.most() {
                    lines.push(about(&format!("skill has illegal value: {called} ({was})")));
                }
                if *now == 0 {
                    lines.push(about(&format!("has skill outside of class: {called}")));
                }
                lines
            }
            Adjustment::Effect(lost) => lost.detail().as_deref().map(about).into_iter().collect(),
            Adjustment::HitPointRule => vec![
                b"Bug in read_player: ch->player.hpsystem==0".to_vec(),
                b"Changing to make current".to_vec(),
            ],
            _ => Vec::new(),
        }
    }
}

const GOLD_OF_A_GOD: i32 = 100_000;
/// `CLASS_MONK` and `CLASS_BARD`, who can have what is not for their classes.
const ANY_SKILL: u16 = 512 | 1024;
/// The kind of damage of a weapon that shoots.
const SHOOTS: i32 = 12;
/// Of somebody without any.
const NO_ARMOR: i16 = 200;

/// The body of somebody who logs in comes into the world with all that
/// they own. They are in no room.
///
/// Their items count for the limits of the zones from now on, and those in their file do not. Whoever
/// cannot pay the rent has lost them before: see [`Writable::take_items`].
///
/// The save is gone then. What is written after this is all that there is of them:
///
/// ```compile_fail,E0382
/// # use game::{newcomers::Parts, player::enter, random::Random, save::Writable, session::Arrival};
/// # fn login(parts: &mut Parts<'_, impl Random>, ann: Arrival, save: Writable) {
/// let entered = enter(parts, ann, save);
/// save.save();
/// # }
/// ```
pub fn enter(parts: &mut Parts<'_, impl Random>, arrival: Arrival, save: Writable) -> Entered {
    arrive(parts, arrival, save, Came::ByLogin)
}

/// `load player` reads the file once. Take the unclaimed seat and bring its owner from that
/// save, with no second `reset_char` between character and equipment.
/// In do_load only, char_to_room comes before enters_world. A zone
/// waking for them still sees whatever counted before the load began.
pub fn brought(
    parts: &mut Parts<'_, impl Random>,
    sessions: &mut Sessions,
    save: Writable,
    zones: &mut Zones,
    room: Option<RoomId>,
) -> Result<(Entered, Option<Going>), CannotLoad> {
    let name = Name::saved(save.save().character.names.name.as_bytes().to_vec());
    let arrival = sessions.load(name)?;
    let counted = parts.world.knows_save(arrival.body().as_bytes());
    let entered = arrive(parts, arrival, save, Came::ByLoad);
    let waking = if counted {
        None
    } else if let Some(to) = room {
        zones.wake_for_load(entered.who, to, parts)
    } else {
        None
    };
    Ok((entered, waking))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Came {
    ByLogin,
    ByLoad,
}

impl Came {
    fn energy<T: Ord + From<i8>>(self, saved: T) -> T {
        match self {
            Self::ByLogin => saved.max(T::from(1)),
            Self::ByLoad => saved,
        }
    }

    fn coins(self, god: bool, saved: [i32; 2]) -> [i32; 2] {
        match self {
            Self::ByLogin if god => [GOLD_OF_A_GOD, 0],
            _ => saved,
        }
    }
}

fn arrive(
    parts: &mut Parts<'_, impl Random>,
    arrival: Arrival,
    save: Writable,
    came: Came,
) -> Entered {
    let world = &mut *parts.world;
    let (save, another) = save.out_of(arrival.body());
    let origin = save.origin();
    let mut adjustments: Vec<_> = another.into_iter().map(Adjustment::Name).collect();
    let save = save.save();
    let name = Name::saved(save.character.names.name.as_bytes().to_vec());
    let password = Password::saved(save.character.password.0.as_bytes());
    let login = Login::new(arrival.spelled(name), password);
    let (newcomer, player) = character(save, came, &mut adjustments);
    if !world.knows_save(login.name().as_bytes()) {
        away::found(world, save, origin);
    }
    let who = world.enter_player(login, newcomer, player);
    let notices = bring_items(parts, who, &save.items, &mut adjustments);
    Entered {
        who,
        notices,
        room: save.character.room,
        adjustments,
    }
}

/// Somebody who is away, as they would be if they came now, with all that they wear and are under. They
/// are in a world in which there is nothing else, so nobody hears of it and nothing counts.
pub fn as_if_here(save: &Save) -> (World, CharacterId) {
    with_their_things(save, item::to_look_at)
}

/// A payment also loads a player into an isolated copy. Only that read actually makes their items.
pub(super) fn with_their_things(
    save: &Save,
    mut make: impl FnMut(&SavedItem) -> Item,
) -> (World, CharacterId) {
    let changed = &mut Vec::new();
    let (newcomer, player) = character(save, Came::ByLogin, changed);
    let (world, who) = World::with_only(newcomer, player);
    let mut alone = Alone(world, &mut make);
    bring_items(&mut alone, who, &save.items, changed);
    (alone.0, who)
}

/// Where the items of a save go.
trait Unpacking {
    fn world(&mut self) -> &mut World;
    fn unpacks(&mut self, saved: &SavedItem, who: CharacterId, notices: &mut Vec<Vec<u8>>) -> Item;
    fn puts(&mut self, item: Item, place: Place) -> Result<ItemId, CannotPut>;
}

/// Into the game, as something new there.
impl<R: Random> Unpacking for Parts<'_, R> {
    fn world(&mut self) -> &mut World {
        self.world
    }

    fn unpacks(&mut self, saved: &SavedItem, who: CharacterId, notices: &mut Vec<Vec<u8>>) -> Item {
        item::unpack(saved, self, Some(who), notices)
    }

    fn puts(&mut self, item: Item, place: Place) -> Result<ItemId, CannotPut> {
        newcomers::known_item(item, place, self)
    }
}

/// Items in a copy never start a timer in the game.
struct Alone<'a>(World, &'a mut dyn FnMut(&SavedItem) -> Item);

impl Unpacking for Alone<'_> {
    fn world(&mut self) -> &mut World {
        &mut self.0
    }

    fn unpacks(&mut self, saved: &SavedItem, _: CharacterId, _: &mut Vec<Vec<u8>>) -> Item {
        (self.1)(saved)
    }

    fn puts(&mut self, item: Item, place: Place) -> Result<ItemId, CannotPut> {
        self.0.add_item(item, place)
    }
}

/// What the gods hear on each read of the character, even before a password is given.
pub fn warnings(who: &Saved) -> Vec<Vec<u8>> {
    let mut changes = Vec::new();
    let _ = read_player(who, Aliases::default(), &mut changes);
    let name = who.names.name.as_bytes();
    changes
        .iter()
        .flat_map(|change| change.lines(name))
        .collect()
}

/// What read_player in db.player.c checks even when the player will stay away.
fn read_player(
    c: &Saved,
    aliases: Aliases,
    adjusted: &mut Vec<Adjustment>,
) -> (Player, Levels, Effects) {
    let mut player = player(c, aliases);
    let levels = Levels(std::array::from_fn(|class| c.levels.now[class]));
    if !player.is_god() {
        limit_skills(&mut player.learned, &levels, adjusted);
    }
    let (effects, lost) = saved::of_save(&c.effects.0);
    adjusted.extend(lost.into_iter().map(Adjustment::Effect));

    if player
        .learned
        .death
        .as_ref()
        .is_some_and(|death| before_death(death).is_none())
    {
        player.learned.death = None;
        adjusted.push(Adjustment::Death);
    }
    let of_a_god = PlayerFlags::NOHASSLE
        .with(PlayerFlags::STEALTH)
        .with(PlayerFlags::MASK);
    let without = player.settings.flags.without(of_a_god);
    if !player.is_god() && player.settings.flags != without {
        player.settings.flags = without;
        adjusted.push(Adjustment::GodFlags);
    }
    if player.learned.hit_point_rule == 0 {
        player.learned.hit_point_rule = if levels.learner().highest() < 28 {
            1
        } else {
            2
        };
        adjusted.push(Adjustment::HitPointRule);
    }

    if player.rank.trust > super::MOST_TRUST {
        player.rank.trust = 0;
        adjusted.push(Adjustment::Trust);
    }
    (player, levels, effects)
}

/// The character by themselves, ready to enter the world.
fn character(save: &Save, came: Came, adjusted: &mut Vec<Adjustment>) -> (Newcomer, Player) {
    let c = &save.character;
    let (player, levels, mut effects) = read_player(c, Aliases::of_save(&save.aliases), adjusted);
    if came == Came::ByLoad {
        // The only reset_char was before the race was read. The effects from
        // the save and the equipment that comes next still give their flags.
        let given = Flags::NONE.with_all(&effects.changes(&[]));
        effects.clear(race::flags(c.race).without(given));
    }
    let is_god = player.is_god();
    let mut own = numbers(c, player.limit(c.race), came);

    let mut hit = came.energy(c.points.hit);
    let mana = came.energy(c.points.mana);
    let movement = came.energy(c.points.movement);
    let exhausted = hit != c.points.hit || mana != c.points.mana || movement != c.points.movement;
    let most = |field: Field| *field.bounds().end();
    if hit > most(Field::HitPoints) || own.most_hit_points > most(Field::MostHitPoints) {
        hit = hit.min(most(Field::HitPoints));
        own.most_hit_points = own.most_hit_points.min(most(Field::MostHitPoints));
        adjusted.push(Adjustment::HitPoints);
    }
    if exhausted {
        adjusted.push(Adjustment::Exhausted);
    }
    if c.points.gold < 0 || c.points.bank < 0 {
        adjusted.push(Adjustment::Debt);
    }
    let [gold, bank] = came.coins(is_god, [c.points.gold, c.points.bank]);
    let money = Money::new(gold, bank);
    if money != Money::new(c.points.gold, c.points.bank) {
        adjusted.push(Adjustment::GodGold);
    }

    let text = |text: &LongText| Text::from(text.as_bytes());
    let SavedConditions {
        drunk,
        full,
        thirst,
    } = c.conditions;
    let standing = Coded::from_number(Position::Standing.number());
    let newcomer = Newcomer {
        about: About {
            short_description: text(&c.names.short_description),
            long_description: None,
            // getsstring always makes a string, even for zero bytes.
            description: Some(text(&c.names.description)),
            sounds: None,
        },
        traits: Traits {
            flags: MonsterFlags::default(),
            alignment: c.alignment,
            race: c.race,
            attacks: 0,
            default_position: standing,
            beat: 0,
        },
        conditions: Conditions::new(drunk, full, thirst),
        causes: Causes::new(own, OwnFlags::OfRace, effects),
        energy: Energy::new(mana, movement),
        life: Life::from_save(hit, c.points.experience.into(), levels),
        money,
        feelings: Feelings::default(),
    };
    (newcomer, player)
}

/// What only a player has, as the save has it.
fn player(c: &Saved, aliases: Aliases) -> Player {
    Player {
        title: Some(c.names.title.clone()),
        account: Account {
            host: c.host.clone(),
            played: c.times.played,
            logon: c.times.logon.into(),
            dropped: c.dropped.into(),
            deletion: c.deletion,
        },
        learned: Learned {
            classes: c.classes,
            highest: c.levels.highest,
            of_no_class: std::array::from_fn(|n| c.levels.now[Class::ALL.len() + n]),
            skills: c.skills.clone(),
            practices: c.practices,
            tongues: c.tongues,
            hit_point_rule: c.hit_point_rule,
            hero: c.points.hero,
            death: c.death.clone(),
        },
        home: Home::new(c.home, c.rent),
        hands: Hands {
            dice: c.points.hand_dice,
            sides: c.points.hand_sides,
        },
        settings: Settings {
            flags: PlayerFlags(c.flags.into()),
            prompt: c.prompt.clone(),
            channels: Blocked::from_bits(c.channels),
            wimpy: c.wimpy,
            aliases,
        },
        guild: GuildRank {
            level: c.guild.level,
            papers: c.guild_papers.clone(),
        },
        youth: c.youth.clone(),
        kills: c.kills.clone(),
        rank: Rank {
            trust: c.trust,
            invisible: c.invisible,
            god: c.god.clone(),
            log: Wanted::from_bits(c.log.into()),
            poofs: c.poofs.clone(),
        },
    }
}

/// Their own numbers. A login sets armor by dexterity and clears the saving throws and
/// bonuses. `load player` keeps all four as saved. For the dice of bare hands see [`Hands`].
fn numbers(c: &Saved, limit: Limit, came: Came) -> Numbers {
    let abilities = &c.abilities;
    let mut numbers = Numbers {
        strength: Strength {
            points: abilities.strength,
            percent: abilities.more_strength.into(),
        },
        dexterity: abilities.dexterity,
        intelligence: abilities.intelligence,
        wisdom: abilities.wisdom,
        constitution: abilities.constitution,
        charisma: abilities.charisma,
        sex: c.body.sex,
        born: c.times.birth.into(),
        weight: c.body.weight.into(),
        height: c.body.height.into(),
        more_mana: c.points.more_mana,
        more_movement: c.points.more_movement,
        most_hit_points: c.points.most_hit,
        armor: c.points.armor,
        hit_bonus: c.points.hit_bonus,
        damage_bonus: c.points.damage_bonus,
        saving_throws: c.saving_throws,
        dice: 1,
        sides: 2,
        guild: c.guild.number.into(),
    };
    if came == Came::ByLogin {
        numbers.armor = NO_ARMOR + dodging(&CutAbilities::of(&numbers, limit)).min(0);
        numbers.hit_bonus = 0;
        numbers.damage_bonus = 0;
        numbers.saving_throws = [0; 5];
    }
    numbers
}

/// The end of `getskills` in db.player.c.
fn limit_skills(learned: &mut Learned, levels: &Levels, adjusted: &mut Vec<Adjustment>) {
    let is_free = learned.classes & ANY_SKILL != 0;
    let highest = |class: usize| levels.0[class].max(learned.highest[class]);
    let levels = Levels(std::array::from_fn(highest));
    let limited = |number| {
        let skill = learned.skills.get(number);
        let was = skill.learned;
        let known = skills::Skill::from_number(number as i32);
        let theirs = known.filter(|skill| is_free || levels.reach(&skill.terms().levels));
        let most = theirs.map_or(0, skills::Skill::most);
        let now = was.min(most);
        if now != was {
            adjusted.push(Adjustment::Skill { number, was, now });
        }
        Skill {
            learned: now,
            ..skill
        }
    };
    learned.skills = (0..Skills::MOST).map(limited).collect();
}

/// `getobjects` in db.player.c, and the end of `LoadChar` in recept.c.
fn bring_items(
    to: &mut impl Unpacking,
    who: CharacterId,
    items: &Items,
    adjusted: &mut Vec<Adjustment>,
) -> Vec<Vec<u8>> {
    let mut notices = Vec::new();
    let mut brought = BTreeMap::new();
    for (index, holder, saved) in items.iter() {
        let mut item = to.unpacks(saved, who, &mut notices);
        let in_hand = WearFlags::WIELD.with(WearFlags::HOLD);
        let shoots = item.kind.known() == Some(ItemKind::Weapon) && item.values[3] == SHOOTS;
        if shoots && item.wear.has(in_hand) {
            item.wear = item.wear.without(in_hand);
            adjusted.push(Adjustment::Shoots);
        }
        if item.kind.known() == Some(ItemKind::Money) && item.values[COINS] < 0 {
            adjusted.push(Adjustment::Debt);
        }
        let fits_a_hand = item.wear.has(in_hand);
        let place = match holder {
            Holder::Carried => Place::Carried(who),
            // They carry what was in something that could not come.
            Holder::In(other) => brought
                .get(&other)
                .map_or(Place::Carried(who), |other| Place::Inside(*other)),
            Holder::Worn(slot) => {
                let fits = fits_a_hand || !matches!(slot, Slot::Wielded | Slot::Held);
                if fits && to.world().worn(who, slot).is_none() {
                    Place::Worn(who, slot)
                } else {
                    adjusted.push(Adjustment::TakenOff(slot));
                    Place::Carried(who)
                }
            }
        };
        let number = item.number();
        match to.puts(item, place) {
            Ok(id) => drop(brought.insert(index, id)),
            Err(why) => adjusted.push(Adjustment::LeftOut(number, why)),
        }
    }
    let world = to.world();
    let two_handed = |slot| {
        let item = world.worn(who, slot).and_then(|item| world.item(item));
        item.is_some_and(|item| item.flags.has(ItemFlags::TWO_HANDED))
    };
    if (two_handed(Slot::Held) || two_handed(Slot::Wielded))
        && let Some(held) = world.worn(who, Slot::Held)
        && world.put(held, Place::Carried(who)).is_ok()
    {
        adjusted.push(Adjustment::TakenOff(Slot::Held));
    }
    notices
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn only_a_login_resets_energy_and_gods_gold() {
        let saved: [i32; 2] = kani::any();
        let energy: i16 = kani::any();
        let hit: i32 = kani::any();
        assert_eq!(Came::ByLoad.energy(hit), hit);
        assert_eq!(Came::ByLogin.energy(hit), hit.max(1));
        let god = kani::any();
        assert_eq!(Came::ByLoad.coins(god, saved), saved);
        assert_eq!(Came::ByLoad.energy(energy), energy);
        let coins = Came::ByLogin.coins(god, saved);
        assert_eq!(coins, if god { [100_000, 0] } else { saved });
        let left = Came::ByLogin.energy(energy);
        assert_eq!(left, if energy <= 0 { 1 } else { energy });
        kani::cover!(god && saved != coins && energy == 0);
        kani::cover!(!god && energy < 0 && saved[1] > 0);
    }
}
