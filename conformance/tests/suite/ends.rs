//! What somebody typed and ended the server for everybody, in the whole game.

use std::fs;
use std::process::Command;

use conformance::compile::{self, Build};
use conformance::playable::{PASSWORD, plain_character};
use conformance::save::{Affect, Save};
use conformance::session::both::NEXT_PAGE;
use conformance::session::{Game, hex};
use game::effects::saved::Lost;
use game::skills::Skill;

use crate::shops::found;
use crate::sweep::KNOWN_UNDEFINED;

pub const ROOM: i64 = 373;
/// Somebody whom anybody can kill.
const JANITOR: i32 = 3061;

/// A god who may do everything, alone in a room.
pub fn god(game: &mut Game) -> u32 {
    game.start_again(1);
    let god = game.make("zorbane");
    game.types(god, "1");
    game.see(&format!("place zorbane {ROOM}"));
    game.see("set zorbane trust 9");
    god
}

/// The spell takes what it destroys from whoever carries it, and nobody carried this.
#[test]
fn a_clone_that_fails_ends_what_lies_on_the_floor() {
    let mut game = Game::start(Build::Normal);
    let god = god(&mut game);
    fs::create_dir_all(game.lib().join("zone")).unwrap();
    let list = game.lib().join("zone/Zorbane.zon");
    // A bad range never replaces a good file.
    fs::write(&list, b"saved earlier\n").unwrap();
    for range in ["4 3", "50000 50000", "4294967297 4294967297"] {
        let said = game.types(god, &format!("instazone {range}")).text();
        assert!(said.contains("Instazone <start_room> <end_room>"), "{said}");
        assert_eq!(fs::read(&list).unwrap(), b"saved earlier\n");
    }
    // The biscuits here, each with how many the server counts in the whole game.
    let biscuits = |game: &mut Game| {
        game.types(god, &format!("instazone {ROOM} {ROOM}"));
        let list = fs::read_to_string(&list).unwrap();
        let biscuits = list
            .lines()
            .filter_map(|line| line.strip_prefix("O 0 3013 "));
        let counts = biscuits.map(|rest| rest.split(' ').next().unwrap().parse().unwrap());
        counts.collect::<Vec<u32>>()
    };
    // No zone brings one, and then 95 of 100 spells fail.
    let mut before = None;
    let mut compared = 0;
    for _ in 0..8 {
        for line in ["load obj 3013", "drop biscuit", "restore zorbane"] {
            game.types(god, line);
        }
        let there = biscuits(&mut game);
        assert_eq!(there.len(), 1);
        if let Some(before) = before {
            assert_eq!(there, before);
            compared += 1;
        }
        let read = game.types(god, "cast 'clone' biscuit").text();
        if read.contains("You fail to clone") {
            assert!(biscuits(&mut game).is_empty());
            before = Some(there);
        } else {
            assert!(read.contains("You clone"), "{read:?}");
            game.types(god, "junk biscuit");
            game.types(god, "purge");
            before = None;
        }
    }
    assert!(compared > 0);
    game.end();
}

