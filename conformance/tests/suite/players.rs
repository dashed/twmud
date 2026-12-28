//! A player who logs in, is saved and leaves, in the C++ server and in `game::player`.

use std::collections::BTreeSet;
use std::fs;

use conformance::arrivals::{alone, arrival};
use conformance::compile::{Build, driver};
use conformance::counts::{Counts, Who};
use conformance::disk::Files as OnADisk;
use conformance::mail::{Gone, leaves};
use conformance::playable::{character, characters, item, named, plain_character};
use conformance::players::lines;
use conformance::save::{Affect, Object, Save};
use conformance::saved::{Server, plain};
use conformance::server;
use conformance::spock::{agrees, differs, refuses};
use conformance::world::{parts, shipped, shipped_items};
use ephyra::Source;
use game::calendar::UnixTime;
use game::effects::change::Flags;
use game::effects::saved::Lost;
use game::gods::Field;
use game::leaving::{self, Leaver};
use game::player::{self, Adjustment, Entered, ToWrite, away, enter, save};
use game::save::FileName;
use game::session::Name;
use game::skills::Skill;
use game::world::flags::AffectFlags;
use game::world::live::money::Purse;
use game::world::live::{CannotLeave, CharacterId, Guild, Things, World};
use game::world::number::{ItemNumber, MonsterNumber, RoomNumber};
use game::world::text::Text;

use crate::saved::{LEFT, NAME, damage, damaged};
use crate::world::live::Lowest;
use crate::{cover, reaches, spock_test};

mod bodies;
mod hours;
mod levels;
mod rename;
mod rent;

use hours::Street;

/// A pile of coins: `ITEM_MONEY` in structs.h.
const MONEY: u8 = 20;

/// The numbers of the guilds that there are. All others are closed, or were never founded.
const GUILDS: [i32; 5] = [1, 2, 7, 9, 25];

/// Two logins, in both servers, from the same file: what is in the game after each login and after a
/// save, in every field, and every byte that is written by the save and when they leave. As the bytes
/// are the same, each server reads what the other wrote.
struct Both {
    files: server::World,
    server: Server,
    /// Nobody and nothing is in it between two cases.
    world: World,
}

impl Both {
    fn start() -> Both {
        let files_of_server = server::World::new("saved");
        let mut server = Server::start(&files_of_server, Build::Normal);
        let mut world = World::new(shipped_items(&[RoomNumber::PORTAL]));
        for guild in GUILDS {
            assert!(server.found(guild));
            world.found_guild(Guild::from_number(guild).unwrap(), Text::default());
        }
        Both {
            files: files_of_server,
            server,
            world,
        }
    }

    /// What the first login changed. Nothing if the file is refused.
    fn compare(&mut self, first: &[u8]) -> Option<Vec<Adjustment>> {
        let (mut file, _) = game::save::read(first).ok()?.accept_losses();
        // Whoever has less than nothing comes into the Rust server as if they had nothing.
        let mut paid = plain(file.save());
        let piles = paid.objects.iter_mut().filter(|o| o.type_flag == MONEY);
        let piles = piles.map(|pile| &mut pile.value[0]);
        let mut owes = false;
        for gold in piles.chain([&mut paid.points.gold, &mut paid.points.bank]) {
            owes |= *gold < 0;
            *gold = (*gold).max(0);
        }
        cover(owes, "in debt");
        if owes {
            fs::write(self.files.save_path(NAME), paid.encode()).unwrap();
        } else {
            fs::write(self.files.save_path(NAME), first).unwrap();
        }
        let mut adjustments = None;
        for (cycle, time) in [LEFT.1, LEFT.1 + 1_000].into_iter().enumerate() {
            let (alone, away) = player::as_if_here(file.save());
            let entered = enter(
                &mut parts(&mut self.world, &mut Lowest),
                arrival(NAME.as_bytes()),
                file,
            );
            let Entered {
                who,
                room,
                adjustments: now,
                ..
            } = entered;
            assert!(cycle > 0 || now.contains(&Adjustment::Debt) == owes);
            let abilities = [alone.abilities_of(away), self.world.abilities_of(who)];
            assert_eq!(abilities[0], abilities[1], "as they looked before");
            adjustments.get_or_insert(now);
            let there = self.server.login(NAME).unwrap();
            self.is_same(there, (who, room), &format!("login {cycle}"));

            let there = self.server.save(LEFT.0, time).unwrap();
            let saved = save(&mut self.world, who, LEFT.0, time.into()).unwrap();
            self.is_same(there, (who, room), &format!("save {cycle}"));
            self.is_written(&saved.save, &format!("save {cycle}"));

            assert_eq!(self.server.leave(LEFT.0, time).unwrap(), ["left"]);
            let Gone { saved, left } = leaves(&mut self.world, who, LEFT.0, time.into());
            assert_eq!((left.followers, left.rider), (vec![], None));
            assert_eq!(left.ends.attackers(), []);
            self.is_written(&saved.save, &format!("leaving {cycle}"));
            assert_eq!(
                self.world.characters().count() + self.world.items().count(),
                0
            );
            assert_eq!(self.world.check(), Vec::<String>::new());
            let written = game::save::read(&saved.save.to_bytes().unwrap()).unwrap();
            file = written.exact().expect("all of it is read again");
        }
        adjustments
    }

    fn is_same(&self, there: Vec<String>, (who, room): (CharacterId, i32), when: &str) {
        let here = lines(&self.world, who, room);
        assert_eq!(first_other(&there[1..], &here), None, "{when}");
    }

    fn is_written(&self, save: &ToWrite, when: &str) {
        let there = fs::read(self.files.save_path(NAME)).unwrap();
        let here = save.to_bytes().unwrap();
        if there != here {
            let fields = |file| format!("{:#?}", Save::decode(file));
            let (there, here) = (fields(&there), fields(&here));
            let other = there.lines().zip(here.lines()).enumerate();
            let other = other.filter(|(_, (there, here))| there != here);
            panic!("{when}: {:?}", other.take(9).collect::<Vec<_>>());
        }
    }

    /// How many items of this kind each server believes to exist.
    fn count(&mut self, kind: i32) -> (i32, i32) {
        let here = self.world.item_count(ItemNumber(kind));
        (self.server.count(kind), here.unwrap().all())
    }

    fn stop(self) {
        drop(self.server);
        self.files.delete();
    }
}

