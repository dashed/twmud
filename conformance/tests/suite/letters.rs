//! What becomes of the things in letters (`mail.c`), in the whole game: they are in one place, whoever
//! dies, is deleted or cannot be saved, and they count there. What a letter brings is in `mail.rs`.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

use conformance::compile::{self, Build};
use conformance::playable::PASSWORD;
use conformance::save::{Object, Save};
use conformance::session::{Game, state};
use conformance::spock::agrees;
use game::mail::file::{Damaged, read};
use game::save::{Item, LongText, Problem, read_item, write_item};

use crate::save_trace::SAVE;
use crate::spock_test;

mod said;

/// A small room without anything special, and one in which nobody makes a sound.
const ROOM: i64 = 373;
const SILENT: i64 = 335;
/// A biscuit.
const THING: i32 = 3013;
const WOLF: u32 = 60;
/// A weapon into which a command of a zone puts armor.
const MACE: u32 = 50;
/// Both begin like this, for those who record what becomes of their files.
const BOTH: &str = "prop";
const SENDER: &str = "propmira";
const FRIEND: &str = "propanna";
const TAKEN_BACK: &str = "cannot write down that you have got it";

struct Post {
    game: Game,
    god: u32,
    sender: u32,
    friend: u32,
}

impl Post {
    /// The sender has so many biscuits.
    fn start(biscuits: usize) -> Post {
        Post::of(Game::start(Build::Normal), biscuits)
    }

    fn of(mut game: Game, biscuits: usize) -> Post {
        for letter in 'a'..='z' {
            fs::create_dir_all(game.lib().join(format!("mail/{letter}"))).unwrap();
        }
        game.start_again(1);
        let [god, sender, friend] = ["zorbane", SENDER, FRIEND].map(|name| {
            let who = game.make(name);
            game.types(who, "1");
            game.see(&format!("place {name} {ROOM}"));
            game.see(&format!("set {name} gold 5000"));
            game.see(&format!("set {name} level 20"));
            who
        });
        game.see("set zorbane trust 9");
        for _ in 0..biscuits {
            game.see(&format!("give {SENDER} {THING}"));
        }
        Post {
            game,
            god,
            sender,
            friend,
        }
    }

    fn says(&mut self, who: u32, line: &str) -> String {
        // What they have still to read of what others did.
        self.game.see("pulse");
        self.game.send(who, line);
        for _ in 0..40 {
            let mut seen = self.game.see("pulse");
            let text = seen.clients.remove(&who).expect("connected").text();
            if !text.trim().is_empty() {
                return text;
            }
        }
        panic!("no answer to {line}");
    }

    fn letters(&self, name: &str) -> PathBuf {
        let path = format!("mail/{}/{name}.mail", &name[..1]);
        self.game.lib().join(path)
    }

    fn save(&self, name: &str) -> PathBuf {
        let path = format!("players.d/{}/{name}", &name[..1]);
        self.game.lib().join(path)
    }

    /// How many biscuits are in the save of somebody.
    fn saved(&mut self, name: &str) -> usize {
        let saved = Save::decode(&fs::read(self.save(name)).unwrap()).unwrap();
        let of_kind = |thing: &&Object| i32::from(thing.vnum) == THING;
        saved.objects.iter().filter(of_kind).count()
    }

    /// How many biscuits there are, as the zones count them.
    fn count(&mut self) -> i32 {
        self.game.ask(&format!("count {THING}"))[0].parse().unwrap()
    }

    fn leaves(&mut self, who: u32) {
        self.says(who, "quit");
        self.game.types(who, "0");
    }

    /// Somebody who has been here is at the menu.
    fn returns(&mut self, name: &str) -> u32 {
        let (who, _) = self.game.connect("a.example");
        for line in [name, PASSWORD] {
            self.game.types(who, line);
        }
        // The news of the day.
        self.types_until(who, "", state::MENU);
        who
    }

    /// The same, and they are in the game again and have read what there is to read.
    fn plays(&mut self, name: &str) -> u32 {
        let who = self.returns(name);
        self.types_until(who, "1", state::PLAYING);
        self.game.see(&format!("place {name} {ROOM}"));
        self.game.see("run 20");
        who
    }

