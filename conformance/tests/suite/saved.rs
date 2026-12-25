//! The format of a player's save, in the C++ server and in `game::save`.

use std::fs;

use conformance::compile::Build;
use conformance::playable::{characters, item, named, plain_character};
use conformance::save::{Field, Role, Save, saves};
use conformance::saved::{Server, plain, to_write};
use conformance::server::World;
use ephyra::{BoxGen, Config, GenExt, gens};
use game::save::{At, Change, LONGEST, Note, Problem, Section};
use game::session::Name;

use crate::{cover, reaches};

/// A save, and the bytes that take the place of others in its file.
pub(crate) fn damaged() -> BoxGen<(Save, Damaged)> {
    let bytes = gens::vec((gens::int(0u64..=u64::MAX), gens::int(0u8..=255))).len(1..=3);
    let damage = (gens::int(0u8..=3), gens::int(0u64..=u64::MAX), bytes);
    (gens::one_of(vec![saves(), characters()]), damage).boxed()
}

pub(crate) type Damaged = (u8, u64, Vec<(u64, u8)>);

/// A file with one of the numbers in it changed, cut off, longer, or with other bytes in it.
pub(crate) fn damage(save: &Save, (kind, at, others): Damaged) -> Vec<u8> {
    let (mut file, fields) = save.encode_with_fields();
    match kind {
        0 => file.truncate(at as usize % file.len()),
        1 => file.extend(others.iter().map(|(_, byte)| byte)),
        2 => {
            // The lengths, the counts and what is in the header.
            let numbers: Vec<_> = fields.iter().filter(|f| f.role != Role::Value).collect();
            for (at, byte) in others {
                let field = numbers[at as usize % numbers.len()];
                file[field.start + (at >> 32) as usize % field.len] = byte;
            }
        }
        _ => {
            for (at, byte) in others {
                let at = at as usize % file.len();
                file[at] = byte;
            }
        }
    }
    file
}

/// Two programs that know nothing of each other read the same in every field.
#[test]
fn a_character_is_read_exactly() {
    reaches(
        &["with items in items", "with effects"],
        300,
        characters(),
        |save| {
            let file = save.encode();
            let reading = game::save::read(&file).unwrap();
            let reading = reading.exact().unwrap();
            assert_eq!(plain(reading.save()), save);
            assert_eq!(to_write(reading).to_bytes().unwrap(), file);
            cover(
                save.objects.iter().any(|item| item.owner != 0),
                "with items in items",
            );
            cover(!save.affects.is_empty(), "with effects");
        },
    );
}

/// A file is refused, or read with a note for whatever will not come back when it is written. What
/// is written then is exact. `tw`, which looks at the saves before each start, passes nothing that
/// is refused here, and complains about nothing that is exact.
#[test]
fn nothing_is_mended_in_silence() {
    let outcomes = ["refused", "exact", "mended"];
    reaches(&outcomes, 3_000, damaged(), |(save, change)| {
        let file = damage(&save, change);
        let for_tw = tw::saves::check(&file);
        let reading = match game::save::read(&file) {
            Ok(reading) => reading,
            Err(damage) => {
                assert!(for_tw.is_err(), "tw takes it: {damage}");
                return cover(true, "refused");
            }
        };
        assert!(for_tw.is_ok() || !reading.is_exact(), "{for_tw:?}");
        let is_exact = reading.is_exact();
        let (save, notes) = match reading.exact() {
            Ok(save) => (save, Vec::new()),
            Err(reading) => reading.accept_losses(),
        };
        let save = to_write(save);
        let again = save.to_bytes().unwrap();
        assert_eq!(notes.is_empty(), again == file, "{notes:?}");
        assert_eq!(notes.is_empty(), is_exact);
        cover(notes.is_empty(), "exact");
        cover(!notes.is_empty(), "mended");
        let written = game::save::read(&again).unwrap();
        assert!(written.is_exact(), "{:?}", written.notes());
        assert_eq!(written.save(), save.save());
        assert_eq!(Save::decode(&again).unwrap(), plain(save.save()));
    });
}

/// The field of the other reader that has the byte `at`.
fn field_at(fields: &[Field], at: usize) -> &Field {
    let has = |field: &&Field| (field.start..field.start + field.len).contains(&at);
    fields.iter().find(has).unwrap()
}