#[test]
fn a_player_enters_and_leaves_as_in_the_cpp_server() {
    let mut both = Both::start();
    let outcomes = [
        "refused",
        "changed at the login",
        "as in the save",
        "in debt",
    ];
    reaches(&outcomes, 300, damaged(), |(save, change)| {
        let adjustments = both.compare(&damage(&named(save, NAME), change));
        cover(adjustments.is_none(), "refused");
        cover(
            adjustments.as_ref().is_some_and(|all| all.is_empty()),
            "as in the save",
        );
        cover(
            adjustments.is_some_and(|all| !all.is_empty()),
            "changed at the login",
        );
    });
    both.stop();
}

/// A god could give them more, before patch 0247.
#[test]
fn nobody_comes_with_more_hit_points_than_a_god_can_set() {
    let mut both = Both::start();
    let most = *Field::MostHitPoints.bounds().end();
    assert_eq!(*Field::HitPoints.bounds().end(), most);
    for hits in [most, most + 1, i32::MAX] {
        let mut save = plain_character(NAME);
        (save.points.hit, save.points.max_hit) = (hits, hits);
        let adjustments = both.compare(&save.encode()).unwrap();
        assert_eq!(adjustments.contains(&Adjustment::HitPoints), hits > most);
        let next = Save::decode(&fs::read(both.files.save_path(NAME)).unwrap()).unwrap();
        assert_eq!(next.points.max_hit, most, "{hits}");
    }
    both.stop();
}

/// Names that a file of [`NAME`] can have inside, and how its owner is called then: as in the file if
/// only its letters are capital or not, and else after the file.
const INSIDE: [(&[u8], &[u8]); 9] = [
    (b"propsaved", b"propsaved"),
    (b"PropSaved", b"PropSaved"),
    (b"propsaved\0other", b"propsaved"),
    (b"propsave", b"Propsaved"),
    (b"propsaved2", b"Propsaved"),
    (b"propsaved ", b"Propsaved"),
    (b"other", b"Propsaved"),
    (b"\xf0ropsaved", b"Propsaved"),
    (b"", b"Propsaved"),
];

/// Whose a save is, the name of its file says, and not the one inside: so it is in the C++ server
/// since patch 0178. The next save has the name of the file inside, and that of whoever has the
/// other name stays as it is. Whoever brings them in is told of the name.
#[test]
fn whoever_comes_in_is_called_after_the_file() {
    let mut both = Both::start();
    let others = [&b"propsave"[..], b"other"].map(|name| {
        let name = str::from_utf8(name).unwrap();
        let (path, save) = (both.files.save_path(name), plain_character(name).encode());
        fs::write(&path, &save).unwrap();
        (path, save)
    });
    for (inside, called) in INSIDE {
        let mut save = plain_character(NAME);
        save.name = inside.to_vec();
        let adjustments = both.compare(&save.encode()).unwrap();
        let is_told = |it: &Adjustment| matches!(it, Adjustment::Name(_));
        let is_another = called == b"Propsaved";
        let when = inside.escape_ascii();
        assert_eq!(adjustments.iter().any(is_told), is_another, "{when}");
        let next = Save::decode(&fs::read(both.files.save_path(NAME)).unwrap()).unwrap();
        assert_eq!(next.name, called, "{}", inside.escape_ascii());
        for (path, save) in &others {
            assert!(fs::read(path).unwrap() == *save, "{}", path.display());
        }
    }
    both.stop();
}

/// One of each kind that an effect or an item can change: strength, an ability, the sex, the age, a
/// number of 16 bits and one of 32, all saving throws, both numbers of the dice, flags of each word
/// and what somebody resists, a skill, the guild, nothing but flags, and what nobody knows. That each of
/// the others does the same is proved: `equal::change`.
const CHANGES: [u8; 18] = [
    0, 1, 2, 6, 9, 13, 14, 25, 26, 29, 32, 41, 44, 48, 49, 100, 128, 255,
];

/// Generated characters hardly ever meet each entry of a table, so here is each of them: people of each
/// race and dexterity, and each place to wear something. And here is what an effect and an item change,
/// by a little and by more than there is room for, on a strength of 18 and on people of each sex.
#[test]
fn each_table_is_that_of_the_cpp_server() {
    let mut both = Both::start();
    let mut same = |change: &dyn Fn(&mut Save)| {
        let mut save = plain_character(NAME);
        change(&mut save);
        both.compare(&save.encode()).unwrap()
    };
    for to in CHANGES {
        for by in [-3, 200, i32::MIN] {
            same(&|save| {
                save.abilities[..2].copy_from_slice(&[18, 40]);
                save.sex = (by & 1) as u8 + 1;
                save.skills = vec![(20, 1); 490];
                let effect = |duration, modifier| Affect {
                    kind: 7,
                    duration,
                    modifier,
                    location: to,
                    bitvector: by | 0x40,
                };
                save.guild = 7;
                save.affects = vec![effect(3, by), effect(0, 5), effect(-1, 9)];
            });
            same(&|save| {
                save.abilities[..2].copy_from_slice(&[17, 0]);
                save.guild = 7;
                save.objects = vec![item(1, 5), item(2, 6)];
                save.objects[0].affects[1] = (i16::from(to as i8), by);
                save.objects[1].affects[4] = (i16::from(to as i8) + 256, by / 2);
            });
        }
    }
    for race in -1..=127 {
        // Once so that what the race gives shows, and once with an item that gives everything.
        same(&|save| save.race = race);
        same(&|save| {
            (save.race, save.abilities[4]) = (race, 25);
            save.objects = vec![item(1, 1)];
            // All the flags that a race can give.
            save.objects[0].affects[0] = (29, -1);
            save.objects[0].affects[1] = (48, -1);
        });
    }
    for dexterity in (0..=30).chain([127, 128, 255]) {
        for trust in [0, 1, 11, 200] {
            same(&|save| (save.abilities[4], save.trust) = (dexterity, trust));
        }
    }
    for position in -2..=20 {
        for kind in [0, 5, 9, 10] {
            same(&|save| {
                save.objects = vec![item(1, position), item(2, position), item(3, -1)];
                save.objects
                    .iter_mut()
                    .for_each(|item| item.type_flag = kind);
            });
        }
    }
    both.stop();
}