/// What the server makes without a file has no text for its use, as a piece that falls off somebody in a
/// fight. Whoever copied one ended the server: anybody in the second clan by buying one that lay in its
/// donation room, and a mage by the spell.
#[test]
fn a_piece_of_a_body_can_be_copied() {
    const PREY: &str = "janitor";
    /// A clan that keeps what it was given in a room like any other, north of this one.
    const CLAN: u32 = 2;
    const HALL: u32 = 10417;
    const SHOP: u32 = 10422;
    /// What the killer reads, and by which word one takes it then.
    const PIECES: [(&str, &str); 12] = [
        ("knocks an eye", "eye"),
        ("'s liver out!", "liver"),
        ("'s arm!", "arm"),
        ("'s head!", "head"),
        ("severs a thumb", "thumb"),
        ("severs a finger", "finger"),
        ("'s stomach out!", "stomach"),
        ("'s spine!", "spine"),
        ("'s nose!", "nose"),
        ("'s ear!", "ear"),
        ("knocking the brain", "brain"),
        ("remove a lung", "lung"),
    ];

    let mut game = Game::start(Build::Sanitize);
    let god = god(&mut game);
    // With the strength of a god: other blows only tickle.
    game.types(god, "restore zorbane");
    // One in ten who die loses a piece.
    let falls = (0..1000).find_map(|_| {
        for line in [
            "purge",
            &format!("load mob {JANITOR}"),
            &format!("@set hitpts {PREY} 1"),
        ] {
            game.types(god, line);
        }
        let mut read = game.types(god, &format!("hit {PREY}")).text();
        read += &game.see("run 40").clients[&god].text();
        PIECES.iter().find(|(says, _)| read.contains(says))
    });
    let (_, piece) = falls.expect("nobody lost a piece");
    let takes = game.types(god, &format!("get {piece}")).text();
    assert!(takes.contains("You get"), "{takes:?}");

    game.ask(&format!("opens {CLAN}"));
    game.types(god, &format!("@set gnumber zorbane {CLAN}"));
    game.see(&format!("place zorbane {HALL}"));
    game.types(god, "north");
    game.types(god, &format!("drop {piece}"));
    game.see(&format!("place zorbane {SHOP}"));
    // No zone brings any, and then 5 of 100 spells succeed. Else what was bought is gone.
    let is_cloned = (0..400).any(|_| {
        let buys = game.types(god, &format!("buy {piece}")).text();
        assert!(buys.contains("You buy"), "{buys:?}");
        for line in ["@set con zorbane 18", "restore zorbane"] {
            game.types(god, line);
        }
        let read = game.types(god, &format!("cast 'clone' {piece}")).text();
        let is_cloned = read.contains("You clone");
        assert!(is_cloned || read.contains("You fail to clone"), "{read:?}");
        is_cloned
    });
    assert!(is_cloned);
    assert_eq!(found(&game), Vec::<String>::new());
    game.end();
}

/// What a god gives back to somebody who lost everything fades after five days of the game. If it was
/// on sale then, nobody told the auction, which went on with what the server had freed. And what was in
/// it had no place to go to, for which there was an assert.
#[test]
fn what_fades_is_no_longer_on_sale() {
    let mut game = Game::start(Build::Sanitize);
    god(&mut game);
    let mira = mortal(&mut game);
    let lena = game.make("lena");
    game.types(lena, "1");
    game.see("set lena gold 1000");
    for with_a_biscuit in [false, true] {
        // The hour of a thing is over in the pulse in which it came. What somebody types is done in the
        // first ones, which `run` leaves out: these come in the middle of the hour.
        game.see("run 100");
        game.see(&format!("do zorbane {}", hex(b"reimb mira")));
        if with_a_biscuit {
            game.see("inside mira 3013");
        }
        game.see("wane mira");
        let read = game.types(mira, "auction ring 100").text();
        assert!(read.contains("A new item has been received"), "{read:?}");
        let read = game.types(lena, "auction bid 600").text();
        assert!(read.contains("A bid of"), "{read:?}");
        // An auction lasts 240 pulses.
        let read = game.see("run 150").clients[&lena].text();
        let ended = "Auction cancelled...  The item has vanished!";
        assert!(read.contains(ended), "{read:?}");
        assert!(read.contains("Your money has been returned."), "{read:?}");
        let read = game.types(lena, "auction").text();
        assert!(!read.contains("Current bid"), "{read:?}");
        let fields = game.ask("fields lena");
        assert!(
            fields.iter().any(|field| field == "gold 1000"),
            "{fields:?}"
        );
    }
    let mut reports = game.sanitizer_reports();
    reports.retain(|r| !KNOWN_UNDEFINED.iter().any(|file| r.starts_with(file)));
    assert_eq!(reports, Vec::<String>::new());
    game.end();
}

/// Things are worn at the places 0 to 18. Behind the last, the server read the list of what somebody
/// carries, and ended when it should take that off.
#[test]
fn nobody_takes_off_what_is_at_no_place() {
    let mut game = Game::start(Build::Normal);
    let god = god(&mut game);
    let mira = mortal(&mut game);
    for line in ["load obj 3013", "give biscuit mira"] {
        game.types(god, line);
    }
    let carries = |game: &mut Game| game.types(mira, "inventory").text();
    let before = carries(&mut game);
    assert!(before.contains("biscuit"), "{before:?}");
    for (typed, place) in [
        ("18", "18"),
        ("19", "19"),
        ("20", "20"),
        ("4294967315", "4294967315"),
        ("18,19", "19"),
    ] {
        let read = game.types(mira, &format!("remove {typed}")).text();
        assert!(
            read.contains(&format!("You aren't wearing {place}")),
            "{typed}: {read:?}"
        );
    }
    assert_eq!(carries(&mut game), before);
    game.end();
}