    fn types_until(&mut self, who: u32, line: &str, wanted: u8) {
        for _ in 0..5 {
            if self.game.types(who, line).state == Some(wanted) {
                return;
            }
        }
        panic!("client {who} does not come to {wanted}");
    }

    fn posts(&mut self) {
        let said = self.says(self.sender, &format!("post biscuit {FRIEND}"));
        assert!(
            said.contains("She smiles and melts into the earth."),
            "{said}"
        );
    }
}

/// The letters go when what was in them is in the save. If it cannot be saved, or if the letters stay,
/// the friend has nothing, and it is all there the next time.
#[test]
fn letters_go_when_what_they_brought_is_saved() {
    let mut post = Post::start(2);
    post.leaves(post.friend);
    post.posts();
    post.posts();
    assert_eq!(post.saved(SENDER), 0);
    let friend = post.plays(FRIEND);
    let letters = fs::read(post.letters(FRIEND)).unwrap();
    let count = post.count();

    // Nothing can be written for them.
    let in_the_way = post.save(FRIEND).with_extension("tmp");
    fs::create_dir(&in_the_way).unwrap();
    let said = post.says(friend, "receive");
    assert!(said.contains(TAKEN_BACK), "{said}");
    assert!(!said.contains("She hands you"), "{said}");
    assert!(fs::read(post.letters(FRIEND)).unwrap() == letters);
    assert!(!post.says(friend, "inventory").contains("biscuit"));
    assert_eq!(post.count(), count);
    fs::remove_dir(&in_the_way).unwrap();

    // Nobody can delete the letters.
    // SAFETY: it only says who we are.
    if unsafe { libc::geteuid() } != 0 {
        let folder = post.letters(FRIEND).parent().unwrap().to_owned();
        let may = fs::metadata(&folder).unwrap().permissions();
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();
        let said = post.says(friend, "receive");
        fs::set_permissions(&folder, may).unwrap();
        assert!(said.contains(TAKEN_BACK), "{said}");
        assert_eq!(post.saved(FRIEND), 0);
        assert!(!post.says(friend, "inventory").contains("biscuit"));
        assert_eq!(post.count(), count);
    }

    let said = post.says(friend, "receive");
    assert_eq!(said.matches("She hands you").count(), 2, "{said}");
    assert!(!post.letters(FRIEND).exists());
    assert_eq!(post.saved(FRIEND), 2);
    assert_eq!(post.count(), count);
    // They are there after a crash.
    post.game.crash();
    let friend = post.plays(FRIEND);
    assert!(post.says(friend, "inventory").contains("biscuit"));
    post.game.end();
}

/// The things of a letter are in no save of a god who has borrowed a monster.
#[test]
fn a_borrowed_monster_receives_nothing() {
    let mut post = Post::start(1);
    let god = post.god;
    post.leaves(god);
    post.says(post.sender, "post biscuit zorbane");
    let letters = fs::read(post.letters("zorbane")).unwrap();
    let god = post.plays("zorbane");
    post.game.see(&format!("comes rex {WOLF} {ROOM}"));
    let said = post.says(god, "switch rex");
    assert!(!said.contains("aren't here"), "{said}");
    let said = post.says(god, "receive");
    assert!(said.contains("would not know you like this"), "{said}");
    assert!(fs::read(post.letters("zorbane")).unwrap() == letters);
    post.says(god, "return");
    let said = post.says(god, "receive");
    assert!(said.contains("She hands you"), "{said}");
    assert_eq!(post.saved("zorbane"), 1);
    post.game.end();
}

/// Zones put things into some that are no containers. A letter has one item, so the others would be
/// nowhere.
#[test]
fn what_has_something_in_it_is_not_sent() {
    let mut post = Post::start(0);
    post.leaves(post.friend);
    let line = format!("post mace {FRIEND}");
    post.game.see(&format!("give {SENDER} {MACE}"));
    post.game.see(&format!("inside {SENDER} {THING}"));
    let count = post.count();
    let said = post.says(post.sender, &line);
    assert!(said.contains("there is something in that"), "{said}");
    assert!(!post.letters(FRIEND).exists());
    assert!(post.says(post.sender, "inventory").contains("a mace"));
    assert_eq!(post.count(), count);

    // Another one, with nothing in it.
    post.game.see(&format!("give {SENDER} {MACE}"));
    let said = post.says(post.sender, &line);
    assert!(said.contains("She smiles and melts"), "{said}");
    post.game.end();
}