/// A damaged save can have any number for the spell of an effect, and for what it changes. What no
/// table knows is lost, in both servers, and nothing else. So for each number of a spell with places
/// at both ends of the list and behind it, and for each place with spells at both ends of the table.
#[test]
fn an_effect_that_no_table_knows_is_lost() {
    let mut both = Both::start();
    let kinds = (-2..=500).chain([i16::MIN, 256 + 1, 512 + 1, i16::MAX]);
    let by_kind = kinds.flat_map(|kind| [0, 1, 78, 79, 128, 255].map(|place| (kind, place)));
    let by_place = (0..=255).flat_map(|place| [1, 365].map(|kind| (kind, place)));
    let all: BTreeSet<_> = by_kind.chain(by_place).collect();
    let all: Vec<_> = all.into_iter().collect();
    let (mut stay, mut unknown) = (0, 0);
    for some in all.chunks(40) {
        let mut save = plain_character(NAME);
        let effects = some.iter().enumerate();
        let effects = effects.map(|(n, &(kind, location))| Affect {
            kind,
            duration: n as i16 + 1,
            modifier: n as i32 - 20,
            location,
            bitvector: 1 << (n % 31),
        });
        save.affects = effects.collect();
        // Whether there is such a spell does not matter when its last hour had begun.
        let over = [1, -1].map(|kind| Affect {
            kind,
            ..Affect::default()
        });
        save.affects.extend(over);
        let changed = both.compare(&save.encode()).unwrap();
        let lost = |why: fn(&Lost) -> bool| {
            let effects = changed.iter().filter(|what| match what {
                Adjustment::Effect(lost) => why(lost),
                _ => false,
            });
            effects.count()
        };
        assert_eq!(lost(|why| matches!(why, Lost::Over { .. })), 2);
        unknown += lost(|why| matches!(why, Lost::Unknown(_)));
        let there = Save::decode(&fs::read(both.files.save_path(NAME)).unwrap());
        stay += there.unwrap().affects.len();
    }
    // All spells and skills at three of the 79 places, and two of them at each.
    assert_eq!(stay, Skill::ALL.len() * 3 + 2 * 76);
    assert_eq!(unknown, all.len() - stay);
    both.stop();
}

/// `APPLY_GUILD` in structs.h. It says in what guild somebody seems to be.
const SHOWS_A_GUILD: u8 = 44;

/// Whatever somebody has on them that shows a guild, a save has their own one. So it is in the C++
/// server since patch 0160. Before, a login could take them out of it, or put them into another.
#[test]
fn what_shows_a_guild_changes_none() {
    let mut both = Both::start();
    let some: [&[i32]; 4] = [&[], &[0], &[9], &[9, 8]];
    for case in 0..32 {
        let (own, effects, items) = ([0, 7][case / 16], some[case / 4 % 4], some[case % 4]);
        let mut save = plain_character(NAME);
        save.guild = own;
        let effect = |&modifier| Affect {
            kind: 7,
            duration: 3,
            modifier,
            location: SHOWS_A_GUILD,
            bitvector: 0,
        };
        save.affects = effects.iter().map(effect).collect();
        save.objects = vec![item(1, 5), item(2, 6)];
        save.objects.truncate(items.len());
        for (object, guild) in save.objects.iter_mut().zip(items) {
            object.affects[0] = (SHOWS_A_GUILD.into(), *guild);
        }
        both.compare(&save.encode()).unwrap();
        let there = Save::decode(&fs::read(both.files.save_path(NAME)).unwrap());
        assert_eq!(there.unwrap().guild, own, "{effects:?} {items:?}");
    }
    both.stop();
}

/// A save has two numbers of a guild. The one that the commands of the guilds write says in which guild
/// somebody is, whatever the older one says.
#[test]
fn whoever_comes_is_in_the_guild_of_their_papers() {
    const OLDER: [u8; 5] = [0, 1, 2, 9, 255];
    const PAPERS: [i32; 10] = [0, 1, 2, 7, 8, 25, 26, -1, i32::MAX, i32::MIN];
    let mut both = Both::start();
    let mut are_in_one = 0;
    for (older, number) in OLDER
        .into_iter()
        .flat_map(|one| PAPERS.map(|other| (one, other)))
    {
        let mut save = plain_character(NAME);
        (save.guild, save.guild_info) = (older, [number, 1, 0]);
        // It compares the guild after each login.
        both.compare(&save.encode()).unwrap();
        // They keep the number, also that of a guild that there is not.
        let there = Save::decode(&fs::read(both.files.save_path(NAME)).unwrap());
        assert_eq!(there.unwrap().guild_info[0], number);
        are_in_one += usize::from(GUILDS.contains(&number));
    }
    assert_eq!(are_in_one, 4 * OLDER.len());
    for number in -1..=300 {
        let can_be = both.server.found(number);
        assert_eq!(Guild::from_number(number).is_some(), can_be, "{number}");
    }
    both.stop();
}

/// An alias in a damaged file can lack its word or its line, or have one that ends before it
/// begins. It is none then, from the first login on, and the others stay.
#[test]
fn an_alias_has_a_word_and_a_line() {
    let mut both = Both::start();
    let texts: [&[u8]; 5] = [b"", b"\0", b"\0look", b"!", b"l"];
    for word in texts {
        for line in texts {
            let mut save = plain_character(NAME);
            let other = |word: &[u8]| (word.to_vec(), b"north".to_vec());
            save.aliases = vec![other(b"n"), (word.to_vec(), line.to_vec()), other(b"m")];
            let file = save.encode();
            both.compare(&file).unwrap();
            let reading = game::save::read(&file).unwrap();
            let is_one = word == b"l" && (line == b"l" || line == b"!");
            let kept = reading.save().aliases.iter().count();
            assert_eq!(kept, 2 + usize::from(is_one));
        }
    }
    both.stop();
}

/// An item can be without any of its texts, and stays so. `getobject` has other words for that
/// case, but no text is ever missing for it, only empty.
#[test]
fn an_item_without_a_name_gets_none() {
    let mut both = Both::start();
    let texts: [&[u8]; 3] = [b"", b"\0", b"\0cup"];
    for missing in 0..16 {
        for text in texts {
            let mut save = plain_character(NAME);
            save.objects = vec![item(1, -1), item(2, 5)];
            for item in &mut save.objects {
                let all = [
                    &mut item.name,
                    &mut item.short,
                    &mut item.description,
                    &mut item.action,
                ];
                for (n, one) in all.into_iter().enumerate() {
                    if missing & (1 << n) != 0 {
                        *one = text.to_vec();
                    }
                }
            }
            both.compare(&save.encode()).unwrap();
        }
    }
    both.stop();
}