/// The bank of the guilds.
const BANK: i64 = 2637;

/// What names a guild by its number N, and what the server says when there is none.
const OF_GUILDS: [(&str, &str); 4] = [
    ("guild delete N", "thats not a valid guild number"),
    ("guild undelete N", "That is not a valid slot number"),
    (
        "guild description N brave",
        "That is not a valid slot number",
    ),
    ("balance N", "That is not a valid guild number"),
];

/// A god in the bank types it with this number. What they read, if it is not what it should be.
fn names_none(game: &mut Game, god: u32, which: usize, number: i32) -> Option<String> {
    let (line, answer) = OF_GUILDS[which];
    let line = line.replace('N', &number.to_string());
    let read = game.types(god, &line).text();
    (!read.contains(answer)).then(|| format!("{line}: {read:?}"))
}

/// There are 25 guilds. The number behind the last one was taken for one more.
#[test]
fn the_number_behind_the_last_guild_is_none() {
    let mut game = Game::start(Build::Sanitize);
    let god = god(&mut game);
    game.see(&format!("place zorbane {BANK}"));
    let read = game.types(god, "balance 25").text();
    assert!(read.contains("Your guild has collected"), "{read:?}");
    let wrong = (0..OF_GUILDS.len()).filter_map(|which| names_none(&mut game, god, which, 26));
    let mut wrong: Vec<_> = wrong.collect();
    let mut reports = game.sanitizer_reports();
    reports.retain(|r| !KNOWN_UNDEFINED.iter().any(|file| r.starts_with(file)));
    wrong.extend(reports);
    assert_eq!(wrong, Vec::<String>::new());
    game.end();
}

/// A number far from those of the guilds ended the server.
fn takes_no_number_far_away(which: usize) {
    let mut game = Game::start(Build::Normal);
    let god = god(&mut game);
    game.see(&format!("place zorbane {BANK}"));
    for number in [99_999_999, -99_999_999] {
        assert_eq!(names_none(&mut game, god, which, number), None);
    }
    game.end();
}

#[test]
fn nobody_deletes_a_guild_far_away() {
    takes_no_number_far_away(0);
}

#[test]
fn nobody_asks_what_a_guild_far_away_has() {
    takes_no_number_far_away(3);
}

