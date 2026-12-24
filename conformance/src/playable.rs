//! Saves of characters that the server would let someone play: valid by construction, from
//! the rules in `nanny`, `read_player` and `reset_char`.

use std::ffi::{CStr, CString, c_char};

use ephyra::{BoxGen, GenExt, Source};

use crate::save::{Affect, MAX_SKILLS, Object, Points, Save, TALKS};

pub const PASSWORD: &str = "secret";
/// AUTO_RENT in src/structs.h: where `quit` leaves a character.
pub const AUTO_RENT: i32 = -2;
const WARRIOR: i16 = 4;
const WARRIOR_LEVEL: usize = 2;

/// The hash the server compares: the first 10 characters of crypt(3).
pub fn hash(password: &str) -> Vec<u8> {
    crypt(password, b"pr")
}

/// Whether the server takes `password` for the one with this hash, which begins with its salt.
pub fn opens(password: &str, hash: &[u8]) -> bool {
    crypt(password, &hash[..2]) == hash[..10]
}

fn crypt(password: &str, salt: &[u8]) -> Vec<u8> {
    unsafe extern "C" {
        fn crypt(key: *const c_char, salt: *const c_char) -> *const c_char;
    }
    let (key, salt) = (CString::new(password).unwrap(), CString::new(salt).unwrap());
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = ONE_AT_A_TIME.lock().unwrap();
    // SAFETY: both arguments are C strings, and the static result is copied under the lock.
    let hash = unsafe { CStr::from_ptr(crypt(key.as_ptr(), salt.as_ptr())) };
    hash.to_bytes()[..10].to_vec()
}

pub fn now() -> i32 {
    let since = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap();
    since.as_secs() as i32
}

/// Text a player can type: the server keeps only printable ASCII (process_input, comm.c).
fn words(g: &mut Source, max: usize) -> Vec<u8> {
    let len = g.int(0..=max);
    (0..len)
        .map(|_| *g.pick(b"abcdefghijklmnopqrstuvwxyz ABC019.,;:'!?-+()/"))
        .collect()
}

fn word(g: &mut Source, max: usize) -> Vec<u8> {
    let len = g.int(1..=max);
    (0..len).map(|_| g.int(b'a'..=b'z')).collect()
}

/// A character that has just quit. Its name is empty: a test gives each one its own.
pub fn character(g: &mut Source) -> Save {
    let level = g.int(1u8..=40);
    let mut levels = [0; 16];
    levels[WARRIOR_LEVEL] = level;
    let mut s = Save {
        // The last one is not a tongue, and the server writes 0 there.
        talks: (1..TALKS).map(|_| g.int(0u8..=100)).chain([0]).collect(),
        description: words(g, 500),
        title: words(g, 70),
        password: hash(PASSWORD),
        birth: now() - g.int(20_000_000i32..=30_000_000),
        played: g.int(0i32..=50_000_000),
        logon: now(),
        home: 1800,
        in_room: AUTO_RENT,
        weight: g.int(100u8..=250),
        height: g.int(50u8..=80),
        sex: g.int(1u8..=2),
        class: WARRIOR,
        level: levels,
        max_level: levels,
        abilities: std::array::from_fn(|i| if i == 1 { 0 } else { g.int(3u8..=18) }),
        points: Points {
            mana: g.int(1i16..=100),
            max_mana: g.int(0i16..=500),
            hit: g.int(1i32..=20),
            max_hit: g.int(10i32..=3000),
            moves: g.int(1i16..=100),
            max_move: g.int(0i16..=60),
            armor: 200,
            gold: g.int(0i32..=2_000_000),
            bank: g.int(0i32..=2_000_000),
            exp: g.int(0i32..=i32::MAX),
            hitroll: 0,
            damroll: 0,
            bhsize: g.int(0i32..=5),
            bhnum: g.int(0i32..=5),
            hero: g.int(0i32..=100_000),
        },
        alignment: g.int(-1000i32..=1000),
        practices: g.int(0u8..=200),
        flags: *g.pick(&[
            0,
            4,
            1 << 10,
            1 << 12,
            1 << 17,
            (1 << 9) | (1 << 22) | (1 << 23),
        ]),
        skills: skills(g),
        conditions: std::array::from_fn(|_| g.int(1u8..=24)),
        prompt: words(g, 60),
        poofin: words(g, 70),
        poofout: words(g, 70),
        channels: g.int(0i32..=0xffff),
        // Where the test connects from: the server keeps it at each login.
        hostname: b"127.0.0.1".to_vec(),
        wimpy: g.int(0i16..=20),
        mother: g.int(0u8..=9),
        father: g.int(0u8..=9),
        upbringing: g.int(i32::MIN..=i32::MAX),
        ages: std::array::from_fn(|_| g.int(b'a'..=b'f')),
        guild_info: std::array::from_fn(|_| 0),
        log_flags: g.int(0i32..=0xff),
        pkill: [0, g.int(0i32..=1000), g.int(0i32..=1000)],
        hpsystem: g.int(1i32..=2),
        drop_count: g.int(0i16..=100),
        ..Save::default()
    };
    if g.bool() {
        s.affects = vec![Affect {
            kind: 1, // SPELL_ARMOR
            duration: g.int(100i16..=1000),
            modifier: g.int(-20i32..=-1),
            location: 17, // APPLY_AC
            bitvector: 0,
        }];
    }
    // In the order `putobject` writes: a container, all it holds, then the next item.
    let mut open = Vec::new();
    for ident in 1..=g.int(0i16..=12) {
        while !open.is_empty() && g.bool() {
            open.pop();
        }
        let bag = g.int(0u8..=3) == 0;
        s.objects
            .push(object(g, ident, open.last().copied().unwrap_or(0), bag));
        if bag {
            open.push(ident);
        }
    }
    s.aliases = (0..g.int(0usize..=20))
        .map(|i| {
            let mut pattern = word(g, 10);
            pattern.extend(i.to_string().bytes());
            (pattern, [word(g, 1), words(g, 99)].concat())
        })
        .collect();
    s
}

