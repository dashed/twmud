//! New monsters and items: `make_mobile` and `make_object`. Whoever wants one, for a zone, a
//! program, a shop or a god, asks here, and it comes with all that it needs.
//!
//! A monster is nowhere yet, and an item comes to a place at once.

use crate::calendar::UnixTime;
use crate::channels::log::{all_gods_read, the_file_has};
use crate::decay;
use crate::monsters::procedures;
use crate::pulse::Heart;
use crate::random::Random;
use crate::shops;
use crate::sounds::{self, Source};
use crate::telling::Stage;
use crate::world::live::life::{LaidOut, Lost};
use crate::world::live::money::{Outside, Purse};
use crate::world::live::{CannotPut, CharacterId, Item, ItemId, Kind, Missing, Place, World};
use crate::world::making;
use crate::world::number::{ItemNumber, MonsterNumber};
use crate::world::template::KindRef;
use crate::world::text::Text;

/// Whoever can make something new in the world, which draws while it changes that.
pub trait Making: Stage {
    fn parts(&mut self) -> Parts<'_, impl Random>;
}

/// All that something new takes: the world that it comes into, luck, and the pulse in which it comes.
///
/// Only a [`Heart`] says which pulse that is, so nothing new begins at another time:
///
/// ```compile_fail,E0451
/// use game::{calendar::UnixTime, newcomers::Parts, random::Random, world::live::World};
/// fn long_ago<'a, R: Random>(world: &'a mut World, random: &'a mut R) -> Parts<'a, R> {
///     Parts { world, random, now: UnixTime(0), much_comes: false }
/// }
/// ```
#[derive(Debug)]
pub struct Parts<'a, R> {
    pub world: &'a mut World,
    pub random: &'a mut R,
    /// When this pulse began.
    now: UnixTime,
    /// The server starts, or an hour begins: whole zones come at once.
    much_comes: bool,
}

impl<'a, R: Random> Parts<'a, R> {
    pub fn new<T>(world: &'a mut World, heart: &Heart<T>, random: &'a mut R) -> Parts<'a, R> {
        Parts {
            world,
            random,
            now: heart.now(),
            much_comes: !heart.has_begun() || heart.tick().of_the_hour().number() == 0,
        }
    }

    pub(crate) fn now(&self) -> UnixTime {
        self.now
    }

    pub(crate) fn much_comes(&self) -> bool {
        self.much_comes
    }
}

pub fn monster(
    number: impl Into<KindRef<MonsterNumber>>,
    parts: &mut Parts<'_, impl Random>,
) -> Result<CharacterId, Missing> {
    let who = parts.world.new_monster(number, parts.now, parts.random)?;
    let source = Source::Monster(who);
    let first = sounds::first(source.pulses(parts.world), parts);
    let first = first.and_then(|pulses| {
        let name = &parts.world.character(who)?.about().short_description;
        Some((pulses, name.clone()))
    });
    sounds::wait(source, first, parts.world);
    if procedures::asked(parts.world, who) {
        opens(who, parts);
        procedures::start(parts.world, who);
    }
    Ok(who)
}

/// The same for whoever may ask for a kind that no file describes. Then the log says so, as `make_mobile` does
/// for a number out of a file. It says nothing to those who have looked the kind up before.
pub fn monster_or_log(game: &mut impl Making, number: MonsterNumber) -> Option<CharacterId> {
    let made = monster(number, &mut game.parts());
    if made.is_err() {
        let text = format!("Mobile (V) {number} does not exist in database.");
        all_gods_read(game, &text);
    }
    made.ok()
}

/// Another one like this monster, as strong as it is now and with as much gold, which nobody pays for.
/// What it wears and is under stays with it. None if it is no monster or gone.
pub fn monster_like(of: CharacterId, parts: &mut Parts<'_, impl Random>) -> Option<CharacterId> {
    let Kind::Monster(number) = parts.world.character(of)?.kind() else {
        return None;
    };
    let who = monster(number, parts).ok()?;
    parts.world.resembles(who, of);
    let gold = parts.world.gold_in(Purse::Hand(of)).unwrap_or_default() as u32;
    has_gold(parts.world, who, gold);
    Some(who)
}

/// Whoever was just made has so much gold, whatever their kind has.
fn has_gold(world: &mut World, who: CharacterId, gold: u32) {
    let (hand, new) = (Purse::Hand(who), Purse::Outside(Outside::New));
    let has = world.gold_in(hand).unwrap_or_default() as u32;
    let paid = world.pay(hand, new, has);
    let paid = paid.and_then(|()| world.pay(new, hand, gold));
    debug_assert_eq!(
        paid,
        Ok(()),
        "a purse has room for what a file or a purse can say"
    );
}