/// The number of an item stays, whether the world has such a kind or not, and up to the highest that
/// 16 bits have room for. The last is that of an item of no kind.
#[test]
fn an_item_keeps_any_number() {
    let mut both = Both::start();
    let mut save = plain_character(NAME);
    let numbers = [
        0, 1, 3_001, 32_767, 32_768, 36_002, 40_001, 40_002, 65_534, 65_535,
    ];
    for number in numbers.map(|number: u16| number as i16) {
        save.objects.push(item(1, -1));
        save.objects.last_mut().unwrap().vnum = number;
    }
    both.compare(&save.encode()).unwrap();
    both.stop();
}

/// A container for drinks weighs what its kind does and what is in it, however heavy it had got when it was
/// saved. What is no such container, or of a kind that is none, weighs what the save says.
#[test]
fn a_cup_from_an_old_save_is_light_again() {
    let mut both = Both::start();
    // Two bottles and two barrels, and something that holds nothing.
    for number in [3_001, 3_675, 505, 6_013, 3_022] {
        let mut save = plain_character(NAME);
        for type_flag in [17, 9] {
            for contents in [-20, 0, 1, 8, 50, 30_000] {
                for weight in [1, 400] {
                    save.objects.push(Object {
                        vnum: number,
                        type_flag,
                        value: [50, contents, 0, 0],
                        weight,
                        ..item(1, -1)
                    });
                }
            }
        }
        both.compare(&save.encode()).unwrap();
    }
    both.stop();
}

/// What needs two hands, what shoots, and what is in neither hand.
#[test]
fn hands_hold_what_they_can() {
    let mut both = Both::start();
    let kinds = |n: usize, item: &mut Object| match n {
        0 => (),
        1 => item.extra_flags = 1 << 29,
        2 => item.wear_flags = 1,
        3 => (item.type_flag, item.value[3]) = (5, 12),
        _ => (item.type_flag, item.value[3], item.wear_flags) = (5, 12, 1),
    };
    for (wielded, held) in (0..5).flat_map(|wielded| (0..5).map(move |held| (wielded, held))) {
        for positions in [[16, 17], [17, 16], [16, 16], [17, 17], [18, 17]] {
            let mut save = plain_character(NAME);
            save.objects = vec![item(1, -1), item(2, positions[0]), item(3, positions[1])];
            kinds(wielded, &mut save.objects[1]);
            kinds(held, &mut save.objects[2]);
            both.compare(&save.encode()).unwrap();
        }
    }
    both.stop();
}

/// Each skill, known better than anybody can, by those of each class at each level that matters.
#[test]
fn skills_are_those_of_the_classes() {
    let mut both = Both::start();
    for class in 0..12 {
        for level in [1, 10, 25, 50, 60] {
            for (bits, trust) in [(1 << class, 0), (512, 0), (1024, 0), (1, 5)] {
                let mut save = plain_character(NAME);
                (save.level, save.max_level) = ([0; 16], [0; 16]);
                let of = if level == 25 {
                    &mut save.max_level
                } else {
                    &mut save.level
                };
                of[class] = level;
                (save.class, save.trust) = (bits, trust);
                save.skills = (0..490).map(|n| (88 + (n % 11) as u8, 0)).collect();
                both.compare(&save.encode()).unwrap();
            }
        }
    }
    both.stop();
}

/// What a login and a save change of a character that has nothing wrong with it, and why. Anything
/// else is drift, even if the C++ server had the same.
const UPDATED: [(&str, &str); 3] = [
    ("logon", "the time of the save"),
    ("played", "grows by the time since the last save"),
    ("armor", "worked out from the dexterity at each login"),
];

/// One login turns the effects and the items round and changes nothing else but [`UPDATED`], and a
/// second one turns them back.
#[test]
fn two_logins_change_only_what_they_should() {
    let mut both = Both::start();
    for seed in 0..300 {
        let before = named(character(&mut Source::new(seed, 30)), NAME);
        let mut login = |save: &Save, at: i32| {
            let file = game::save::read(&save.encode()).unwrap().exact().unwrap();
            let entered = enter(
                &mut parts(&mut both.world, &mut Lowest),
                arrival(NAME.as_bytes()),
                file,
            );
            let Entered {
                who,
                room,
                adjustments,
                ..
            } = entered;
            assert_eq!(room, save.in_room, "of {seed}");
            assert_eq!(adjustments, [], "of {seed}");
            let left = leaves(&mut both.world, who, save.in_room, at.into());
            assert_eq!(left.saved.lost, 0);
            plain(left.saved.save.save())
        };
        let once = login(&before, before.logon + 100);
        let twice = login(&once, before.logon + 250);

        let turned: Vec<_> = before.affects.iter().rev().cloned().collect();
        assert_eq!(once.affects, turned, "of {seed}");
        assert_eq!(once.items(), before.items(), "of {seed}");
        let without_lists = |save: &Save| Save {
            objects: Vec::new(),
            affects: Vec::new(),
            ..save.clone()
        };
        let is_as_before = |before: &Save, after: &Save, online: i32| {
            assert_eq!(after.logon, before.logon + online, "of {seed}");
            assert_eq!(after.played, before.played + online, "of {seed}");
            let is_drift = |field: &str| {
                let name = field.strip_suffix("#0");
                !UPDATED.iter().any(|(updated, _)| name == Some(updated))
            };
            let mut changed = before.differences(after);
            changed.retain(|(field, ..)| is_drift(field));
            assert!(changed.is_empty(), "of {seed}: {changed:?}");
        };
        is_as_before(&without_lists(&before), &without_lists(&once), 100);
        is_as_before(&before, &twice, 250);
        assert_eq!(twice.points.armor, once.points.armor);
    }
    both.stop();
}

/// What costs less than nothing to keep is in no save, and neither is what is in it, however deep.
/// What is beside it stays, in its order.
#[test]
fn what_no_save_keeps_is_lost_with_all_in_it() {
    let mut both = Both::start();
    for unkept in 0..32 {
        let mut save = plain_character(NAME);
        save.objects = vec![
            item(1, 5),
            item(2, -1),
            item(3, -1),
            item(4, -1),
            item(5, -1),
        ];
        // The third is in the second, and the fourth in the third.
        save.objects[2].owner = 2;
        save.objects[3].owner = 3;
        for (n, item) in save.objects.iter_mut().enumerate() {
            item.cost_per_day = if unkept & (1 << n) != 0 { -1 } else { 0 };
        }
        both.compare(&save.encode()).unwrap();
        let first = fs::read(both.files.save_path(NAME)).unwrap();
        let kept = Save::decode(&first).unwrap().objects.len();
        let is_kept = |n: usize| usize::from(unkept & (1 << n) == 0);
        let inside = is_kept(1) * (1 + is_kept(2) * (1 + is_kept(3)));
        assert_eq!(kept, is_kept(0) + inside + is_kept(4));
    }
    both.stop();
}

