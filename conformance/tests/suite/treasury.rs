//! The bank of the guilds, and the two files between which gold and experience go there: the save of a
//! player, and `guilds.dat`.

use std::fs;
use std::path::PathBuf;

use conformance::compile::{self, Build};
use conformance::save::Save;
use conformance::session::{Game, PASSWORD, state};
use conformance::spock::agrees;
use game::guilds::file;

use super::spock_test;

/// Both files have it in their paths.
const WATCHED: &str = ".d";
const WHO: &str = "propanna";
const BANK: i64 = 2637;
const GUILDS: &str = "1\n2\nFOO\n\n9000\n700\n1\n0\n69\n";

/// Gold and experience are in a save or in `guilds.dat`, whichever cannot be written, and whenever the
/// server is killed: spec/treasury.spock.
#[test]
fn the_treasury_conforms_to_its_model() {
    let walks = spock_test("spec/treasury.spock")
        .driver("letters-driver", env!("CARGO_BIN_EXE_letters-driver"))
        .env("SESSION", compile::driver("session", Build::Normal))
        .gives(&["treasury_cpp", "treasury_rust"].map(agrees));
    for server in ["--cpp treasury", "--rust treasury"] {
        walks.assert_often(server, 20, &["brings", "takes", "hour", "stops"]);
    }
}

struct Bank {
    game: Game,
    /// The save and `guilds.dat`, and what was in them at first.
    files: [(PathBuf, Vec<u8>); 2],
}

impl Bank {
    fn new() -> Bank {
        let mut game = Game::recorded(Build::Normal, WATCHED);
        let client = game.make(WHO);
        game.types(client, "1");
        for (what, value) in [("gold", 5_000), ("exp", 800), ("assistant", 1)] {
            game.see(&format!("set {WHO} {what} {value}"));
        }
        game.types(client, "save");
        let paths = [&format!("players.d/{}/{WHO}", &WHO[..1]), "guilds.dat"];
        let [save, guilds] = paths.map(|path| game.lib().join(path));
        let saved = fs::read(&save).unwrap();
        Bank {
            game,
            files: [(save, saved), (guilds, GUILDS.into())],
        }
    }

    /// Another server starts with the files as they were at first, and they are in its bank.
    fn comes(&mut self) -> u32 {
        self.game.crash();
        for (path, file) in &self.files {
            fs::write(path, file).unwrap();
        }
        let (client, _) = self.game.connect("10.0.0.1");
        self.game.see("pulse");
        for line in [WHO, PASSWORD] {
            self.game.types(client, line);
        }
        for (line, wanted) in [("", state::MENU), ("1", state::PLAYING)] {
            let mut lines = (0..5).map(|_| self.game.types(client, line).state);
            assert!(lines.any(|is| is == Some(wanted)), "not in {wanted}");
        }
        self.game.see(&format!("place {WHO} {BANK}"));
        self.game.see("guilds");
        client
    }

    /// The gold and the experience in the two files. No guild is in a file that is damaged.
    fn sums(&self) -> [i64; 2] {
        let [save, guilds] = &self.files;
        let has = Save::decode(&fs::read(&save.0).unwrap()).unwrap().points;
        let guilds = file::read(&fs::read(&guilds.0).unwrap()).unwrap_or_default();
        let guild = guilds.first();
        let guild = guild.map_or([0, 0], |guild| [guild.gold, guild.about.experience]);
        [
            guild[0] + i64::from(has.gold),
            guild[1] + i64::from(has.exp),
        ]
    }
}

/// What is brought to a guild or taken of it is in one of the two files, whichever step of writing them is
/// refused, and before whichever the server is killed. Before patch 0351 there were three ways to lose it.
#[test]
fn the_bank_of_the_guilds_loses_nothing() {
    let mut bank = Bank::new();
    let mut lost = Vec::new();
    for line in ["deposit gold 1000", "deposit exp 500", "withdraw 1000"] {
        let client = bank.comes();
        let before = bank.sums();
        let first = bank.game.operations().len();
        let said = bank.game.types(client, line).text();
        assert!(said.contains("Thank you."), "{said}");
        assert_eq!(bank.sums(), before, "{line}");
        let steps = bank.game.operations().split_off(first);
        // Then comes the log of the guilds.
        let of_both = |step: &&_| !format!("{step}").contains("guilds.log");
        let steps: Vec<String> = steps
            .iter()
            .take_while(of_both)
            .map(|step| format!("{} {}", step["op"], step["a"]))
            .collect();
        // Two files are written, each of them in some steps.
        assert!(steps.len() > 6, "{steps:?}");
        for (step, number) in steps.iter().zip(1..) {
            let client = bank.comes();
            bank.game.refused(number, |game| game.types(client, line));
            // It ends before anything else is written.
            bank.game.crash();
            if bank.sums().iter().zip(before).any(|(now, was)| *now < was) {
                lost.push(format!("{line}, and refused {step}: {:?}", bank.sums()));
            }
            let client = bank.comes();
            let last = bank.game.operations().last().unwrap()["n"].as_u64();
            bank.game
                .see(&format!("disk kills {}", last.unwrap() + number));
            assert!(bank.game.dies_of(client, line), "{line}, {step}");
            if bank.sums().iter().zip(before).any(|(now, was)| *now < was) {
                lost.push(format!(
                    "{line}, and killed before {step}: {:?}",
                    bank.sums()
                ));
            }
        }
    }
    assert!(lost.is_empty(), "{lost:#?}");
    bank.game.end();
}