/// Letters are for a player, and for nobody who comes to have the same name.
#[test]
fn letters_go_with_their_player() {
    let mut post = Post::start(2);
    post.leaves(post.friend);
    post.posts();
    assert!(post.letters(FRIEND).exists());
    let friend = post.returns(FRIEND);
    for line in ["5", PASSWORD, "yes", "y"] {
        post.game.types(friend, line);
    }
    assert!(!post.save(FRIEND).exists(), "they are not deleted");
    assert!(!post.letters(FRIEND).exists(), "their letters are there");
    let friend = post.game.make(FRIEND);
    post.game.types(friend, "1");
    let said = post.says(friend, "receive");
    assert!(said.contains("I have nothing in storage for you"), "{said}");

    // Of somebody who was deleted before the server took care of that.
    post.leaves(friend);
    post.posts();
    fs::rename(post.letters(FRIEND), post.letters("propnew")).unwrap();
    let friend = post.plays(FRIEND);
    assert_eq!(post.game.ask(&format!("rename {FRIEND} Propnew")), ["1"]);
    let said = post.says(friend, "receive");
    assert!(said.contains("I have nothing in storage for you"), "{said}");
    post.game.end();
}

/// A thing counts for the limits of the zones wherever it is.
#[test]
fn what_is_in_a_letter_counts() {
    let mut post = Post::start(3);
    let count = post.count();
    let friend = post.friend;
    post.leaves(friend);
    post.posts();
    assert_eq!(post.count(), count);
    post.posts();
    assert_eq!(post.count(), count);
    // Whoever has another name has the same letters.
    let friend = post.plays(FRIEND);
    assert_eq!(post.game.ask(&format!("rename {FRIEND} Propnew")), ["1"]);
    assert_eq!(post.count(), count);
    let said = post.says(friend, "receive");
    assert_eq!(said.matches("She hands you").count(), 2, "{said}");
    assert_eq!(post.count(), count);
    // What is deleted counts no more.
    post.leaves(friend);
    post.says(post.sender, "post biscuit propnew");
    assert_eq!(post.count(), count);
    let friend = post.returns("propnew");
    for line in ["5", PASSWORD, "yes", "y"] {
        post.game.types(friend, line);
    }
    assert_eq!(post.count(), count - 3);
    post.game.end();
    conformance::inventory::behavior::shows_behaviors(
        "letters::what_is_in_a_letter_counts",
        &[conformance::inventory::behavior::Observation::paired(
            "save",
            "mail",
            "letters::what_is_in_a_letter_counts",
            "save:mail",
            "mail_send_and_receive",
            "mail_counts_matched",
            "mail_counts_matched",
        )],
    );
}

/// Whoever stands in a silent room is not told so because of a letter.
#[test]
fn nobody_reads_of_a_silence_that_another_asks_about() {
    let mut post = Post::start(1);
    let friend = post.friend;
    post.game.see(&format!("place {FRIEND} {SILENT}"));
    post.game
        .send(post.sender, &format!("post biscuit {FRIEND}"));
    let mut read = String::new();
    for _ in 0..5 {
        read += &post.game.see("pulse").clients[&friend].text();
    }
    assert!(
        read.contains("You have a package waiting in storage."),
        "{read}"
    );
    assert!(!read.contains("sound"), "{read}");
    // It is silent there all the same.
    let said = post.says(friend, "say hello");
    assert!(said.contains("you can't make a sound!"), "{said}");
    post.game.end();
}

/// A thing is in a save or in a letter, whatever of the files cannot be written, and whenever the server
/// is killed: spec/letters.spock.
#[test]
fn letters_conform_to_their_model() {
    let walks = spock_test("spec/letters.spock")
        .driver("letters-driver", env!("CARGO_BIN_EXE_letters-driver"))
        .env("SESSION", compile::driver("session", Build::Normal))
        .gives(&["mail_cpp", "mail_rust"].map(agrees));
    let steps = ["posts", "hands", "receives", "stops", "is_deleted"];
    for server in ["--cpp", "--rust"] {
        walks.assert_often(server, 20, &steps);
    }
}