/// Something can take a flag away that a spell still gives. A save has the server take all spells off
/// and put them on again, so the flag is back after it, though they play on.
#[test]
fn a_save_gives_back_a_flag() {
    const SHOWN: i32 = 1 << 1 | 1 << 3; // AFF_INVISIBLE, AFF_DETECT_INVISIBLE
    const FLAGS: u64 = SHOWN as u64;
    let mut both = Both::start();
    let mut save = plain_character(NAME);
    save.affects = vec![Affect {
        kind: 29,
        duration: 9,
        modifier: 0,
        location: 0,
        bitvector: SHOWN,
    }];
    fs::write(both.files.save_path(NAME), save.encode()).unwrap();
    let file = game::save::read(&save.encode()).unwrap().exact().unwrap();
    let entered = enter(
        &mut parts(&mut both.world, &mut Lowest),
        arrival(NAME.as_bytes()),
        file,
    );
    let Entered { who, room, .. } = entered;
    let is = (who, room);
    let has = |both: &Both| both.world.flags_of(who).unwrap().affected.0 & FLAGS;
    let there = both.server.login(NAME).unwrap();
    both.is_same(there, is, "login");
    assert_eq!(has(&both), FLAGS);

    let there = both.server.clear(SHOWN).unwrap();
    let mut effects = both.world.effects_mut(who).unwrap();
    effects.clear(Flags {
        affected: AffectFlags(FLAGS),
        ..Flags::default()
    });
    both.is_same(there, is, "without the flags");
    assert_eq!(has(&both), 0);

    let there = both.server.save(LEFT.0, LEFT.1).unwrap();
    let saved = save_of(&mut both, who);
    both.is_same(there, is, "after the save");
    both.is_written(&saved, "the save");
    assert_eq!(has(&both), FLAGS);
    both.stop();
}

/// A pile in a save that has less than no coins has none in the game, and whoever brings it is told.
#[test]
fn a_pile_that_owes_is_told() {
    let mut both = Both::start();
    for (coins, there) in [(-5, 0), (5, 5)] {
        let mut save = plain_character(NAME);
        save.objects = vec![item(1, -1)];
        save.objects[0].type_flag = MONEY;
        save.objects[0].value[0] = coins;
        let (file, _) = game::save::read(&save.encode()).unwrap().accept_losses();
        let entered = enter(
            &mut parts(&mut both.world, &mut Lowest),
            arrival(NAME.as_bytes()),
            file,
        );
        let Entered {
            who, adjustments, ..
        } = entered;
        assert_eq!(adjustments.contains(&Adjustment::Debt), coins < 0);
        let pile = both.world.belongings(who)[0];
        assert_eq!(both.world.gold_in(Purse::Pile(pile)), Some(there));
        leaves(&mut both.world, who, LEFT.0, LEFT.1.into());
    }
    both.stop();
}

/// Whatever names a monster cannot name a player, so no save becomes that of somebody else by it.
#[test]
fn nothing_that_names_a_monster_names_a_player() {
    let mut both = Both::start();
    let file = game::save::read(&plain_character(NAME).encode()).unwrap();
    let file = file.exact().unwrap();
    let entered = enter(
        &mut parts(&mut both.world, &mut Lowest),
        arrival(NAME.as_bytes()),
        file,
    );
    let who = entered.who;
    assert!(!both.world.name_monster(who, Text::from(&b"another"[..])));
    let name = both.world.name_of(who).unwrap();
    assert!(name.eq_ignore_ascii_case(NAME.as_bytes()));
    let saved = save_of(&mut both, who);
    let written = saved.save().character.names.name.as_bytes();
    assert_eq!(written, plain_character(NAME).name);
    both.stop();
}