/// The skills a warrior can have from level 1; `getskills` clears any other. The second
/// number is a C++ `bool`. The list ends at the last skill that is not zero, as `putskills`
/// writes it.
fn skills(g: &mut Source) -> Vec<(u8, u8)> {
    let mut skills = vec![(0, 0); MAX_SKILLS];
    for known in [50, 174] {
        skills[known].0 = g.int(0u8..=90);
    }
    for _ in 0..g.int(0usize..=5) {
        skills[g.index(MAX_SKILLS)].1 = 1;
    }
    while skills.last() == Some(&(0, 0)) {
        skills.pop();
    }
    skills
}

/// An item changed from the one its number names in the game world.
fn object(g: &mut Source, ident: i16, owner: i16, bag: bool) -> Object {
    Object {
        vnum: *g.pick(&[1, 8, 13, 14]),
        type_flag: if bag { 15 } else { *g.pick(&[8, 9, 12, 13]) }, // treasure, armor, other, trash
        wear_flags: 1,
        value: if bag {
            [500, 0, 0, 0]
        } else {
            std::array::from_fn(|_| g.int(0i32..=1000))
        },
        extra_flags: *g.pick(&[0, 1, 64]),
        weight: g.int(0i32..=5),
        timer: 0,
        cost_per_day: g.int(0i32..=1000),
        level: g.int(0i32..=1),
        durability: g.int(-1i32..=100),
        encumbrance: g.int(0i32..=1),
        no_loot: g.int(0i32..=1),
        name: word(g, 30),
        short: [b"a ".to_vec(), word(g, 40)].concat(),
        description: words(g, 300),
        action: words(g, 300),
        position: -1,
        owner,
        ident,
        affects: [(0, 0); 5],
    }
}

pub fn characters() -> BoxGen<Save> {
    character.boxed()
}

/// A name no real or generated character shares: "prop" and three letters for the number.
pub fn name(n: usize) -> String {
    let letter = |i: usize| (b'a' + (i % 26) as u8) as char;
    format!("prop{}{}{}", letter(n / 676), letter(n / 26), letter(n))
}

pub fn named(mut save: Save, name: &str) -> Save {
    let mut title = name.as_bytes().to_vec();
    title[0] = title[0].to_ascii_uppercase();
    save.name = title.clone();
    save.short_descr = title;
    save
}

/// A mortal without anything, at level 20 in every class.
pub fn plain_character(name: &str) -> Save {
    let mut save = named(character(&mut Source::new(1, 30)), name);
    save.objects.clear();
    save.affects.clear();
    save.skills.clear();
    save.level = [20; 16];
    save.max_level = [20; 16];
    save.trust = 0;
    save
}

/// A piece of armor that can also be held.
pub fn item(number: i16, position: i16) -> Object {
    Object {
        vnum: 3_001,
        type_flag: 9,
        wear_flags: 1 | 8_192 | 16_384,
        value: [10, 0, 0, 0],
        extra_flags: 0,
        weight: 1,
        timer: 0,
        cost_per_day: 1,
        level: 1,
        durability: 1,
        encumbrance: 0,
        no_loot: 0,
        name: b"thing".to_vec(),
        short: format!("thing {number}").into_bytes(),
        description: b"A thing lies here.".to_vec(),
        action: Vec::new(),
        position,
        owner: 0,
        ident: number,
        affects: Default::default(),
    }
}