/// Whether `at` names the part of the file, and the item or alias in it, that `field` is in.
fn is_in(at: At, field: &Field, fields: &[Field]) -> bool {
    let before = |name| {
        let begins = fields
            .iter()
            .filter(|f| f.name == name && f.start <= field.start);
        begins.count().checked_sub(1)
    };
    let (section, nth) = match field.name {
        _ if field.role == Role::Header => (Section::Header, None),
        name if name.starts_with("object") => (Section::Items, before("object vnum")),
        // Each has a length and then the text, and both have one name.
        name if name.starts_with("alias") => (
            Section::Aliases,
            before("alias pattern").map(|texts| texts / 2),
        ),
        _ => (Section::Character, None),
    };
    (at.section, at.nth) == (section, nth)
}

/// A file ends somewhere. The error says in which value.
#[test]
fn an_error_says_where_the_file_ends() {
    let outcomes = ["header", "character", "items", "aliases"];
    let cut = (characters(), gens::int(0u64..=u64::MAX));
    reaches(&outcomes, 1_000, cut, |(save, at)| {
        let (file, fields) = save.encode_with_fields();
        // As often in the short parts as in the long one.
        let parts = [0..20, 20..file.len(), file.len() * 3 / 4..file.len()];
        let part = parts[(at % 3) as usize].clone();
        let end = part.start + (at >> 32) as usize % part.len();
        let damage = game::save::read(&file[..end]).unwrap_err();
        let field = field_at(&fields, end);
        assert_eq!(damage.problem, Problem::Ends);
        assert!(
            (field.start..=end).contains(&damage.at.offset),
            "{end}, {}: {damage}",
            field.name
        );
        assert!(
            is_in(damage.at, field, &fields),
            "{end}, {}: {damage}",
            field.name
        );
        cover(true, damage.at.section.to_string());
    });
}

/// One byte of a value is another. If that is noted, the note says which value it is.
#[test]
fn a_note_says_where_the_value_is() {
    let outcomes = ["not noted", "in a character", "in an item", "in an alias"];
    let other = (gens::int(0u64..=u64::MAX), gens::int(0u8..=255));
    let changed = (characters(), other);
    reaches(&outcomes, 3_000, changed, |(save, (at, byte))| {
        let (mut file, fields) = save.encode_with_fields();
        let values = fields
            .iter()
            .filter(|f| f.role == Role::Value && f.len > 0)
            .collect::<Vec<_>>();
        // A quarter each: any value, an item's place, a text of an alias, and a byte 0.
        let some = |name: &str| values.iter().filter(|f| f.name.starts_with(name)).collect();
        let picked: Vec<_> = match at % 4 {
            0 => some("object position"),
            1 => some("alias"),
            _ => values.iter().collect(),
        };
        let Some(field) = picked.get((at >> 32) as usize % picked.len().max(1)) else {
            return;
        };
        let place = field.start + (at >> 8 & 0xffff) as usize % field.len;
        file[place] = if at % 4 == 2 { 0 } else { byte };
        let (_, notes) = game::save::read(&file).unwrap().accept_losses();
        cover(notes.is_empty(), "not noted");
        for note in notes {
            let there = match note.change {
                // It says where the item or the alias begins to be wrong, which is not always the
                // one that has the byte.
                Change::NoHolder => {
                    let place = field_at(&fields, note.at.offset);
                    place.name == "object position" && place.start == note.at.offset
                }
                Change::NoAlias => {
                    let word = field_at(&fields, note.at.offset);
                    word.name == "alias pattern" && is_in(note.at, field, &fields)
                }
                // Where the file that is written begins to differ: a list that is shorter moves
                // the parts after it, and the header says so.
                Change::Unusual => note.at.offset <= place,
                _ => {
                    let within = field.start..field.start + field.len;
                    within.contains(&note.at.offset) && is_in(note.at, field, &fields)
                }
            };
            assert!(there, "{} at {place}: {note}", field.name);
            cover(note.at.section == Section::Character, "in a character");
            cover(note.at.section == Section::Items, "in an item");
            cover(note.at.section == Section::Aliases, "in an alias");
        }
    });
}