/// A god gives a player the name of somebody else, who keeps it, and then one that is free. Both
/// servers have the same character then, and the same files, each at once and after the next save.
#[test]
fn a_new_name_is_the_same_in_both_servers() {
    const TAKEN: &str = "proptaken";
    const FREE: &str = "APropFree";
    let mut both = Both::start();
    let file = |name: &str| FileName::of(name.as_bytes()).unwrap();
    let [taken, free, old] = [TAKEN, FREE, NAME].map(file);
    use conformance::disk::Folder;
    use ephyra::gens;
    use rename::{contents, letter};

    for name in [&old, &free] {
        fs::create_dir_all(both.files.lib().join("mail").join(name.letter())).unwrap();
    }
    let setup = (characters(), gens::bool(), gens::bool(), gens::bool());
    let cases = [
        "has another name",
        "takes letters",
        "leaves none",
        "a restart",
        "the folder is missing",
    ];
    reaches(&cases, 60, setup, |(save, incoming, stale, interrupt)| {
        let dir = conformance::scratch("name-change");
        let ours = Folder(dir.join("lib"));
        let paths = |name: &FileName| {
            [
                (both.files.save_path(name.as_str()), ours.save(name).name),
                (
                    both.files.lib().join(game::mail::file_name(name)),
                    ours.0.join(name.mail()),
                ),
            ]
        };
        for name in [&old, &free, &taken] {
            for (_, file) in paths(name) {
                fs::create_dir_all(file.parent().unwrap()).unwrap();
            }
        }
        for name in [NAME, TAKEN] {
            let bytes = named(save.clone(), name).encode();
            fs::write(ours.save(&file(name)).name, bytes).unwrap();
        }
        if incoming {
            fs::write(ours.0.join(old.mail()), letter(&old, 1)).unwrap();
        }
        if stale {
            fs::write(ours.0.join(free.mail()), letter(&free, 2)).unwrap();
        }
        for name in [&old, &free, &taken] {
            for (file, mine) in paths(name) {
                if let Some(bytes) = contents(&mine) {
                    fs::write(file, bytes).unwrap();
                } else if file.try_exists().unwrap() {
                    fs::remove_file(file).unwrap();
                }
            }
        }
        let are_there = |when: &str| {
            for name in [&taken, &free, &old] {
                for (file, mine) in paths(name) {
                    assert!(contents(&file) == contents(&mine), "{when}: {name:?}");
                }
            }
        };
        let bytes = fs::read(ours.save(&old).name).unwrap();
        let (save, _) = game::save::read(&bytes).unwrap().accept_losses();
        let (mut sessions, arrival) = alone(NAME.as_bytes());
        let entered = enter(&mut parts(&mut both.world, &mut Lowest), arrival, save);
        let (who, room) = (entered.who, entered.room);
        both.server.login(NAME).unwrap();
        assert!(both.world.known().has(NAME.as_bytes()));
        // The same name moves no file, but comes off the lists until saved again.
        for (new, expected) in [
            (TAKEN, "refused"),
            (NAME, "done"),
            (FREE, "done"),
            ("APROPFREE", "done"),
        ] {
            use game::world::live::{Place, Remains};

            let mut there = both.server.rename(new).unwrap();
            let owner = Text::from(both.world.name_of(who).unwrap());
            let bodies = [
                (owner.clone(), None),
                (owner.clone(), Some(MonsterNumber(1))),
                (Text::from("PropElse"), None),
            ]
            .map(|(of, kind)| {
                let mut one = conformance::places::blank(ItemNumber::NONE);
                one.name = Text::from("corpse marker");
                one.kind = game::world::code::ItemKind::Container.into();
                one.values[2] = 1;
                one.remains = Some(Remains {
                    name: Some(of),
                    kind,
                    level: 1,
                });
                both.world.add_item(one, Place::Carried(who)).unwrap()
            });
            assert_eq!(there[0], expected);
            let moves = |from: &FileName, to: &FileName| rename::change(&ours, from, to, interrupt);
            let renamed = both
                .world
                .rename_player(who, new.as_bytes(), &mut sessions, moves);
            assert_eq!(renamed.is_ok(), expected == "done", "{renamed:?}");
            if renamed.is_ok() {
                assert!(!both.world.known().has(owner.as_bytes()));
            }
            for id in bodies {
                let body = both.world.remove_item(id).unwrap();
                let owner = body.remains.as_ref().unwrap().name.as_ref().unwrap();
                assert_eq!(there.remove(1), format!("{}\t{owner}", body.name));
            }
            both.is_same(there, (who, room), expected);
            are_there(expected);
        }
        let (bodies, new) = (sessions.bodies(), Name::saved(FREE.as_bytes().to_vec()));
        assert_eq!(bodies, [(&new, None)]);
        assert!(!both.world.known().has(NAME.as_bytes()));

        assert_eq!(both.server.leave(LEFT.0, LEFT.1).unwrap(), ["left"]);
        let saved = player::save(&mut both.world, who, LEFT.0, LEFT.1.into()).unwrap();
        assert_eq!(
            saved,
            player::save(&mut both.world, who, LEFT.0, LEFT.1.into()).unwrap()
        );
        let installed = saved
            .save
            .install(&mut both.world, &mut Folder(ours.0.clone()))
            .unwrap();
        assert_eq!(installed.of(), &free);
        let _ = both.world.extract_saved(who, installed).unwrap();
        are_there("after a save");
        fs::remove_dir_all(dir).unwrap();
        assert_eq!(both.world.check(), Vec::<String>::new());
        cover(true, "has another name");
        cover(incoming, "takes letters");
        cover(!incoming && stale, "leaves none");
        cover(interrupt, "a restart");
    });
    both.stop();
}

/// What `find` says of somebody has the number of their things, and not everything is one.
#[test]
fn an_inn_counts_the_same_things() {
    let mut both = Both::start();
    let items = shipped().items.iter();
    let kinds = items.map(|item| (item.number.0, item.kind.number()));
    // A save has no room for a higher number.
    let kinds: Vec<_> = kinds.filter(|(n, _)| *n <= i16::MAX.into()).collect();
    let mut save = plain_character(NAME);
    let mut counted = 0;
    for (number, kind) in &kinds {
        let one = Object {
            vnum: *number as i16,
            type_flag: *kind as u8,
            ..item(1, -1)
        };
        save.objects = vec![one];
        let (file, _) = game::save::read(&save.encode()).unwrap().accept_losses();
        let here = player::standing(file.save()).things;
        let there = i64::from(both.server.counts(*number));
        assert_eq!(here, there, "item {number}");
        counted += there;
    }
    let left_out = kinds.len() as i64 - counted;
    assert!(
        counted > 1_000 && left_out > 100,
        "{counted} and {left_out}"
    );
    both.stop();
}

fn save_of(both: &mut Both, who: CharacterId) -> ToWrite {
    save(&mut both.world, who, LEFT.0, LEFT.1.into())
        .unwrap()
        .save
}

/// Items that are in a save count for the zones as those in the game do. So the number of a kind is
/// the same before somebody comes, while they are there, and after they left.
#[test]
fn what_is_in_a_save_still_counts() {
    let mut both = Both::start();
    let mut save = plain_character(NAME);
    save.objects = vec![item(1, 5), item(2, -1), item(3, -1)];
    save.objects[2].owner = 2;
    let kind = i32::from(save.objects[0].vnum);
    let before = both.count(kind);
    assert_eq!(before.0, before.1);
    let (file, _) = game::save::read(&save.encode()).unwrap().accept_losses();
    fs::write(both.files.save_path(NAME), save.encode()).unwrap();
    both.server.login(NAME).unwrap();
    let entered = enter(
        &mut parts(&mut both.world, &mut Lowest),
        arrival(NAME.as_bytes()),
        file,
    );
    let who = entered.who;
    // Nobody had counted the save, and what comes into the world counts.
    let more = |n: i32| (before.0 + n, before.1 + n);
    assert_eq!(both.count(kind), more(3));
    both.server.leave(LEFT.0, LEFT.1).unwrap();
    let not_written = both.world.extract_unsaved(who, Things::Go);
    assert!(not_written.is_ok());
    // It has the same as the last one.
    assert_eq!(both.count(kind), more(3));
    let here = both.world.item_count(ItemNumber(kind)).unwrap();
    assert_eq!((here.in_game, here.in_files), (0, 3));
    both.stop();
}

