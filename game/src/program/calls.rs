//! What each function of the game does: `HandleSpecificFunc` in `mobprog2.c`.

use rules::life::Living;
use rules::position::Position;

use crate::find::{first_letters, is_named};
use crate::gods::Field;
use crate::moment::Here;
use crate::random::Random;
use crate::world::code::Code;
use crate::world::flags::{AffectFlags, MonsterFlags};

use super::builtin::{Builtin, Fallback};
use super::look::Look;
use super::run::{index_below, number_of_place};
use super::text::{find, is_number, number};
use super::value::{Kind, Text, Value};
use super::world::{
    Being, CharacterFlags, CharacterNumber, CharacterText, DIRECTIONS, Description, Entry,
    ItemFlags, ItemNumber, ItemText, Owner, PLACES_TO_WEAR, Pile, Pronoun, ValueHere, ValueIn,
    World, immortality, peace,
};
use super::wrong::Wrong;

/// What ends a line for a player.
const LINE_END: &[u8] = b"\n\r";

/// The flags and numbers of a character that `GetFlags` and `SetFlags` know, from 1 on.
const OF_A_CHARACTER: [(&str, CharacterNumber); 11] = [
    ("NPC", CharacterNumber::Behaviour),
    ("PC", CharacterNumber::Settings),
    ("Aff", CharacterNumber::Affections),
    ("Aff2", CharacterNumber::MoreAffections),
    ("Level", CharacterNumber::Level),
    ("HP", CharacterNumber::Hit),
    ("MANA", CharacterNumber::Mana),
    ("MaxHP", CharacterNumber::MostHit),
    ("MaxMANA", CharacterNumber::MostMana),
    ("Exp", CharacterNumber::Experience),
    ("Home", CharacterNumber::Home),
];
const OF_AN_ITEM: [(&str, ItemNumber); 2] =
    [("Wear", ItemNumber::Wear), ("Extra", ItemNumber::Extra)];

#[derive(Clone, Copy)]
enum OfARoom {
    Flags,
    Door,
}
const OF_A_ROOM: [(&str, OfARoom); 2] = [("Flags", OfARoom::Flags), ("Door", OfARoom::Door)];

/// Flags that say something of somebody else, or of what somebody is, and their names. They change only
/// with that: whoever charms, groups or attacks somebody, or has somebody hate, does it by the
/// function for it. So a program leaves them as they are.
const OWNED_BEHAVIOUR: [(i64, &str); 5] = [
    (MonsterFlags::ISNPC.0 as i64, "isnpc"),
    (MonsterFlags::POLYSELF.0 as i64, "polyself"),
    (MonsterFlags::HATEFUL.0 as i64, "hateful"),
    (MonsterFlags::AFRAID.0 as i64, "afraid"),
    (MonsterFlags::PATTACK.0 as i64, "pattack"),
];
const OWNED_AFFECTIONS: [(i64, &str); 2] = [
    (AffectFlags::CHARM.0 as i64, "charm"),
    (AffectFlags::GROUP.0 as i64, "group"),
];

/// The one that a program means by its name, or by its place in the list.
fn chosen<T: Copy, C, I, R>(all: &[(&str, T)], by: &Value<C, I, R>) -> Result<T, Wrong> {
    match by {
        Value::Text(name) => {
            let mut all = all.iter();
            let same =
                |(other, _): &&(&str, T)| other.as_bytes().eq_ignore_ascii_case(name.bytes());
            let found = all.find(same).map(|(_, what)| *what);
            found.ok_or_else(|| Wrong::UnknownFlags(name.bytes().to_vec()))
        }
        Value::Number(number) => {
            let found = index_below(number.wrapping_sub(1), all.len());
            found
                .map(|place| all[place].1)
                .ok_or(Wrong::UnknownFlagNumber(*number))
        }
        _ => Err(Wrong::UnknownFlagNumber(0)),
    }
}

const MINUS_ONE: i64 = -1;