/// A keeper has one of each thing that their shop always has, and its gold: `init_shop_keeper`. Nobody
/// else gets anything.
pub fn opens(keeper: CharacterId, parts: &mut Parts<'_, impl Random>) {
    let Some(shop) = shops::kept_by(parts.world, keeper) else {
        return;
    };
    let (sells, gold) = (shop.sells, shop.gold.max(0).unsigned_abs());
    for number in sells {
        // Some shops have less than five such things.
        let _ = item(number, Place::Carried(keeper), parts);
    }
    has_gold(parts.world, keeper, gold);
}

/// An item that somebody else has made comes into the world, out of a letter or a save, or as what
/// is left of somebody or something.
pub fn known_item(
    item: Item,
    place: Place,
    parts: &mut Parts<'_, impl Random>,
) -> Result<ItemId, CannotPut> {
    Rolled::changed(item, parts).put(place, parts.world)
}

/// A payment at the menu loads what the player owns and frees it again before the next pulse.
/// The first sound is drawn even though it can never be heard.
pub(crate) fn for_the_menu(item: Item, parts: &mut Parts<'_, impl Random>) -> Item {
    Rolled::changed(item, parts).item
}

/// A corpse comes with its contents and has to go through the world's death sequence.
/// It can still be made when its kind is missing.
pub(crate) fn lay_out(
    game: &mut impl Making,
    lost: Lost,
    corpse: Item,
    hours: i32,
) -> Option<LaidOut> {
    if corpse.number() == ItemNumber::NONE {
        all_gods_read(game, &missing_kind(making::CORPSE));
    }
    let mut parts = game.parts();
    let Rolled { item, first_sound } = Rolled::changed(corpse, &mut parts);
    let laid = parts.world.lay_out(lost, item, hours, parts.random)?;
    if let Some(id) = laid.corpse() {
        sounds::wait(Source::Item(id), first_sound, parts.world);
    }
    Some(laid)
}

/// Why there is no new item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CannotMake {
    /// No file describes such an item.
    Missing(Missing),
    /// It cannot come to its place.
    Put(CannotPut),
    /// There is no place for it.
    NoPlace,
}

/// One that differs a little from others of its kind, and comes to this place: `make_object`
/// without `NORAND`.
pub fn item(
    number: impl Into<KindRef<ItemNumber>>,
    place: Place,
    parts: &mut Parts<'_, impl Random>,
) -> Result<ItemId, CannotMake> {
    makes(number.into(), Finish::Varied, |_, _| Some(place), parts)
}

/// How closely a new item follows its file.
pub(crate) enum Finish {
    Varied,
    Exact,
}

/// `make_object` with a number out of a file (`VIRTUAL`), as opposed to a kind already
/// looked up. Only the former reports a missing kind.
pub(crate) fn item_or_log(
    game: &mut impl Making,
    number: ItemNumber,
    place: Place,
    finish: Finish,
) -> Result<ItemId, CannotMake> {
    let made = makes(number.into(), finish, |_, _| Some(place), &mut game.parts());
    if matches!(made, Err(CannotMake::Missing(Missing::Unknown))) {
        all_gods_read(game, &missing_kind(number));
    }
    made
}

/// What `make_object` reports for a number missing from the item file.
pub(crate) fn missing_kind(number: ItemNumber) -> String {
    format!("Object (V) {number} does not exist in database.")
}

/// One that is just as its file has it: `make_object` with `NORAND`.
pub fn exact_item(
    number: impl Into<KindRef<ItemNumber>>,
    place: Place,
    parts: &mut Parts<'_, impl Random>,
) -> Result<ItemId, CannotMake> {
    makes(number.into(), Finish::Exact, |_, _| Some(place), parts)
}

/// A god requests a particular property. Whether it took effect is settled
/// and counted when the item is made, before it finds its place.
pub(crate) fn with_property(
    game: &mut impl Making,
    number: KindRef<ItemNumber>,
    place: Place,
    chosen: making::Chosen,
) -> Result<ItemId, CannotMake> {
    let (item, added) = {
        let parts = game.parts();
        making::with_property(parts.world, number, chosen, parts.random)
            .ok_or(CannotMake::Missing(Missing::Unknown))?
    };
    if added {
        the_file_has(game, &chosen.entry());
    }
    let mut parts = game.parts();
    Rolled::new(item, &mut parts)
        .put(place, parts.world)
        .map_err(CannotMake::Put)
}