/// What somebody has counts in the world as long as they play. Nobody writes their file as if they were
/// away, however the name in it is written: what they have would count twice.
#[test]
fn the_save_of_whoever_plays_is_no_save_of_somebody_away() {
    let mut world = World::new(shipped_items(&[]));
    let mut save = plain_character(NAME);
    save.objects = vec![item(1, 5)];
    save.logon = LEFT.1;
    let kind = ItemNumber(i32::from(save.objects[0].vnum));
    let read = |name: &str| {
        let save = named(save.clone(), name).encode();
        game::save::read(&save).unwrap().accept_losses().0
    };
    let theirs = arrival(NAME.as_bytes());
    let who = enter(&mut parts(&mut world, &mut Lowest), theirs, read(NAME)).who;
    let count = |world: &World| {
        let count = world.item_count(kind).unwrap();
        (count.in_game, count.in_files)
    };
    assert_eq!(count(&world), (1, 0));
    let other_case = NAME.to_ascii_uppercase();
    for name in [NAME, &other_case] {
        assert_eq!(away::write(&world, read(name)), Err(away::Plays));
        assert_eq!(count(&world), (1, 0));
    }
    leaves(&mut world, who, LEFT.0, LEFT.1.into());
    assert_eq!(count(&world), (0, 1));
    for name in [NAME, &other_case] {
        assert!(away::write(&world, read(name)).is_ok());
    }

    // One thing was in the save. When the receipt is written they
    // have two. The swap reports an error in both cases.
    let to = FileName::of(NAME.as_bytes()).unwrap();
    let path = conformance::mail::save_of(to.as_str());
    // The player list also follows the winning file, one second apart.
    let last = |world: &World| world.known().all().next().unwrap().logon;
    for installed in [false, true] {
        let mut disk = OnADisk::default();
        let list = format!("list/{}", to.as_str());
        disk.all.insert(list.clone(), b"previous".to_vec());
        disk.all.insert(path.clone(), save.encode());
        disk.fault = Some(conformance::disk::Fault::SwapUnchecked(
            path.clone(),
            installed,
        ));
        let mut carrying = save.clone();
        carrying.objects.push(item(2, -1));
        let now = game::save::read(&carrying.encode())
            .unwrap()
            .accept_losses()
            .0;
        let here = arrival(NAME.as_bytes());
        let who = enter(&mut parts(&mut world, &mut Lowest), here, now).who;
        assert_eq!(count(&world), (2, 0));
        let mut held: player::renaming::HeldNames = Default::default();
        assert!(held.collecting(who, &to) && held.takes_receipt(&to));
        let written = player::save(&mut world, who, LEFT.0, i64::from(LEFT.1) + 1).unwrap();
        let failed = written.save.install(&mut world, &mut disk).unwrap_err();
        assert_eq!(failed.file, game::save::InFile::Unknown);
        held.unconfirmed_save(failed);
        assert_eq!(disk.all[&list], b"previous");
        assert_eq!(last(&world), i64::from(LEFT.1));
        assert!(held.awaiting_collection() == Some(*to));
        use rules::install::collection::Owner;
        let owner = if installed {
            Owner::Transferred
        } else {
            Owner::Previous
        };
        let mut returned = false;
        let report = held.resolve_collection(&to, owner, &mut world, |_| returned = true);
        assert_eq!(report.is_some(), installed);
        if let Some(report) = report {
            report.report(&mut disk);
        }
        let again = held.resolve_collection(&to, owner, &mut world, |_| unreachable!());
        assert!(again.is_none());
        assert_eq!(returned, !installed);
        let text = std::str::from_utf8(&disk.all[&list]).unwrap();
        if installed {
            assert!(text.contains("thing 1") && text.contains("thing 2"));
        } else {
            assert_eq!(text, "previous");
        }
        assert_eq!(count(&world), (2, 0));
        let saved = Save::decode(&disk.all[&path]).unwrap();
        assert_eq!(saved.logon, if installed { LEFT.1 + 1 } else { LEFT.1 });
        assert_eq!(last(&world), i64::from(saved.logon));
        let _ = world.extract_unsaved(who, Things::Go).unwrap();
        let in_file = saved.objects.len();
        assert_eq!(in_file, 1 + usize::from(installed));
        assert_eq!(count(&world).1 as usize, in_file);
    }
}

/// Nobody can take a player out of the game but with the save that is in their own file.
#[test]
fn nobody_leaves_with_the_save_of_another() {
    let mut world = World::new(shipped_items(&[]));
    let [who, other] = ["propann", "propben"].map(|name| {
        let save = named(plain_character(name), name).encode();
        let save = game::save::read(&save).unwrap().exact().unwrap();
        enter(
            &mut parts(&mut world, &mut Lowest),
            arrival(name.as_bytes()),
            save,
        )
        .who
    });
    let mut disk = OnADisk::default();
    let [theirs, others] = [who, other].map(|who| {
        let saved = save(&mut world, who, LEFT.0, LEFT.1.into()).unwrap();
        disk.save(&mut world, saved.save).unwrap()
    });
    let gone = world.extract_character(who, Things::Go);
    assert_eq!(gone.map(drop), Err(CannotLeave::Unsaved));
    let left = world.extract_saved(who, others);
    assert_eq!(left.map(drop), Err(CannotLeave::Unsaved));
    assert!(world.character(who).is_some());
    assert!(world.extract_saved(who, theirs).is_ok());
    assert!(world.character(who).is_none());
}

/// A sweep can come upon a monster that is dead and not buried yet. That one stays for its death, and
/// whoever follows it does so until then.
#[test]
fn whoever_may_not_go_keeps_their_company() {
    const GUARD: MonsterNumber = MonsterNumber(3060);
    let mut world = World::new(shipped().clone());
    let now = i64::from(LEFT.1);
    let [dead, living, follower] =
        [GUARD; 3].map(|kind| world.new_monster(kind, UnixTime(now), &mut Lowest).unwrap());
    world.follow(living, dead).unwrap();
    world.follow(follower, living).unwrap();
    let _death = world.kill(dead).expect("it lives");
    let mut game = Street {
        world: &mut world,
        now,
        random: Lowest,
    };
    let gone = leaving::leaves(&mut game, Leaver::Monster(dead));
    assert_eq!(gone, Err(CannotLeave::Dead));
    assert_eq!(game.world.leader(living), Some(dead));

    let gone = leaving::leaves(&mut game, Leaver::Monster(living));
    assert_eq!(gone, Ok(()));
    assert!(world.character(living).is_none());
    assert_eq!(world.leader(follower), None);
}

