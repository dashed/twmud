//! A complete pre-recovery layout, made only in each test's temporary library.

use std::fs::File;
use std::io::Write;
use std::path::Path;

use savefile::{Alias, Begun, Holder, Item, LongText, Private, Save, ShortText};

use super::Whole;

pub const OLD_CHARACTER: &str = "Propguest";
pub const LAST_HOST: &str = "before.invalid";

fn mortal(name: &str) -> Save {
    let mut save = Save::default();
    let player = &mut save.character;
    player.names.name = LongText::new(name).unwrap();
    player.names.short_description = player.names.name.clone();
    player.password = Private(ShortText::new("xxFakePass").unwrap());
    player.classes = 4;
    player.levels.now[2] = 10;
    player.levels.highest = player.levels.now;
    player.home = 1800;
    player.room = -2; // AUTO_RENT
    player.abilities = savefile::record::Abilities {
        strength: 12,
        more_strength: 0,
        intelligence: 12,
        wisdom: 12,
        dexterity: 12,
        constitution: 12,
        charisma: 12,
    };
    player.points.hit = 20;
    player.points.most_hit = 20;
    player.points.mana = 20;
    player.points.movement = 30;
    player.conditions.full = 24;
    player.conditions.thirst = 24;
    player.hit_point_rule = 1;
    player.times.birth = 1_725_000_000;
    player.times.logon = 1_750_000_000;
    save
}

fn item(kind: i8, short: &str) -> Item {
    Item {
        number: Item::OF_NO_KIND,
        kind,
        name: LongText::new(short).unwrap(),
        short_description: LongText::new(short).unwrap(),
        ..Item::default()
    }
}

/// Keep only the numbers of item `through`. The item, its place, the rest of the
/// inventory and an alias really were written before the file was cut.
fn broken(name: &str, through: usize, total: usize, target: &Item) -> Vec<u8> {
    let mut save = mortal(name);
    let other = item(5, "a sword");
    for _ in 1..through {
        save.items.add(Holder::Carried, other.clone()).unwrap();
    }
    // The byte for the empty alias count is just after the last complete item.
    let start = Whole::of(save.clone()).unwrap().bytes().len() - 1;
    save.items.add(Holder::Carried, target.clone()).unwrap();
    for _ in through..total {
        save.items.add(Holder::Carried, other.clone()).unwrap();
    }
    let text = |s: &str| ShortText::new(s).unwrap();
    let alias = Alias::new(text("k"), text("kill")).unwrap();
    save.aliases.add(alias).unwrap();
    Whole::of(save).unwrap().bytes()[..start + Begun::NUMBERS].to_vec()
}

pub fn populate(lib: &Path) {
    let put = |folder: &str, name: &str, bytes: &[u8]| {
        let lower = name.to_ascii_lowercase();
        let dir = lib.join(folder).join(&lower[..1]);
        std::fs::create_dir_all(&dir).unwrap();
        let mut file = File::create_new(dir.join(lower)).unwrap();
        file.write_all(bytes).unwrap();
    };
    let mut hero = mortal(OLD_CHARACTER);
    hero.character.host = Private(ShortText::new(LAST_HOST).unwrap());
    put("players.d", OLD_CHARACTER, Whole::of(hero).unwrap().bytes());

    let scroll = item(2, "a scroll of recall");
    let crown = item(9, "A Golden crown");
    put("players.d", "Kestrel", &broken("Kestrel", 58, 67, &scroll));
    put("players.d", "Maple", &broken("Maple", 45, 48, &crown));

    // 1,391 saves in all, with god copies in just the first 14 letter folders.
    let letter = |n: usize| char::from(b'a' + (n % 26) as u8);
    for i in 0..1_388 {
        let first = letter(i).to_ascii_uppercase();
        let name = format!("{first}test{}{}", letter(i / 26), letter(i / (26 * 26)));
        let mut saved = mortal(&name);
        if i < 919 {
            saved.items.add(Holder::Carried, scroll.clone()).unwrap();
        } else if i == 919 {
            saved.items.add(Holder::Carried, crown.clone()).unwrap();
        }
        let god = (26..40).contains(&i);
        if god {
            saved.character.trust = 1;
        }
        let whole = Whole::of(saved).unwrap();
        put("players.d", &name, whole.bytes());
        if god {
            put("gods.d", &name, whole.bytes());
        }
    }
}