/// The files of the two, and what is in them.
type Files = Vec<(PathBuf, Option<Vec<u8>>)>;

fn put_back(files: &Files) {
    for (path, has) in files {
        match has {
            Some(has) => fs::write(path, has).unwrap(),
            None => drop(fs::remove_file(path)),
        }
    }
}

impl Post {
    fn files(&self) -> Files {
        let paths = [self.save(SENDER), self.save(FRIEND), self.letters(FRIEND)];
        let files = paths.into_iter().map(|path| {
            let has = fs::read(&path).ok();
            (path, has)
        });
        files.collect()
    }

    /// How many biscuits there are in the files, and how much gold.
    fn in_files(&mut self) -> (usize, i32) {
        let letters = fs::read(self.letters(FRIEND)).unwrap_or_default();
        let waits = letters.windows(7).any(|part| part == b"biscuit");
        let gold = [SENDER, FRIEND].map(|name| {
            let save = Save::decode(&fs::read(self.save(name)).unwrap());
            save.unwrap().points.gold
        });
        let things = self.saved(SENDER) + self.saved(FRIEND) + usize::from(waits);
        (things, gold.iter().sum())
    }

    /// Does this with the files as they are `before`, and kills the server just before the operation
    /// with this number on one of them. Whether there are that many.
    fn killed_at(&mut self, line: &str, before: &Files, operation: u64) -> bool {
        put_back(before);
        // Whoever is not there gets a letter.
        let is_away = line.starts_with("letter");
        let line = line.replace("letter", "post");
        self.sender = self.plays(SENDER);
        if !is_away {
            self.friend = self.plays(FRIEND);
        }
        let (things, gold) = self.in_files();
        assert_eq!(things, 1);
        let last = self.game.operations().last().expect("they are saved")["n"].clone();
        let at = last.as_u64().unwrap() + operation;
        self.game.see(&format!("disk kills {at}"));
        let who = if line.starts_with("steal") {
            // A god always gets it.
            self.game.see(&format!("set {FRIEND} trust 9"));
            self.friend
        } else if line == "receive" {
            self.friend
        } else {
            self.sender
        };
        let is_killed = self.game.dies_of(who, &line);
        self.game.see("disk works -");
        let (things, gold_now) = self.in_files();
        assert!(things >= 1, "{line}: it is nowhere before {operation}");
        assert!(
            gold_now >= gold || !line.contains("coins"),
            "{line}: {gold_now} of {gold} before {operation}"
        );
        if !is_killed {
            assert_eq!(things, 1, "{line}");
            assert!(gold_now == gold || !line.contains("coins"), "{line}");
        }
        is_killed
    }
}

/// Whatever goes from one player to the other is in one of their files, whenever the server is killed.
#[test]
fn a_kill_on_the_way_loses_nothing() {
    let mut post = Post::of(Game::recorded(Build::Normal, BOTH), 1);
    for who in [post.sender, post.friend] {
        post.says(who, "save");
    }
    let first = post.files();
    let hand = ["give biscuit", "give 1000 coins", "post biscuit"];
    let to_friend = |way: &str| format!("{way} {FRIEND}");
    let mut lines = hand.map(to_friend).to_vec();
    lines.extend(["steal biscuit", "steal coins"].map(|line| format!("{line} {SENDER}")));
    // The last ones, since what waits then is what the friend receives.
    lines.extend([to_friend("letter biscuit"), "receive".to_owned()]);
    for line in lines {
        let before = if line == "receive" {
            post.files()
        } else {
            first.clone()
        };
        post.game.crash();
        let mut operation = 1;
        while post.killed_at(&line, &before, operation) {
            operation += 1;
        }
        // Two files are written, each of them in some steps.
        assert!(operation > 6, "{line} is done after {operation}");
    }
    post.game.end();
}