/// What the comparison above must notice, also when two logins hide it: something that is lost from
/// a bag, an effect that lasts an hour longer, and items that are turned round once more at each
/// login. The bytes of the first save tell each of them, before a second login can turn it back.
#[test]
fn the_first_save_tells_what_the_second_login_hides() {
    let mut both = Both::start();
    let mut save = plain_character(NAME);
    save.objects = vec![
        item(1, 5),
        item(2, -1),
        item(3, -1),
        item(4, -1),
        item(5, -1),
    ];
    // The third and the fourth are in the second.
    save.objects[2].owner = 2;
    save.objects[3].owner = 2;
    let effect = |kind, duration| Affect {
        kind,
        duration,
        modifier: 1,
        location: 2,
        bitvector: 0,
    };
    save.affects = vec![effect(1, 12), effect(2, 24)];
    let file = save.encode();
    both.compare(&file).unwrap();

    // The first save of the C++ server, as the other reader of the format has it.
    fs::write(both.files.save_path(NAME), &file).unwrap();
    both.server.login(NAME).unwrap();
    both.server.save(LEFT.0, LEFT.1).unwrap();
    let first = fs::read(both.files.save_path(NAME)).unwrap();
    let first = Save::decode(&first).unwrap();
    let names = |save: &Save| -> Vec<Vec<u8>> {
        save.objects.iter().map(|item| item.short.clone()).collect()
    };
    let order = |numbers: [u8; 5]| {
        numbers
            .map(|n| [b"thing ", &[b'0' + n][..]].concat())
            .to_vec()
    };
    assert_eq!(names(&first), order([1, 5, 2, 4, 3]));
    let kinds: Vec<i16> = first.affects.iter().map(|effect| effect.kind).collect();
    assert_eq!(kinds, [2, 1]);

    // And ours, with each of the changes.
    let mut ours = |change: &dyn Fn(&mut Save)| {
        let mut save = save.clone();
        change(&mut save);
        let (save, _) = game::save::read(&save.encode()).unwrap().accept_losses();
        let entered = enter(
            &mut parts(&mut both.world, &mut Lowest),
            arrival(NAME.as_bytes()),
            save,
        );
        let who = entered.who;
        let left = leaves(&mut both.world, who, LEFT.0, LEFT.1.into());
        plain(left.saved.save.save())
    };
    assert_eq!(ours(&|_| ()), first);
    let lost = ours(&|save| drop(save.objects.remove(3)));
    let longer = ours(&|save| save.affects[0].duration += 1);
    let turned = ours(&|save| save.objects[2..].reverse());
    for other in [lost, longer, turned] {
        assert_ne!(other, first);
    }
    both.stop();
}

/// Spock has a character come into the game, get, wear and lose things and spells, be saved and leave,
/// and compares what they and their save have with the model after each step: in the C++ server, in
/// Rust, and in the one and then the other at each login.
#[test]
fn both_do_what_the_model_of_logins_says() {
    spock_test("spec/logins.spock")
        .driver("logins-driver", env!("CARGO_BIN_EXE_logins-driver"))
        .env("SAVE", driver("save", Build::Normal))
        .gives(&[
            agrees("logins_cpp"),
            agrees("logins_rust"),
            agrees("logins_both"),
            differs("logins_turned", "Character::leave", &["saved"]),
            agrees("logins_edit"),
        ]);
}

/// Every way in which the server lost count before patch 0143, one at a time. A step that has a `!`
/// before it is one that cannot be done.
const COUNTED: [(&str, &str); 11] = [
    (
        "a key is gone when they quit, and a zone makes another",
        "enter, zone key, take key, quit, zone key, !zone key",
    ),
    (
        "a sword is in their save, and no zone makes another",
        "enter, zone sword, take sword, quit, !zone sword, enter, !zone sword",
    ),
    (
        "they cannot pay the rent",
        "enter, zone sword, take sword, quit, enter_poor, zone sword",
    ),
    (
        "they are deleted at the menu",
        "enter, zone sword, take sword, quit, delete, zone sword",
    ),
    (
        "they are deleted, and their items were damaged",
        "enter, zone sword, take sword, quit, damage, delete, zone sword",
    ),
    (
        "a god destroys them",
        "enter, zone sword, take sword, save, destroy, zone sword",
    ),
    (
        "they get something at the menu that no save keeps",
        "enter, quit, zone key, gift key, zone key",
    ),
    (
        "their password is changed",
        "enter, zone sword, take sword, quit, chpwd, !zone sword, enter, drop sword, end sword",
    ),
    (
        "their save is damaged and they are turned away",
        "enter, zone sword, take sword, quit, damage, turned_away, !zone sword",
    ),
    (
        "after that everybody else's items count",
        "enter, quit, damage, turned_away, zone sword, !zone sword, end sword",
    ),
    (
        "their sword is from before the start, and is used up",
        "enter, zone sword, take sword, quit, restart, enter, !zone sword, drop sword, end sword",
    ),
];

#[test]
fn nothing_that_comes_or_goes_is_miscounted() {
    let program = driver("save", Build::Normal);
    for who in [Who::Cpp, Who::Rust] {
        let mut counts = Counts::new(who, |world| Server::run(&program, &world.lib()));
        let mut wrong = Vec::new();
        for (what, steps) in COUNTED {
            counts.reset();
            for step in steps.split(", ") {
                let can = !step.starts_with('!');
                let mut words = step.trim_start_matches('!').split(' ');
                let action = words.next().unwrap();
                let took = counts.step(action, &words.collect::<Vec<_>>());
                let mistakes = counts.mistakes();
                if took != can || !mistakes.is_empty() {
                    wrong.push(format!("{what}: {step}: {took}, {}", mistakes.join("; ")));
                    break;
                }
            }
        }
        counts.stop();
        assert!(wrong.is_empty(), "{who:?}:\n{}", wrong.join("\n"));
    }
}

/// Spock has items come and go while a player enters, quits, is turned away, deleted and made again, and
/// compares how many the server believes in with how many there are.
#[test]
fn both_do_what_the_model_of_counts_says() {
    spock_test("spec/counts.spock")
        .driver("counts-driver", env!("CARGO_BIN_EXE_counts-driver"))
        .env("SAVE", driver("save", Build::Normal))
        .gives(&[
            agrees("counts_cpp"),
            agrees("counts_rust"),
            differs("counts_forgets", "State::delete", &["number"]),
            refuses("counts_short", "State::zone"),
            refuses("counts_short_cpp", "State::zone"),
        ]);
}

/// The first line that is not the same.
fn first_other(there: &[String], here: &[String]) -> Option<(String, String)> {
    let end = "the end".to_owned();
    let longer = there.len().max(here.len());
    let line = |lines: &[String], n| lines.get(n).unwrap_or(&end).clone();
    let mut pairs = (0..longer).map(|n| (line(there, n), line(here, n)));
    pairs.find(|(there, here)| there != here)
}