/// The editor took a text of 4,096 bytes, and whoever read one of more than 4,092 ended the server.
#[test]
fn a_room_is_read_back_with_the_longest_text_that_can_be_written() {
    let mut game = Game::start(Build::Normal);
    let god = god(&mut game);
    let rooms = game.lib().join("world/Zorbane");
    let old = game.lib().join("world/sketch");
    let beside = game.lib().join("world/sketch.tmp");
    let previous = game.lib().join("world/sketch.bak");
    fs::write(&old, b"saved earlier\n").unwrap();
    fs::write(&beside, b"another area\n").unwrap();
    for range in ["50000 50000", "4294967297 4294967297"] {
        let said = game.types(god, &format!("rsave {range} sketch")).text();
        assert!(said.contains("I don't know those room #s"), "{said}");
        assert_eq!(fs::read(&old).unwrap(), b"saved earlier\n");
        assert!(!previous.exists());
    }
    for line in [
        "create 40001 40002",
        "goto 40001",
        "edit exit n 40002 7 0",
        "@",
        "edit extra old",
        "one@",
        "edit extra new",
        "two@",
        "rsave 40001 40001 sketch",
    ] {
        game.types(god, line);
    }
    let written = fs::read(&old).unwrap();
    assert_eq!(fs::read(&beside).unwrap(), b"another area\n");
    assert_eq!(fs::read(&previous).unwrap(), b"saved earlier\n");
    assert_eq!(
        written,
        b"#40001\n40001~\nEmpty\n~\n148 0 0\nD0\n~\n~\n5 0 40002\nE\nold~\none~\nE\nnew~\ntwo~\nS\n"
    );
    // Reading past the first room cannot put a door in that room.
    let staged = game.lib().join("world/floor");
    let still = game.lib().join("world/still");
    let once = b"#40001\nElsewhere~\nQuiet~\n148 0 0\nD1\n~\n~\n1 0 40002\nS\n";
    let next = b"#40002\nNext~\nQuiet~\n148 0 0\nS\n";
    fs::write(&staged, [once.as_slice(), next.as_slice()].concat()).unwrap();
    let said = game.types(god, "rload 40002 40002 floor").text();
    assert!(said.contains(".-") && said.contains("Done."), "{said:?}");
    game.types(god, "rsave 40001 40001 still");
    assert_eq!(fs::read(&still).unwrap(), written);
    // Without an end marker for the second room the first also stays as it was.
    fs::write(&staged, [once.as_slice(), &next[..next.len() - 2]].concat()).unwrap();
    let said = game.types(god, "load room 40001 40002 floor").text();
    assert!(said.contains("No rooms were changed."), "{said:?}");
    game.types(god, "rsave 40001 40001 still");
    assert_eq!(fs::read(&still).unwrap(), written);
    // A round trip keeps both descriptions in the same order.
    game.types(god, "rload 40001 40001 sketch");
    game.types(god, "rsave 40001 40001 still");
    assert_eq!(fs::read(&still).unwrap(), written);
    // A bad number cannot change the room or bring any of the others into being.
    for (line, why) in [
        ("edit 40003 name name Elsewhere", "Must be in the format"),
        ("edit 40003 40004 fs 3", "Flags must be"),
        ("edit river east 256", "Usage: edit river"),
        ("edit teleport 256 40002 0", "Usage: edit tele"),
        ("edit teleport 1 40002 2", "[tele-count]"),
        ("edit teleport 1 40002 2 256", "[tele-count]"),
        ("edit tunnel 256", "Usage: edit tunnel"),
        ("edit exdsc west", "That exit doesn't seem to exist."),
    ] {
        let said = game.types(god, line).text();
        assert!(
            said.contains(why) && !said.contains("Ok."),
            "{line}: {said:?}"
        );
    }
    game.types(god, "rsave 40001 40001 still");
    assert_eq!(fs::read(&still).unwrap(), written);
    game.types(god, "rsave 40003 40004 still");
    assert!(fs::read(&still).unwrap().is_empty());
    // Each time, a room with no flags still knows the last flag name.
    for flags in ["0", "none", "brujah_rm", "current"] {
        game.types(god, &format!("edit fs 0 {flags}"));
    }
    game.types(god, "rsave 40001 40001 still");
    assert!(
        fs::read_to_string(&still)
            .unwrap()
            .contains("\n148 262144 0\n")
    );
    let name = "a".repeat(81);
    let said = game.types(god, &format!("edit name {name}")).text();
    assert!(said.contains("String too long - truncated."), "{said:?}");
    game.types(god, "rsave 40001 40001 still");
    let made = fs::read_to_string(&still).unwrap();
    assert_eq!(
        made.lines().nth(1),
        Some(format!("{}~", &name[..80]).as_str())
    );
    // A second builder reads the room while the first has yet to type.
    game.types(god, "create 40003 40003");
    game.see("place zorbane 40003");
    let writer = mortal(&mut game);
    game.see("set mira trust 9");
    game.see("place mira 40003");
    let open = game.lib().join("world/opened");
    game.types(writer, "edit name");
    game.types(writer, ".m");
    game.types(god, "rsave 40003 40003 opened");
    let name = fs::read_to_string(&open).unwrap();
    let first = game.types(god, "stat room").text();
    game.types(writer, "@");
    game.types(writer, "edit description");
    game.types(god, "rsave 40003 40003 opened");
    let description = fs::read_to_string(&open).unwrap();
    let second = game.types(god, "stat room").text();
    game.types(writer, "@");
    assert_eq!(name, "#40003\n~\nEmpty\n~\n148 0 0\nS\n");
    assert_eq!(description, "#40003\n~\nEmpty~\n148 0 0\nS\n");
    assert!(
        first.contains("Room name: , Of zone : 148.")
            && second.contains("Description:")
            && !second.contains("(null)"),
        "{first:?} {second:?}"
    );
    game.types(god, &format!("goto {ROOM}"));
    game.types(god, "edit extra wall");
    let mut lines = 0;
    while !game
        .types(god, &format!("{lines:070}"))
        .text()
        .contains("too long")
    {
        lines += 1;
        assert!(lines < 100, "the editor takes any text");
    }
    let save = format!("rsave {ROOM} {ROOM}");
    let load = format!("rload {ROOM} {ROOM}");
    game.types(god, &save);
    let on_the_wall = || {
        let written = fs::read_to_string(&rooms).unwrap();
        let text = written.split_once("E\nwall~\n").expect("it is written").1;
        text.split_once("~\n").unwrap().0.to_owned()
    };
    let written = on_the_wall();
    // No line has its "\r" in the file.
    assert_eq!(written.len(), 4092 - lines);
    let read = game.types(god, &load).text();
    assert!(
        read.contains("Done.") && !read.contains("too long"),
        "{read:?}"
    );
    game.types(god, &save);
    assert_eq!(on_the_wall(), written);

    // One line more, as an older server or somebody by hand has written it.
    let longer = fs::read_to_string(&rooms).unwrap();
    let longer = longer.replace("E\nwall~\n", "E\nwall~\none line more\n");
    fs::write(&rooms, &longer).unwrap();
    let read = game.types(god, &load).text();
    assert!(read.contains("too long and was cut off"), "{read:?}");
    assert_eq!(fs::read_to_string(&rooms).unwrap(), longer);
    // What is behind it in the file is as it was.
    let read = game.types(god, "look wall").text();
    assert!(read.contains("one line more"), "{read:?}");
    game.end();
}