/// The same for one whose place is looked for only when it is made.
pub fn item_somewhere<R: Random>(
    number: ItemNumber,
    place: impl FnOnce(&World, &mut R) -> Option<Place>,
    parts: &mut Parts<'_, R>,
) -> Result<ItemId, CannotMake> {
    makes(number.into(), Finish::Varied, place, parts)
}

fn makes<R: Random>(
    number: KindRef<ItemNumber>,
    finish: Finish,
    place: impl FnOnce(&World, &mut R) -> Option<Place>,
    parts: &mut Parts<'_, R>,
) -> Result<ItemId, CannotMake> {
    let rolled = roll(number, finish, parts).map_err(CannotMake::Missing)?;
    let place = place(parts.world, parts.random).ok_or(CannotMake::NoPlace)?;
    rolled.put(place, parts.world).map_err(CannotMake::Put)
}

/// Another one like this, which comes to this place: `copy_object`, for the spell `clone`. What it has of
/// this one is for [`making::copy_of`] to say. A pile has as many coins as this one, and nobody pays for
/// them. If this one rots or fades away, so does the other, in as many hours.
pub fn copy(
    of: ItemId,
    place: Place,
    parts: &mut Parts<'_, impl Random>,
) -> Result<ItemId, CannotPut> {
    let copy = making::copy_of(parts.world, of, parts.random).ok_or(CannotPut::Gone)?;
    let copy = Rolled::new(copy, parts);
    let world = &mut *parts.world;
    let id = copy.put(place, world)?;
    if let Some(coins) = world.gold_in(Purse::Pile(of)) {
        let new = Purse::Outside(Outside::New);
        let paid = world.pay(new, Purse::Pile(id), coins as u32);
        debug_assert_eq!(paid, Ok(()), "a new pile has room for what another one has");
    }
    let lasts = world.item(of).map(|of| (of.perishes(), of.hours()));
    if let Some((Some(how), hours)) = lasts {
        let begins = decay::begin(id, decay::Origin::Copy(how), hours, world);
        debug_assert!(begins, "nothing new perishes yet");
    }
    Ok(id)
}

/// Luck decides about an item that nobody gets: the server makes some before it looks where they
/// go, and throws them away.
pub fn item_for_nobody(number: ItemNumber, parts: &mut Parts<'_, impl Random>) {
    // Nothing is made of a kind that there is not.
    let _ = roll(number.into(), Finish::Varied, parts);
}

/// All that luck has to say about a new item.
struct Rolled {
    item: Item,
    first_sound: Option<(i32, Text)>,
}

impl Rolled {
    /// The kind sounded before a save gave the item its values, or a death made a container of it.
    /// Only something made from whole cloth starts with its own interval.
    fn changed(item: Item, parts: &mut Parts<'_, impl Random>) -> Self {
        let kind = parts.world.item_kinds().find(item.entry());
        let pulses = kind.map_or_else(|| sounds::of_item(&item), sounds::of_kind);
        let name = pulses.map(|_| kind.map_or(&item.name, |kind| &kind.name).clone());
        let first_sound = sounds::first(pulses, parts).zip(name);
        Self { item, first_sound }
    }

    fn new(item: Item, parts: &mut Parts<'_, impl Random>) -> Self {
        let first_sound =
            sounds::first(sounds::of_item(&item), parts).map(|pulses| (pulses, item.name.clone()));
        Self { item, first_sound }
    }

    /// The first sound belongs to just this item, and only if it got a place.
    fn put(self, place: Place, world: &mut World) -> Result<ItemId, CannotPut> {
        let id = world.add_item(self.item, place)?;
        sounds::wait(Source::Item(id), self.first_sound, world);
        Ok(id)
    }
}

fn roll<R: Random>(
    number: KindRef<ItemNumber>,
    finish: Finish,
    parts: &mut Parts<'_, R>,
) -> Result<Rolled, Missing> {
    let item = match finish {
        Finish::Exact => {
            let kind = parts
                .world
                .item_kinds()
                .find(number)
                .ok_or(Missing::Unknown)?;
            making::exact_item(kind, parts.random)
        }
        Finish::Varied => {
            making::rolled_item(parts.world, number, parts.random).ok_or(Missing::Unknown)?
        }
    };
    Ok(Rolled::new(item, parts))
}