impl<'moment, W: World + ?Sized> Look<'moment, W> {
    fn now(&self, value: ValueIn<W>) -> ValueHere<'moment, W> {
        value.now(self.world, self.moment)
    }

    /// Calls a function of the game.
    pub(super) fn builtin(&mut self, builtin: Builtin, values: Vec<ValueIn<W>>) -> ValueIn<W> {
        let rule = builtin.rule();
        if !builtin.takes(values.len()) {
            self.complain(Wrong::Arguments(builtin));
            return fallback(rule.wrong_count);
        }
        let kinds: Vec<Kind> = values.iter().map(Value::kind).collect();
        let fits: Vec<bool> = rule
            .takes
            .iter()
            .zip(&kinds)
            .map(|(wanted, kind)| wanted.contains(kind))
            .collect();
        if fits.contains(&false) {
            let only_the_first = !fits[1..].contains(&false);
            self.complain(Wrong::Kinds(builtin, kinds));
            if builtin == Builtin::SetFlags && only_the_first {
                return Value::Number(MINUS_ONE);
            }
            return fallback(rule.wrong_kinds);
        }
        let values: Vec<_> = values.into_iter().map(|value| self.now(value)).collect();
        self.known(builtin, &values)
    }

    /// Calls a function with values that it can use.
    fn known(&mut self, builtin: Builtin, values: &[ValueHere<'_, W>]) -> ValueIn<W> {
        use Value::{Character, Item, Number, Room};
        let world = &mut *self.world;
        let truth = |truth: Option<bool>| Number(truth.map_or(MINUS_ONE, i64::from));
        match (builtin, values) {
            // ---- Numbers ----
            (Builtin::Dice, [Number(count), Number(sides)]) => {
                Number(world.random().dice(*count as i32, *sides as i32).into())
            }
            (Builtin::Number, [Number(from), Number(to)]) => {
                Number(world.random().number(*from as i32, *to as i32).into())
            }
            (Builtin::Rand, [Number(percent)]) => {
                Value::truth(i64::from(world.random().number(0, 100)) <= *percent)
            }
            (Builtin::VarType, [value]) => Number(value.kind() as i64),
            (Builtin::GetTime, [Value::Text(what)]) => {
                let time = world.time();
                match &what.bytes().to_ascii_lowercase()[..] {
                    b"hour" => Number(time.hour),
                    b"day" => Number(time.day),
                    b"month" => Number(time.month),
                    b"year" => Number(time.year),
                    _ => self.failed(Wrong::UnknownTime),
                }
            }

            // ---- Texts ----
            (Builtin::Str, [Number(number)]) => Value::text(number.to_string().into_bytes()),
            (Builtin::Num | Builtin::Val, [Value::Text(text)]) => {
                Number(number(text.bytes()).unwrap_or(0))
            }
            (Builtin::IsNumber, [Value::Text(text)]) => Value::truth(is_number(text.bytes())),
            (Builtin::StrLen, [Value::Text(text)]) => Number(text.bytes().len() as i64),
            (Builtin::ToLower, [Value::Text(text)]) => {
                Value::text(text.bytes().to_ascii_lowercase())
            }
            (Builtin::ToUpper, [Value::Text(text)]) => {
                Value::text(text.bytes().to_ascii_uppercase())
            }
            (Builtin::StringName, [Value::Text(text)]) => {
                let one = |byte: &u8| {
                    if matches!(byte, b' ' | b'\t') {
                        b'-'
                    } else {
                        *byte
                    }
                };
                Value::text(text.bytes().iter().map(one).collect::<Vec<_>>())
            }
            (Builtin::InStr, [Value::Text(text), Value::Text(pattern), Number(from)]) => {
                let place = find(text.bytes(), pattern.bytes(), *from as u32 as usize);
                Number(place.map_or(MINUS_ONE, |place| place as i64))
            }
            (Builtin::Left | Builtin::Right, [Value::Text(text), Number(count)]) => {
                let Ok(count) = usize::try_from(*count) else {
                    self.complain(Wrong::NegativeLength);
                    return Value::text(&b"<illegal arg>"[..]);
                };
                let bytes = text.bytes();
                let count = count.min(bytes.len());
                Value::text(match builtin {
                    Builtin::Left => &bytes[..count],
                    _ => &bytes[bytes.len() - count..],
                })
            }
            (Builtin::Mid, [Value::Text(text), Number(from), Number(count)]) => {
                self.middle(text, *from, *count)
            }
            (Builtin::Log, [Value::Text(text)]) => {
                self.say(Entry::Said(text.bytes()));
                Value::None
            }

            // ---- Who and what there is ----
            (Builtin::GetChar, [Value::Text(name)]) => Character(world.find(name.bytes())),
            (Builtin::GetObj, [Value::Text(name)]) => Item(world.find_item(name.bytes())),
            (Builtin::GetCharInRoom, [Value::Text(name), place]) => {
                let number = number_of_place(world, place);
                let number = number.filter(|number| self.world.room(*number).is_some());
                number.map_or(Value::None, |number| {
                    Character(self.world.find_in_room(name.bytes(), number))
                })
            }
            (Builtin::GetInRoom, [Character(Some(who))]) => Room(world.room(world.place_of(*who))),
            (Builtin::GetCarriedBy, [Item(Some(item))]) => Character(world.carrier_of(*item)),
            (Builtin::GetEquippedBy, [Item(Some(item))]) => Character(world.wearer_of(*item)),
            (Builtin::GetInsideOf, [Item(Some(item))]) => Item(world.container_of(*item)),
            (Builtin::GetOnChar, [Item(Some(item))]) => Character(world.holder_of(*item)),
            (Builtin::GetObjEquip, [Character(Some(who)), Number(place)]) => {
                let place = index_below(*place, PLACES_TO_WEAR);
                place.map_or(Value::None, |place| Item(world.worn_by(*who, place)))
            }
            (Builtin::HasObj, [holder, what]) => self.has_item(holder, what),
            (Builtin::IsFighting, [Character(who)]) => {
                Character(who.and_then(|who| world.enemy_of(who)))
            }
            (Builtin::IsFollowing, [Character(who)]) => {
                Character(who.and_then(|who| world.leader_of(who)))
            }

            // ---- What they are like ----
            (Builtin::IsNpc, [Character(who)]) => Number(who.map_or(MINUS_ONE, |who| {
                world.number_of(who, CharacterNumber::Behaviour) & MonsterFlags::ISNPC.0 as i64
            })),
            (Builtin::IsImmortal, [Character(who)]) => {
                Number(who.map_or(MINUS_ONE, |who| immortality(world, who)))
            }
            (Builtin::IsTracking, [Character(who)]) => {
                truth(who.map(|who| world.is(who, Being::Hunting)))
            }
            (Builtin::IsPeaceful, [place]) => {
                let room = match place {
                    Number(number) => world.room(*number),
                    Room(room) => *room,
                    _ => None,
                };
                Number(room.map_or(MINUS_ONE, |room| peace(world, room)))
            }
            (Builtin::GetClan, [Character(who)]) => {
                Number(who.map_or(MINUS_ONE, |who| world.number_of(who, CharacterNumber::Clan)))
            }
            (Builtin::GetZone, [Room(room)]) => {
                Number(room.map_or(MINUS_ONE, |room| world.zone_of(room).0.into()))
            }
            (Builtin::GetNum, [thing]) => Number(match thing {
                Character(Some(who)) => world.number_of(*who, CharacterNumber::Number),
                Item(Some(item)) => world.number_of_item(*item, ItemNumber::Number),
                Room(Some(room)) => world.number_of_room(*room),
                _ => MINUS_ONE,
            }),
            (
                Builtin::GetName
                | Builtin::GetShort
                | Builtin::GetLong
                | Builtin::GetDesc
                | Builtin::GetUName
                | Builtin::HmHr
                | Builtin::HsHr
                | Builtin::HsSh,
                [thing],
            ) => Value::text(self.name(builtin, thing)),
            (Builtin::GetFlags, [thing, which, rest @ ..]) => {
                self.flags(thing, which, rest.first())
            }
            (Builtin::GetVar, [thing, Value::Text(name)]) => {
                let Some(owner) = owner(thing) else {
                    return self.failed(Wrong::NoOwner);
                };
                let value = self.world.variables(owner).get(name.bytes());
                value.cloned().unwrap_or(Value::None)
            }

            // ---- What changes them ----
            (Builtin::SetFlags, [thing, which, Number(new), rest @ ..]) => {
                self.set_flags(thing, which, *new, rest.first())
            }
            (Builtin::SetVar, [thing, Value::Text(name), value]) => {
                if name.bytes().is_empty() {
                    self.complain(Wrong::NamelessVariable);
                } else if let Some(owner) = owner(thing) {
                    self.world
                        .set_variable(owner, name.bytes(), value.clone().kept());
                } else {
                    self.complain(Wrong::NoOwner);
                }
                Value::None
            }
            (
                Builtin::SetName | Builtin::SetShort | Builtin::SetLong | Builtin::SetDesc,
                [thing, Value::Text(text)],
            ) => {
                self.set_name(builtin, thing, text.bytes());
                Value::None
            }
            (Builtin::LoadObjOnChar, [Character(who), what]) => {
                let kind = match what {
                    Number(number) => world.kind_with_number(*number as i32),
                    Value::Text(name) => world.kind_named(name.bytes()),
                    _ => None,
                };
                let (Some(who), Some(kind)) = (who, kind) else {
                    return Value::None;
                };
                Item(world.load_item(kind, *who))
            }

            // ---- What somebody does or reads ----
            (Builtin::SendCharToRoom, [Character(Some(who)), place]) => {
                if let Some(number) = number_of_place(world, place).filter(|number| *number >= 0) {
                    world.move_to(*who, number);
                }
                Value::None
            }
            (Builtin::SendToChar, [Value::Text(text), Character(Some(who))]) => {
                world.tell(*who, text.bytes());
                world.tell(*who, LINE_END);
                Value::None
            }
            (
                Builtin::SendToRoom | Builtin::SendToRoomExcept | Builtin::SendToRoomExceptTwo,
                [Value::Text(text), place, but @ ..],
            ) => {
                self.tell_room(text, place, but);
                Value::None
            }
            (Builtin::SetHuntChar, [Character(Some(who)), Character(Some(prey))]) => {
                world.hunt(*who, *prey);
                Value::None
            }
            (Builtin::SetHuntObj, [Character(Some(who)), Item(Some(item))]) => {
                if !world.is(*who, Being::Hunting) {
                    world.walk_to_item(*who, *item);
                }
                Value::None
            }
            (Builtin::SetHuntRoom, [Character(Some(who)), place]) => {
                let number = number_of_place(world, place).filter(|number| *number >= 0);
                if let Some(number) = number
                    && !world.is(*who, Being::Hunting)
                {
                    world.walk_to_room(*who, number);
                }
                Value::None
            }
            (Builtin::StopTracking, [Character(Some(who))]) => {
                world.stop_hunting(*who);
                Value::None
            }
            (Builtin::StopFighting, [Character(Some(who))]) => {
                world.forgive(*who);
                let enemy = world.enemy_of(*who);
                if let Some(enemy) = enemy.and_then(|enemy| self.moment.here(world, enemy)) {
                    world.forgive(enemy);
                }
                world.stop_fighting(*who);
                world.stop_opponents(*who);
                Value::None
            }
            (Builtin::SetWaitState, [Character(Some(who)), Number(pulses)]) => {
                world.wait(*who, *pulses);
                Value::None
            }
            // Those above do nothing for nobody, and give nothing.
            _ => Value::None,
        }
    }

    fn failed(&mut self, wrong: Wrong) -> ValueIn<W> {
        self.complain(wrong);
        Value::Number(MINUS_ONE)
    }

    fn middle(&mut self, text: &Text, from: i64, count: i64) -> ValueIn<W> {
        let (Ok(from), Ok(count)) = (usize::try_from(from), usize::try_from(count)) else {
            self.complain(Wrong::NegativePart);
            return Value::text(&b"<bad params>"[..]);
        };
        let end = from.checked_add(count);
        let part = end.and_then(|end| text.bytes().get(from..end));
        if let Some(part) = part {
            return Value::text(part);
        }
        self.complain(Wrong::BeyondTheEnd);
        Value::text(&b"<overflow>"[..])
    }

    /// What somebody wears comes before what they carry.
    fn has_item(&self, holder: &ValueHere<'_, W>, what: &ValueHere<'_, W>) -> ValueIn<W> {
        let world = &*self.world;
        let pile = match holder {
            Value::Character(Some(who)) => Pile::Carried(*who),
            Value::Room(Some(room)) => Pile::Floor(*room),
            _ => return Value::None,
        };
        // A number that no item has finds one that has no number.
        let kind = match what {
            Value::Number(number) => world.kind_with_number(*number as i32),
            _ => None,
        };
        let is_wanted = |item: &W::Item| {
            let Some(item) = self.moment.here(world, *item) else {
                return false;
            };
            match what {
                Value::Text(name) => {
                    is_named(name.bytes(), world.text_of_item(item, ItemText::Name))
                }
                _ => world.kind_of(item) == kind,
            }
        };
        if let Pile::Carried(who) = pile {
            let mut worn = (0..PLACES_TO_WEAR).filter_map(|place| world.worn_by(who, place));
            if let Some(item) = worn.find(is_wanted) {
                return Value::Item(Some(item));
            }
        }
        if let Value::Text(name) = what {
            return Value::Item(world.find_item_in(pile, name.bytes()));
        }
        let items = match pile {
            Pile::Carried(who) => world.carried_by(who),
            Pile::Floor(room) => world.floor_of(room),
        };
        Value::Item(items.into_iter().find(is_wanted))
    }

    fn name(&self, builtin: Builtin, thing: &ValueHere<'_, W>) -> Vec<u8> {
        let world = &*self.world;
        match thing {
            Value::Character(Some(who)) => {
                let who = *who;
                let name = || world.text_of(who, CharacterText::Name);
                let text = match builtin {
                    Builtin::GetName => name(),
                    Builtin::GetShort => world.text_of(who, CharacterText::Short),
                    Builtin::GetDesc => world.text_of(who, CharacterText::Description),
                    // Only players have a title.
                    Builtin::GetLong if world.is(who, Being::Monster) => {
                        world.text_of(who, CharacterText::Long)
                    }
                    Builtin::GetLong => world.text_of(who, CharacterText::Title),
                    Builtin::HsSh => Pronoun::He.of(world, who),
                    Builtin::HmHr => Pronoun::Him.of(world, who),
                    Builtin::HsHr => Pronoun::His.of(world, who),
                    _ => return ranked(world.rank_of(who), name()),
                };
                text.to_vec()
            }
            Value::Item(Some(item)) => {
                let text = |what| world.text_of_item(*item, what);
                match builtin {
                    Builtin::GetName => text(ItemText::Name).to_vec(),
                    Builtin::GetShort => text(ItemText::Short).to_vec(),
                    Builtin::GetLong => text(ItemText::Description).to_vec(),
                    _ => ranked(world.rank_of_item(*item), text(ItemText::Name)),
                }
            }
            Value::Room(Some(room)) => world.name_of_room(*room).to_vec(),
            _ => Vec::new(),
        }
    }

    fn flags(
        &mut self,
        thing: &ValueHere<'_, W>,
        which: &ValueHere<'_, W>,
        direction: Option<&ValueHere<'_, W>>,
    ) -> ValueIn<W> {
        let world = &*self.world;
        let number = match thing {
            Value::Character(Some(who)) => {
                chosen(&OF_A_CHARACTER, which).map(|what| world.number_of(*who, what))
            }
            Value::Item(Some(item)) => {
                chosen(&OF_AN_ITEM, which).map(|what| world.number_of_item(*item, what))
            }
            Value::Room(Some(room)) => match chosen(&OF_A_ROOM, which) {
                Ok(OfARoom::Flags) => Ok(world.flags_of_room(*room)),
                Ok(OfARoom::Door) => {
                    let direction = direction_in(direction);
                    let Some(place) = index_below(direction, DIRECTIONS) else {
                        self.complain(Wrong::NoDirection(direction));
                        return Value::None;
                    };
                    Ok(world.exit(*room, place).unwrap_or(MINUS_ONE))
                }
                Err(wrong) => Err(wrong),
            },
            _ => Ok(MINUS_ONE),
        };
        number.map_or_else(|wrong| self.failed(wrong), Value::Number)
    }

    fn set_flags(
        &mut self,
        thing: &ValueHere<'_, W>,
        which: &ValueHere<'_, W>,
        new: i64,
        direction: Option<&ValueHere<'_, W>>,
    ) -> ValueIn<W> {
        match thing {
            Value::Character(Some(who)) => match chosen(&OF_A_CHARACTER, which) {
                Ok(what) => self.set_number(*who, what, new),
                Err(wrong) => return self.not_set(which, wrong),
            },
            Value::Item(Some(item)) => match chosen(&OF_AN_ITEM, which) {
                Ok(ItemNumber::Wear) => {
                    let new = (new as i32).into();
                    self.world.put_flags_of_item(*item, ItemFlags::Wear, new);
                }
                Ok(_) => self.world.put_flags_of_item(*item, ItemFlags::Extra, new),
                Err(wrong) => return self.not_set(which, wrong),
            },
            Value::Room(Some(room)) => match chosen(&OF_A_ROOM, which) {
                Ok(OfARoom::Flags) => self.world.put_flags_of_room(*room, new),
                Ok(OfARoom::Door) => {
                    let direction = direction_in(direction);
                    match index_below(direction, DIRECTIONS) {
                        None => self.complain(Wrong::NoDirection(direction)),
                        Some(place) if self.world.exit(*room, place).is_none() => {
                            self.complain(Wrong::NoDoor(direction));
                        }
                        Some(place) => self.world.lead_exit(*room, place, new),
                    }
                }
                Err(wrong) => self.complain(wrong),
            },
            _ => {}
        }
        Value::None
    }

    /// A wrong name gives -1, and a wrong number nothing.
    fn not_set(&mut self, which: &ValueHere<'_, W>, wrong: Wrong) -> ValueIn<W> {
        let result = self.failed(wrong);
        if which.kind() == Kind::Text {
            result
        } else {
            Value::None
        }
    }

    /// The numbers that are kept lose the bits that they have no room for.
    fn set_number(&mut self, who: Here<W::Character>, what: CharacterNumber, new: i64) {
        let now = self.world.number_of(who, what);
        match what {
            CharacterNumber::Behaviour => {
                let new = self.without_owned(now, new, &OWNED_BEHAVIOUR);
                self.world.put_flags(who, CharacterFlags::Behaviour, new);
            }
            CharacterNumber::Settings => {
                self.world.put_flags(who, CharacterFlags::Settings, new);
            }
            CharacterNumber::Affections => {
                let new = self.without_owned(now, new, &OWNED_AFFECTIONS);
                self.world.put_flags(who, CharacterFlags::Affections, new);
            }
            CharacterNumber::MoreAffections => {
                self.world
                    .put_flags(who, CharacterFlags::MoreAffections, new);
            }
            CharacterNumber::Hit => {
                let position = self.world.number_of(who, CharacterNumber::Position);
                if position == Position::Dead.number().into() {
                    return;
                }
                let most = self.world.number_of(who, CharacterNumber::MostHit) as i32;
                let gets = Living::nearest(new, most);
                self.says_what_they_get("HP", new, gets.points().into());
                self.world.give_hit_points(who, gets);
            }
            CharacterNumber::Mana => {
                let most = self.world.number_of(who, CharacterNumber::MostMana);
                let gets = new.clamp(0, most.max(0));
                self.says_what_they_get("mana", new, gets);
                self.world.put_mana(who, gets as i16);
            }
            CharacterNumber::Home => {
                let room = i32::try_from(new).ok();
                match room.filter(|room| Field::Home.bounds().contains(room)) {
                    Some(room) => self.world.put_home(who, room),
                    None => self.complain(Wrong::NoHome(new)),
                }
            }
            CharacterNumber::Experience if new <= now => {
                let gets = new.max(now.min(0));
                self.says_what_they_get("experience", new, gets);
                self.world.lose_experience(who, now.abs_diff(gets));
            }
            _ => self.complain(Wrong::Fixed),
        }
    }

    /// The flags that a program asks for, but the `owned` ones as they are now.
    fn without_owned(&mut self, now: i64, asked: i64, owned: &[(i64, &'static str)]) -> i64 {
        let mut gets = asked;
        for (flag, name) in owned {
            if (now ^ asked) & flag != 0 {
                gets ^= flag;
                self.complain(Wrong::OwnedFlag(name));
            }
        }
        gets
    }

    fn says_what_they_get(&mut self, what: &'static str, asked: i64, gets: i64) {
        if gets != asked {
            self.complain(Wrong::TooMuchOrLittle { what, asked, gets });
        }
    }

    fn set_name(&mut self, builtin: Builtin, thing: &ValueHere<'_, W>, text: &[u8]) {
        match thing {
            Value::Character(Some(who)) => match builtin {
                Builtin::SetName if self.world.is(*who, Being::Player) => {
                    self.complain(Wrong::OnAPlayer);
                }
                Builtin::SetName => self.world.describe(*who, Description::Name, text),
                Builtin::SetShort => self.world.describe(*who, Description::Short, text),
                Builtin::SetLong => {
                    let text = [text, LINE_END].concat();
                    self.world.describe(*who, Description::Long, &text);
                }
                _ => {
                    let text = [text, LINE_END].concat();
                    self.world.describe(*who, Description::Close, &text);
                }
            },
            Value::Item(Some(item)) => {
                let what = match builtin {
                    Builtin::SetName => ItemText::Name,
                    Builtin::SetShort => ItemText::Short,
                    _ => ItemText::Description,
                };
                self.world.describe_item(*item, what, text);
            }
            Value::Room(Some(room)) => self.world.name_room(*room, text),
            _ => {}
        }
    }

    /// If one of those who should not read it is nobody, everybody does.
    fn tell_room(&mut self, text: &Text, place: &ValueHere<'_, W>, but: &[ValueHere<'_, W>]) {
        let mut left_out = [None; 2];
        for (left_out, who) in left_out.iter_mut().zip(but) {
            if let Value::Character(who) = who {
                *left_out = *who;
            }
        }
        if left_out.iter().flatten().count() < but.len() {
            left_out = [None; 2];
        }
        let number = number_of_place(self.world, place).unwrap_or(MINUS_ONE);
        // Only this one looks whether there can be such a room.
        if but.is_empty() && number < 0 {
            return;
        }
        for text in [text.bytes(), LINE_END] {
            self.world.tell_room(number as i32, text, left_out);
        }
    }
}

fn fallback<C, I, R>(what: Fallback) -> Value<C, I, R> {
    match what {
        Fallback::Nothing => Value::None,
        Fallback::MinusOne => Value::Number(MINUS_ONE),
        Fallback::Text(text) => Value::Text(text.as_bytes().into()),
        Fallback::NoCharacter => Value::Character(None),
        Fallback::NoItem => Value::Item(None),
    }
}

/// Who or what a value is, for its variables.
fn owner<C: Copy, I: Copy, R: Copy>(thing: &Value<C, I, R>) -> Option<Owner<C, I, R>> {
    match thing {
        Value::Character(who) => who.map(Owner::Character),
        Value::Item(item) => item.map(Owner::Item),
        Value::Room(room) => room.map(Owner::Room),
        _ => None,
    }
}

/// A direction as `GetFlags` and `SetFlags` take it: without one, north, and anything that is
/// neither a number nor a text is none.
fn direction_in<C, I, R>(value: Option<&Value<C, I, R>>) -> i64
where
    Value<C, I, R>: Clone,
{
    match value {
        None | Some(Value::None) => 0,
        Some(Value::Number(number)) => *number,
        Some(Value::Text(text)) => i64::from(!text.bytes().is_empty()),
        Some(Value::Character(None) | Value::Item(None) | Value::Room(None)) => 0,
        Some(_) => MINUS_ONE,
    }
}

fn ranked(rank: i64, name: &[u8]) -> Vec<u8> {
    [rank.to_string().as_bytes(), b".", first_letters(name)].concat()
}