/// Somebody else who plays, in the same room.
pub fn mortal(game: &mut Game) -> u32 {
    let player = game.make("mira");
    game.types(player, "1");
    game.see(&format!("place mira {ROOM}"));
    player
}

/// All pages of what a line shows. `mark` is in each of them.
fn pages(game: &mut Game, client: u32, line: &str, mark: &str) -> String {
    let mut text = String::new();
    let mut page = game.types(client, line).text();
    assert!(page.contains(mark), "{page}");
    while page.contains(mark) {
        text += &page;
        page = game.types(client, "").text();
    }
    text
}

/// A board of 70 messages with ordinary headlines was too long for its list. Whoever looked at it
/// ended the server, and the next one, too, since the board is in a file.
#[test]
fn a_full_board_shows_every_headline() {
    let mut game = Game::start(Build::Normal);
    let part = |text: &str| {
        let length = (text.len() + 1) as i32;
        [&length.to_le_bytes(), text.as_bytes(), b"\0"].concat()
    };
    let headline = |number: usize| format!("Headline {number:02} of the quests and what they need");
    let message = |number| {
        let line = format!("/Dec 24 18:40 - Zorbane/  {}", headline(number));
        [part(&line), part("A text.\n\r")].concat()
    };
    let messages: Vec<_> = (0..69).map(message).collect();
    let board = [&69i32.to_le_bytes(), &messages.concat()[..]].concat();
    fs::write(game.lib().join("3096.messages"), board).unwrap();
    game.crash();

    let god = god(&mut game);
    game.see("give zorbane 3096");
    game.types(god, "drop board");
    let player = mortal(&mut game);
    // Any player can write the last one.
    for line in [&*format!("write {}", headline(69)), "A text.", "@"] {
        game.types(player, line);
    }
    let list = pages(&mut game, player, "look at board", "Headline");
    assert!(list.len() > 4096 + 500, "{list}");
    assert!(list.contains("There are 70 messages on the board."));
    for number in 0..70 {
        assert_eq!(list.matches(&headline(number)).count(), 1, "{list}");
    }
    game.end();
}

/// The log of the guilds keeps up to 499 entries, and some 120 of them ended the server.
#[test]
fn the_log_of_a_guild_shows_all_that_is_asked_for() {
    let mut game = Game::start(Build::Normal);
    game.start_again(1);
    let player = mortal(&mut game);
    game.see("set mira assistant 2");
    game.ask("guild 400");
    let list = pages(&mut game, player, "guild last 500", "Zorbane");
    for number in 1..=400 {
        let line = format!("Zorbane deposited {} Gold.", 10_000 + number);
        assert_eq!(list.matches(&line).count(), 1, "{line} in {list}");
    }
    game.end();
}