/// Whichever step is refused when a letter is written and its sender is saved, the thing is in the letter or
/// with the sender, and not with both: a letter is there too when only its folder was not flushed. And the log
/// says so when half a letter is gone.
#[test]
fn a_thing_is_in_the_letter_or_with_its_sender() {
    let mut post = Post::of(Game::recorded(Build::Normal, BOTH), 1);
    for who in [post.sender, post.friend] {
        post.says(who, "save");
    }
    let half = "305419783\nSomebody\npropanna\n0\n0000000000\n\x01\x02";
    fs::write(post.letters(FRIEND), half).unwrap();
    let first = post.files();
    let mut steps = Vec::new();
    for operation in 1.. {
        post.game.crash();
        put_back(&first);
        let sender = post.plays(SENDER);
        let taken_away = |post: &Post| post.game.log().matches("half a letter").count();
        let before = taken_away(&post);
        let line = format!("post biscuit {FRIEND}");
        let (refused, _) = post.game.refused(operation, |game| {
            game.types(sender, &line);
            game.see("run 20");
        });
        let Some(refused) = refused else { break };
        post.says(sender, "save");
        assert_eq!(post.in_files().0, 1, "{refused}");
        let letters = fs::read(post.letters(FRIEND)).unwrap();
        let is_gone = !letters.windows(8).any(|part| part == b"Somebody");
        let told = taken_away(&post) - before;
        assert_eq!(told, usize::from(is_gone), "{refused}");
        steps.push(refused["op"].as_str().unwrap().to_owned());
    }
    // The letter, and then the sender, more than once.
    assert!(steps.len() > SAVE.len(), "{steps:?}");
    assert!(
        steps.chunks(SAVE.len()).all(|save| save == SAVE),
        "{steps:?}"
    );
    post.game.end();
}

/// An item alone, as it is in a letter. `letters::said` compares whole letters with the C++ server, and those
/// that are cut off, but none with an item that is damaged itself.
#[test]
fn an_item_is_read_as_it_was_written() {
    let bow = Item {
        number: 3022,
        values: [1, -2, 3, i32::MIN],
        name: LongText::cut(b"bow long").0,
        description: LongText::cut(&[b'x'; 4095]).0,
        ..Item::default()
    };
    let bytes = write_item(&bow).unwrap();
    assert_eq!(bytes[..4], [33, 0, 206, 11]);
    assert_eq!(read_item(&bytes), Ok((bow.clone(), Vec::new())));
    for length in 0..bytes.len() {
        let damage = read_item(&bytes[..length]).unwrap_err();
        assert_eq!(damage.problem, Problem::Ends, "{length}");
    }
    let mut later = bytes.clone();
    later[0] = 34;
    let damage = read_item(&later).unwrap_err();
    assert_eq!(damage.problem, Problem::Version(34));
    // Somebody has to say that something is behind it.
    let (item, notes) = read_item(&[&bytes[..], b"more"].concat()).unwrap();
    assert_eq!((item, notes.len()), (bow, 1));
}

/// Each line above a letter can be wrong. Which of that the C++ server takes all the same is as read in
/// mail.c, and not compared.
#[test]
fn whatever_else_is_wrong_is_said() {
    let long = [b'x'; 1100];
    for file in [
        &b"305419782\nAnn\nben\n7\n1\nx"[..],
        b"305419783 \nAnn\nben\n7\n1\nx",
        b"3054x",
        b"305419783\nAnn\nben\n7\n-1\nx",
        b"305419783\nAnn\nben\n7\nno\nx",
        b"305419783\nA\0n\nben\n7\n1\nx",
        &[&b"305419783\n"[..], &long, b"\nben\n7\n1\nx"].concat(),
    ] {
        assert_eq!(read(file), Err(Damaged), "{}", file.escape_ascii());
    }
    for (file, item) in [
        (&b"305419783\n\n\n\n +1 x\nx"[..], Some(&b"x"[..])),
        (b"305419783\n\n\n\n-0\nx", None),
        (b"305419783\n\n\n\n99999999999999999999999\nx", None),
    ] {
        let found = read(file).unwrap();
        assert_eq!(found.letters.first().map(|letter| letter.item), item);
    }
}