type Said = (Section, Option<usize>, &'static str, Change);

/// A file with each kind of fault that is mended, and what is said of it.
fn mended() -> Vec<(Vec<u8>, Said)> {
    let mut save = plain_character(NAME);
    save.talks = vec![0; 21];
    save.skills = vec![(20, 1), (30, 0)];
    save.objects = vec![item(1, -1), item(2, -1)];
    save.aliases = vec![(b"n".to_vec(), b"north".to_vec())];
    // The value with this name, the last if there are several, is replaced in the file.
    let with = |name: &str, bytes: &[u8]| {
        let (mut file, fields) = save.encode_with_fields();
        let field = fields.iter().rfind(|f| f.name == name).unwrap();
        assert_eq!(field.len, bytes.len(), "{name}");
        file[field.start..][..bytes.len()].copy_from_slice(bytes);
        file
    };
    let other = |change: &dyn Fn(&mut Save)| {
        let mut other = save.clone();
        change(&mut other);
        other.encode()
    };
    let longer = [save.encode(), vec![7]].concat();
    let (character, items, aliases) = (Section::Character, Section::Items, Section::Aliases);
    vec![
        (
            other(&|save| save.talks[20] = 1),
            (character, None, "tongues", Change::NoTongue),
        ),
        (
            other(&|save| save.talks.truncate(5)),
            (character, None, "tongues", Change::Tongues { count: 5 }),
        ),
        (
            other(&|save| save.title = b"the\0first".to_vec()),
            (character, None, "title", Change::TextCut { lost: 6 }),
        ),
        (
            other(&|save| save.title = vec![b'x'; 4_100]),
            (character, None, "title", Change::TextCut { lost: 5 }),
        ),
        (
            other(&|save| save.skills = vec![(1, 0); 493]),
            (character, None, "skills", Change::LeftOut { count: 3 }),
        ),
        (
            other(&|save| save.skills[0].1 = 9),
            (character, None, "recognised", Change::OddYes { byte: 9 }),
        ),
        (
            with("object position", &19_i16.to_le_bytes()),
            (items, Some(1), "place", Change::NoSlot { position: 19 }),
        ),
        (
            with("object owner", &9_i16.to_le_bytes()),
            (items, Some(1), "place", Change::NoHolder),
        ),
        (
            with("object owner", &2_i16.to_le_bytes()),
            (items, Some(1), "place", Change::NoHolder),
        ),
        (
            other(&|save| save.aliases[0].1.clear()),
            (aliases, Some(0), "word", Change::NoAlias),
        ),
        (
            other(&|save| save.aliases = vec![save.aliases[0].clone(); 22]),
            (aliases, None, "count", Change::LeftOut { count: 2 }),
        ),
        (longer, (aliases, None, "", Change::NotRead { bytes: 1 })),
        (
            with("object count", &(-2_i16).to_le_bytes()),
            (items, None, "count", Change::LeftOut { count: 65_534 }),
        ),
        (
            with("object ident", &7_i16.to_le_bytes()),
            (items, None, "", Change::Unusual),
        ),
    ]
}

/// Each kind of fault has its own note, and there is no other beside it.
#[test]
fn each_fault_has_its_note() {
    for (file, expected) in mended() {
        let (_, notes) = game::save::read(&file).unwrap().accept_losses();
        let said = |note: &Note| (note.at.section, note.at.nth, note.at.field, note.change);
        let first = notes.first().map(said);
        assert_eq!(first, Some(expected), "{notes:?}");
        // What is left out is also not read.
        let more = matches!(expected.3, Change::LeftOut { .. });
        assert!(more || notes.len() == 1, "{notes:?}");
    }
}

/// A file that is refused for each kind of damage, and what is said of it.
fn refused() -> Vec<(Vec<u8>, (&'static str, Problem))> {
    let file = plain_character(NAME).encode();
    let with = |at: usize, number: i32| {
        let mut other = file.clone();
        other[at..at + 4].copy_from_slice(&number.to_le_bytes());
        other
    };
    let mut all = vec![
        (with(0, 0x1badc0df), ("magic", Problem::NotASave)),
        (with(8, -1), ("character", Problem::BelowNone(-1))),
        (with(12, -1), ("items", Problem::BelowNone(-1))),
        (
            with(16, i32::MIN),
            ("aliases", Problem::BelowNone(i32::MIN)),
        ),
        // How many tongues there are is the first number of a character.
        (with(20, -1), ("tongues", Problem::BelowNone(-1))),
        (file[..19].to_vec(), ("aliases", Problem::Ends)),
        (vec![0; LONGEST + 1], ("", Problem::TooLong)),
    ];
    let versions = (-1..=40).chain([i32::MIN, i32::MAX]).filter(|v| *v != 33);
    all.extend(versions.map(|v| (with(4, v), ("version", Problem::Version(v)))));
    all
}

#[test]
fn each_damage_has_its_error() {
    for (file, expected) in refused() {
        let damage = game::save::read(&file).unwrap_err();
        assert_eq!((damage.at.field, damage.problem), expected, "{damage}");
    }
}

/// Whatever is no save at all.
#[test]
fn any_bytes_are_refused_or_read() {
    let header = 0x1badc0de_u32
        .to_le_bytes()
        .into_iter()
        .chain(33_i32.to_le_bytes());
    let header: Vec<u8> = header.collect();
    let bytes = gens::vec(gens::int(0u8..=255)).len(0..=200);
    ephyra::check(
        &Config::default().tests(3_000),
        (gens::bool(), bytes),
        |(like, bytes)| {
            let file = if like {
                [header.clone(), bytes].concat()
            } else {
                bytes
            };
            if let Ok(reading) = game::save::read(&file) {
                let (save, notes) = reading.accept_losses();
                assert_eq!(notes.is_empty(), to_write(save).to_bytes().unwrap() == file);
            }
        },
    )
    .assert_passed();
}

/// The name of the only file.
pub(crate) const NAME: &str = "propsaved";
/// Room and time of the saves here.
pub(crate) const LEFT: (i32, i32) = (3001, 1_900_000_000);

/// The C++ server reads a file and the mended one alike, or refuses it as we do. If there is another
/// name in it, that is mended too. What it writes then, we read exactly, and write byte for byte the
/// same. Says how it went.
fn both_read(world: &World, server: &mut Server, file: &[u8]) -> &'static str {
    let mut login = |file: &[u8]| {
        fs::write(world.save_path(NAME), file).unwrap();
        server.login(NAME).unwrap()
    };
    let there = login(file);
    let refused = there[0].starts_with("refused");
    let reading = match game::save::read(file) {
        Ok(reading) => reading,
        Err(damage) => {
            // It still reads the saves of its own past, and does not look how long a file is.
            let old = matches!(damage.problem, Problem::Version(..=32));
            assert!(refused || old, "{damage}");
            return "refused";
        }
    };
    let (save, notes) = reading.accept_losses();
    let (save, other) = save.out_of(&Name::saved(NAME.into()));
    assert!(!refused, "{notes:?} {other:?}");
    let mended = login(&to_write(save).to_bytes().unwrap());
    assert_eq!(there, mended, "{notes:?}");

    server.save(LEFT.0, LEFT.1).unwrap();
    let theirs = fs::read(world.save_path(NAME)).unwrap();
    let ours = game::save::read(&theirs).unwrap();
    let ours = ours.exact().unwrap_or_else(|r| panic!("{:?}", r.notes()));
    assert_eq!(to_write(ours).to_bytes().unwrap(), theirs);
    match (other, &notes[..]) {
        (Some(_), _) => "another name",
        (None, []) => "exact",
        (None, _) => "mended",
    }
}

#[test]
fn the_cpp_server_reads_what_we_write() {
    let world = World::new("saved");
    let mut server = Server::start(&world, Build::Normal);
    let outcomes = ["refused", "exact", "mended", "another name"];
    let inputs = (damaged(), gens::int(0u8..=19));
    reaches(&outcomes, 400, inputs, |((save, change), wrong_name)| {
        let mut file = damage(&named(save, NAME), change);
        // Damage anywhere hits the name in one file of 200.
        let mut letters = file.windows(NAME.len());
        let name = letters.position(|part| part.eq_ignore_ascii_case(NAME.as_bytes()));
        if let (0, Some(at)) = (wrong_name, name) {
            file[at] ^= 1;
        }
        cover(true, both_read(&world, &mut server, &file));
    });
    drop(server);
    world.delete();
}

/// Those that random files hardly ever have.
#[test]
fn the_cpp_server_treats_each_fault_alike() {
    let world = World::new("saved");
    let mut server = Server::start(&world, Build::Normal);
    for (file, said) in mended() {
        assert_eq!(both_read(&world, &mut server, &file), "mended", "{said:?}");
    }
    for (file, said) in refused() {
        assert_eq!(both_read(&world, &mut server, &file), "refused", "{said:?}");
    }
    drop(server);
    world.delete();
}