/// `stat` had room for 16,384 letters. And it left out what a room is called, and where it is.
#[test]
fn a_room_full_of_things_is_shown_whole() {
    let mut game = Game::start(Build::Normal);
    let god = god(&mut game);
    let text = game.types(god, "stat room").text();
    for part in [
        "Room name: ",
        "Sector type : ",
        "Special procedure : No",
        "Room flags: ",
    ] {
        assert_eq!(text.matches(part).count(), 1, "{part} in {text}");
    }
    for _ in 0..400 {
        game.see("give zorbane 10938");
    }
    // They read no more pages of the first, and then drop everything.
    for line in ["q", "drop all"] {
        game.types(god, line);
    }
    let mut text = game.types(god, "stat room").text();
    for _ in 0..40 {
        text += &game.types(god, "").text();
    }
    let boots = "gload boots spirit travel traveller travellers";
    assert_eq!(text.matches(boots).count(), 400);
    game.end();
}

/// `mpstat` took an older program for a format. Of a longer program, each of the three commands
/// showed the first page, and it colored what comes after a code.
#[test]
fn a_program_is_shown_as_it_is_written() {
    let mut game = Game::start(Build::Normal);
    let old: Vec<_> = (0..60)
        .map(|n| format!("  say {n}: 100% %s of $n and $CR%n"))
        .collect();
    let write = |file: &str, text: &str| fs::write(game.lib().join(file), text).unwrap();
    write("mobprogs/mobprog.ini", "15102 nudge");
    let program = format!(">greet_prog 80\n{}\n~\n", old.join("\n"));
    write("mobprogs/nudge.prg", &program);
    game.crash();

    let god = god(&mut game);
    for (line, file) in [
        ("mpstat 15102", "mobprogs/nudge.prg"),
        ("mpstat 1800", "progs/mobprogs/newbie/evenita.prg"),
        ("opstat 4", "progs/objprogs/test.prg"),
        ("rpstat 1820", "progs/roomprogs/newbie/exitroom.prg"),
        (
            "rpstat 33396",
            "progs/roomprogs/capture_flag/instructions.prg",
        ),
    ] {
        let mut text = game.types(god, line).text();
        while text.contains(NEXT_PAGE) {
            text = text.replace(NEXT_PAGE, "") + &game.types(god, "").text();
        }
        let program = fs::read_to_string(game.lib().join(file)).unwrap();
        let written = program.lines().filter(|line| line.starts_with(' '));
        for written in written.map(str::trim_end) {
            assert!(text.contains(written), "{written:?} is not in {text}");
        }
    }
    game.end();
}

/// The score did not fit into its buffer. The other two took a name of any length, and one that nobody
/// has.
#[test]
fn everybody_asks_for_their_pkill_score() {
    let mut game = Game::start(Build::Sanitize);
    let god = god(&mut game);
    let player = game.make("mirabel");
    game.types(player, "1");
    game.see(&format!("place mirabel {ROOM}"));

    let score = "Your pkill score is 0.\n\rYou have been killed 0 times.\n\r\
                 Your pkill flag is OFF\n\r";
    let read = game.types(player, "pkill stat").text();
    assert!(read.contains(score), "{read:?}");

    let read = game.types(god, "pkill off nobody").text();
    assert!(read.contains("I don't see that person here"), "{read:?}");
    let is_off = "Your pkill flag has been set off.\n\r";
    let read = game.types(god, "pkill off zorbane").text();
    let (_, behind) = read.split_once(is_off).expect(&read);
    assert!(!behind.contains("flag"), "{read:?}");
    let read = game.types(god, "pkill off mirabel").text();
    assert!(
        read.contains("You have set Mirabel's pkill flag off."),
        "{read:?}"
    );

    // What is behind it is a name, and no choice for the whole game.
    let read = game.types(god, "pkill off arena").text();
    assert!(!read.contains("Arena Pkill is now turned on"), "{read:?}");

    // A god may write so many letters of it.
    let long = "x".repeat(60);
    game.types(god, "load obj 3013");
    game.types(god, &format!("string obj biscuit short {long}"));
    for (choice, answer) in [
        ("stat", "can be looted."),
        ("on", "has been nolooted."),
        ("stat", "can not be looted."),
        ("off", "may now be looted."),
    ] {
        let read = game
            .types(god, &format!("pkill noloot biscuit {choice}"))
            .text();
        assert!(read.contains(&format!("{long} {answer}\n\r")), "{read:?}");
    }
    let mut reports = game.sanitizer_reports();
    reports.retain(|r| !KNOWN_UNDEFINED.iter().any(|file| r.starts_with(file)));
    assert_eq!(reports, Vec::<String>::new());
    game.end();
}

