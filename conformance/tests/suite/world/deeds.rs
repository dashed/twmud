//! What is read of socials, poses and blows: `game` must have the texts of `lib/actions`,
//! `lib/poses` and `lib/messages` that the C++ server has.

use conformance::compile::{Build, driver};
use conformance::deeds::{describe, read_by_the_server};
use ephyra::Source;
use game::world::template::{Deeds, Note, Oddity};

use super::small::{Lib, damage};
use super::{delete, files, says_where, shipped, world, write};
use crate::{cover, reaches};

#[test]
fn the_shipped_deeds_are_the_servers() {
    let ours = Deeds::load(&world::files(&shipped())).unwrap_or_else(|e| panic!("{e}"));
    let theirs = read_by_the_server(&driver("telling", Build::Normal), &shipped());
    assert_eq!(Some(describe(&ours)), theirs);
    let counts = [
        ours.socials.len(),
        ours.poses.len(),
        ours.blows.len(),
        ours.notes.len(),
    ];
    assert_eq!(counts, [188, 18, 45, 1], "{:?}", ours.notes);
    // "beg", whose third number is missing.
    assert_eq!(ours.notes[0].oddity, Oddity::PositionOfTheLast(0));
}

/// A line of a text: most are short, and some look like something else.
fn some_line(g: &mut Source) -> String {
    let odd = [
        "", " ", "#", "#n", " #", "7", "-1", "$", "~", "M", "\u{e9}", "a\tb", "x ",
    ];
    match g.bool_with(0.4) {
        true => g.pick(&odd).to_string(),
        false => g
            .pick(&["$n smiles.", "You smile at $N.", "$CRred", "x"])
            .to_string(),
    }
}

fn some_deeds(g: &mut Source) -> Lib {
    let lines = |g: &mut Source, count: usize| -> String {
        (0..count).map(|_| some_line(g) + "\n").collect()
    };
    let mut socials = String::new();
    // Most are in order, as they have to be for the server to find them.
    let mut command = 0;
    for _ in 0..g.int(0..=6) {
        command = match g.bool_with(0.85) {
            true => command + g.int(1..=9),
            false => g.int(0..=20),
        };
        let gap = g.pick(&[" ", " ", "\n", "  \n"]);
        let (hide, position) = (g.int(-1..=2), g.int(0..=9));
        socials += &match g.bool_with(0.1) {
            true => format!("{command} {hide}\n"),
            false => format!("{command}{gap}{hide} {position}\n"),
        };
        socials += &lines(g, 2);
        match g.bool_with(0.3) {
            true => socials += "#\n",
            false => socials += &lines(g, 6),
        }
        if g.bool_with(0.7) {
            socials += "\n";
        }
    }
    let mut poses = String::new();
    let most = if g.bool_with(0.1) { 61 } else { 3 };
    for level in 0..g.int(0..=most) {
        poses += &format!("{level}\n");
        poses += &lines(g, 8);
    }
    let mut blows = String::new();
    let most = if g.bool_with(0.1) { 61 } else { 3 };
    for _ in 0..g.int(0..=most) {
        blows += &format!("{}\n{}\n", g.pick(&["M", "M", "Mx"]), g.int(-5..=300));
        for _ in 0..12 {
            for _ in 0..g.int(0..=2) {
                blows += &(some_line(g).replace('~', "-") + "\n");
            }
            blows += g.pick(&["~\n", "~\n", "end~\n", "end ~\n"]);
        }
    }
    let end = *g.pick(&["$", "~$\n", "x\n", "$~\n"]);
    let file = |name: &str, text: String| (name.to_string(), text.into_bytes());
    Lib(vec![
        file("actions", socials + "-1\n"),
        file("poses", poses + "-1\n"),
        file("messages", blows + end),
    ])
}

/// Files of all kinds, and half of them with a damage. Either there is an error that says where,
/// or both have the same.
#[test]
fn small_files_of_deeds_are_the_servers() {
    let program = driver("telling", Build::Normal);
    let some = |g: &mut Source| {
        let mut lib = some_deeds(g);
        let damage = g.bool_with(0.5).then(|| damage(g, &mut lib));
        (lib, damage)
    };
    let outcomes = [
        "compared",
        "a social is never found",
        "no position of its own",
        "damaged and compared",
        "refused",
    ];
    reaches(&outcomes, 250, some, |(lib, damage)| {
        let ours = match Deeds::load(&files(&lib)) {
            Ok(ours) => ours,
            Err(error) => {
                cover(true, "refused");
                if let Some(damage) = damage {
                    says_where(&lib, &damage, &error);
                }
                return;
            }
        };
        let dir = write(&lib);
        let theirs = read_by_the_server(&program, &dir);
        assert_eq!(Some(describe(&ours)), theirs);
        delete(dir);
        cover(true, "compared");
        cover(damage.is_some(), "damaged and compared");
        let lost = ours
            .notes
            .iter()
            .any(|note| note.oddity == Oddity::NeverFound);
        cover(lost, "a social is never found");
        let kept = |note: &Note| matches!(note.oddity, Oddity::PositionOfTheLast(_));
        cover(ours.notes.iter().any(kept), "no position of its own");
    });
}