/// The effects of a save with their spell and what they change, in one order.
fn effects_of(save: &Save) -> Vec<(i16, u8)> {
    let effects = save.affects.iter();
    let mut effects: Vec<_> = effects.map(|one| (one.kind, one.location)).collect();
    effects.sort();
    effects
}

/// A god's `stat` looks each effect of a player up in tables. A damaged save can have one that is in
/// none, and what is right was not in each table either.
#[test]
fn a_god_sees_each_effect_of_a_damaged_save() {
    let mut game = Game::start(Build::Sanitize);
    let god = god(&mut game);
    let reports = game.sanitizer_reports();
    let mut save = plain_character("korbath");
    let some = (0..=255).map(|place| (7, place));
    let some = some.chain(
        (-1..=490)
            .chain([i16::MIN, i16::MAX])
            .map(|kind| (kind, 17)),
    );
    let effect = |(kind, location)| Affect {
        kind,
        duration: 9,
        modifier: 1,
        location,
        bitvector: 0,
    };
    save.affects = some.map(effect).collect();
    fs::write(game.lib().join("players.d/k/korbath"), save.encode()).unwrap();

    let (player, _) = game.connect("10.0.0.7");
    game.see("pulse");
    for line in ["korbath", PASSWORD, "", "1"] {
        game.types(player, line);
    }
    let mut text = game.types(god, "stat korbath").text();
    while text.contains(NEXT_PAGE) {
        text = text.replace(NEXT_PAGE, "") + &game.types(god, "").text();
    }
    assert_eq!(game.sanitizer_reports(), reports);
    let known =
        |&(kind, place): &(i16, u8)| Skill::from_number(kind.into()).is_some() && place <= 78;
    let (stay, lost): (Vec<_>, Vec<_>) = effects_of(&save).into_iter().partition(known);
    let shown = |what: &str| text.matches(what).count();
    assert_eq!(
        shown("Spell : '") + shown("Skill : '"),
        stay.len(),
        "{text}"
    );
    assert_eq!(shown("Illegal"), 0, "{text}");
    // The table has names up to 52.
    assert_eq!(shown("Modifies UNDEFINED by 1 points"), 78 - 52, "{text}");
    let log = game.log();
    for (kind, place) in lost {
        let lost = Lost::Unknown(game::save::Effect {
            spell: kind,
            duration: 9,
            modifier: 1,
            applies_to: place.cast_signed(),
            flags: 0,
        });
        let lines = game::player::Adjustment::Effect(lost).lines(b"Korbath");
        assert_eq!(lines.len(), 1);
        let line = std::str::from_utf8(&lines[0]).unwrap();
        assert!(log.contains(line), "{line}");
    }
    game.types(player, "save");
    let file = fs::read(game.lib().join("players.d/k/korbath")).unwrap();
    assert_eq!(effects_of(&Save::decode(&file).unwrap()), stay);
    assert_eq!(game.sanitizer_reports(), reports);
    game.end();
}

/// Words of a player went into arrays that were too small for them: into what the server writes down
/// of a spell, and into the name of a pet, from where they went on into what it writes down of a gift,
/// a gateway, a hypnosis and a fear. The shop takes no such name any more.
#[test]
fn a_word_of_any_length_stays_where_it_belongs() {
    /// A shop with animals.
    const PETS: i64 = 2631;

    let mut game = Game::start(Build::Sanitize);
    let god = god(&mut game);
    game.see(&format!("place zorbane {PETS}"));
    game.see("set zorbane gold 1000000");
    // With "beagle" and a space, 50 letters are one too many.
    for (letters, answer) in [
        (43, "There is no room for that name on the sign."),
        (42, "May you enjoy your pet."),
    ] {
        let line = format!("buy beagle {}", "x".repeat(letters));
        let read = game.types(god, &line).text();
        assert!(read.contains(answer), "{letters}: {read:?}");
    }

    let line = "cast 'locate object' ";
    let line = format!("{line}{}", "x".repeat(254 - line.len()));
    game.types(god, "restore zorbane");
    let read = game.types(god, &line).text();
    assert!(read.contains("You call upon the spirits"), "{read:?}");

    let mut reports = game.sanitizer_reports();
    reports.retain(|r| !KNOWN_UNDEFINED.iter().any(|file| r.starts_with(file)));
    assert_eq!(reports, Vec::<String>::new());
    game.end();
}

/// The bank sends somebody to hunt whoever kills players. For level 50 that is a kind of monster that no
/// file has, and the server ended.
#[test]
fn a_hunter_who_does_not_exist_ends_no_server() {
    const BANK: i64 = 2638;
    const PKILLER: i64 = 1 << 3;

    let mut game = Game::start(Build::Sanitize);
    game.start_again(1);
    let killer = game.make("mirabel");
    game.types(killer, "1");
    game.see(&format!("place mirabel {BANK}"));
    game.see("set mirabel level 50");
    game.see(&format!("set mirabel flags {PKILLER}"));
    // It is so 9 times in 100. That it never is in so many is less likely than 1 in a million.
    let is_hunted = (0..200).any(|_| {
        let read = game.types(killer, "balance").text();
        assert!(read.contains("a poster on the wall"), "{read:?}");
        game.log().contains("Problem loading bounty hunter: 10760")
    });
    assert!(is_hunted, "{}", game.log());
    let read = game.types(killer, "look").text();
    assert!(read.contains("Bank of Sanctuary"), "{read:?}");

    let mut reports = game.sanitizer_reports();
    reports.retain(|r| !KNOWN_UNDEFINED.iter().any(|file| r.starts_with(file)));
    assert_eq!(reports, Vec::<String>::new());
    game.end();
}

/// The marks behind a name, for a god with colors and without. An earlier `who` wrote each of them into
/// the text that it was made from, and the C library may have emptied that first.
#[test]
fn a_god_reads_every_mark_behind_a_name() {
    /// `PLR_PKILLER`, `PLR_LOSER` and `PLR_THIEF`.
    const MARKS: u32 = 1 << 3 | 1 << 4 | 1 << 8;
    /// `PLR_COLOR`.
    const COLOR: u32 = 1 << 12;

    let mut game = Game::start(Build::Normal);
    let god = god(&mut game);
    let player = game.make("mirabel");
    game.types(player, "1");
    game.see("set mirabel trust 5");
    game.types(player, "invis 3");
    game.see(&format!("set mirabel flags {MARKS}"));
    let mut line = |flags| {
        game.see(&format!("set zorbane flags {flags}"));
        let read = game.types(god, "who").text();
        let line = read.lines().find(|line| line.contains("Mirabel"));
        line.unwrap_or_else(|| panic!("{read:?}")).to_owned()
    };
    let [plain, colored] = [0, COLOR].map(&mut line);
    let marks = " (I:  3) (OPEN) (PKILLER) (THIEF)";
    assert!(
        plain.contains("Mirabel the ") && plain.ends_with(marks),
        "{plain:?}"
    );
    let marks = " (I:  3) \u{1b}[31;1m(OPEN)\u{1b}[0m \u{1b}[35;1m(PKILLER)\u{1b}[0m \
                 \u{1b}[34;1m(THIEF)\u{1b}[0m";
    assert!(colored.contains(marks), "{colored:?}");
    assert!(
        colored.split(marks).next().unwrap().contains("Mirabel"),
        "{colored:?}"
    );
    game.end();
}

/// `sprintf`, `strcpy` and `strcat` of the C library do not ask how much room there is. No file of the
/// server calls one of them: `src/bounded.h` puts its own in their place, also where a header of C++
/// comes after it and takes such names away.
#[test]
fn no_file_writes_a_text_without_asking_for_room() {
    let mut calls = Vec::new();
    let mut writes = 0;
    for file in fs::read_dir(compile::sources(Build::Normal)).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_none_or(|kind| kind != "o") {
            continue;
        }
        let output = Command::new("nm").arg("-u").arg(&path).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        let names = String::from_utf8_lossy(&output.stdout).into_owned();
        // On Ubuntu and on a Mac, `__sprintf_chk` stands for `sprintf`.
        let plain = |line: &str| {
            let name = line.rsplit(' ').next().unwrap().trim_start_matches('_');
            name.trim_end_matches("_chk").to_owned()
        };
        for name in names.lines().map(plain) {
            if ["sprintf", "strcpy", "stpcpy", "strcat", "gets"].contains(&&*name) {
                calls.push(format!("{} calls {name}", path.display()));
            }
            writes += usize::from(name == "vsnprintf");
        }
    }
    assert_eq!(calls, Vec::<String>::new());
    assert!(writes > 60, "only {writes} files write a text");
}
