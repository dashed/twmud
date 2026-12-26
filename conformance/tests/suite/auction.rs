//! Who the auction and the vote are about may change shape, die or lose the line before they
//! end. What they are owed goes to them, wherever they are, and nothing is done with a
//! character that the server has freed (patch 0080): it runs with the sanitizers, which stop it
//! at the first use of one. What their save cannot take waits for them.

use std::fs;
use std::time::Duration;

use conformance::compile::Build;
use conformance::playable::{PASSWORD, character};
use conformance::save::{Object, Save};
use conformance::server::{Client, Server, World, tail};
use conformance::session::{self, Game, hex, state};
use ephyra::Source;
use serde_json::json;
use spock_trace::{Spec, Trace};

use crate::save_trace::SAVE;
use crate::sweep::KNOWN_UNDEFINED;

/// Of another letter than the buyer: the recorder counts whatever is done to the folder of a letter as done to
/// the save that it watches.
const SELLER: &str = "vendorpropa";
const BUYER: &str = "propabuyer";
const RIVAL: &str = "proparival";
const GOD: &str = "propagod";
/// SPELL_POLY_SELF, which a mage has.
const POLYMORPH: usize = 99;
/// An auction takes 240 pulses and a vote more, of a server with the sanitizers.
const PATIENCE: Duration = Duration::from_secs(240);

struct House<'w> {
    world: &'w World,
    server: Option<Server<'w>>,
    god: Client,
}

/// A world with the four players in it. The seller has a dagger, the others 1,000 gold.
fn world(label: &str) -> World {
    let world = World::new(label);
    for name in [SELLER, BUYER, RIVAL, GOD] {
        let mut save = character(&mut Source::new(3, 30));
        save.name = name.into();
        save.short_descr = name.into();
        save.flags = 0;
        save.channels = 0;
        save.affects.clear();
        save.objects.clear();
        save.class = 1;
        save.level = [0; 16];
        save.level[0] = 40;
        save.max_level = save.level;
        save.skills = vec![(0, 0); 200];
        save.skills[POLYMORPH] = (90, 0);
        (save.points.mana, save.points.max_mana) = (500, 500);
        (save.points.hit, save.points.max_hit) = (100, 100);
        (save.points.gold, save.points.bank) = (1_000, 0);
        if name == SELLER {
            save.points.gold = 0;
            save.objects = vec![Object {
                vnum: 8,
                type_flag: 5,
                wear_flags: 1,
                weight: 1,
                durability: 100,
                name: "dagger".into(),
                short: "a dagger".into(),
                description: "A dagger lies here.".into(),
                position: -1,
                ident: 1,
                ..Object::default()
            }];
        }
        if name == GOD {
            save.trust = 9;
            save.god_info = [1, -1];
        }
        fs::write(world.save_path(name), save.encode()).unwrap();
    }
    world
}

impl<'w> House<'w> {
    fn open(world: &'w World) -> House<'w> {
        let mut server = world.launch(Build::Sanitize, |command| World::hurry(command, 20_000));
        assert!(server.wait_until_ready(), "{}", tail(&world.log(), 30));
        let god = enter(&server, GOD);
        House {
            world,
            server: Some(server),
            god,
        }
    }

    fn player(&self, name: &str) -> Client {
        enter(self.server.as_ref().unwrap(), name)
    }

    /// `name` has a dagger for sale, and `first` has bid 600 gold.
    fn sale(&self, seller: &mut Client, buyer: &mut Client) {
        seller.send("auction dagger 100");
        seller.expect("A new item has been received");
        buyer.send("auction bid 600");
        buyer.expect("A bid of");
    }

    /// The gold and the items in each of the saves, after everybody has left.
    fn close(mut self, names: &[&str]) -> Vec<(i32, usize)> {
        self.server.take().unwrap().stop();
        let mut reports = self.world.sanitizer_reports();
        reports.retain(|r| !KNOWN_UNDEFINED.iter().any(|file| r.starts_with(file)));
        assert_eq!(reports, Vec::<String>::new());
        let of = |name: &&str| {
            let save = Save::decode(&fs::read(self.world.save_path(name)).unwrap()).unwrap();
            (save.points.gold + save.points.bank, save.objects.len())
        };
        names.iter().map(of).collect()
    }
}

fn enter(server: &Server, name: &str) -> Client {
    let mut client = server.connect();
    client.log_in(name, PASSWORD);
    client.enter_game();
    client
}

/// What no line of a player brings, but time.
fn the_clock_brings(client: &mut Client, text: &str) {
    let seen = client.wait_for(&[text], PATIENCE);
    assert!(
        seen.is_some(),
        "no {text:?}:\n{}",
        tail(&client.transcript(), 25)
    );
}

/// Turn into an orc. One try in ten fails, because no skill counts for more than 90.
fn change_shape(client: &mut Client) {
    loop {
        client.send("cast 'polymorph self' orc");
        let answers = ["You lost your concentration", "You polymorph into"];
        match client.wait_for(&answers, PATIENCE) {
            Some((0, _)) => {}
            Some(_) => return,
            None => panic!("no orc:\n{}", tail(&client.transcript(), 25)),
        }
    }
}

#[test]
fn who_trades_as_an_orc_and_dies_gets_their_due() {
    let world = world("orcsdie");
    let mut house = House::open(&world);
    let [mut seller, mut buyer] = [SELLER, BUYER].map(|name| house.player(name));
    change_shape(&mut seller);
    change_shape(&mut buyer);
    house.sale(&mut seller, &mut buyer);
    for (name, dead) in [(SELLER, &mut seller), (BUYER, &mut buyer)] {
        house.god.send(format!("kill {name}"));
        dead.expect("Pick one: ");
    }
    the_clock_brings(&mut house.god, "Auction Concluded.");
    let ends = house.close(&[SELLER, BUYER]);
    // What the buyer had left when they died is in their bank, as for whoever dies in their own body.
    assert_eq!(ends, [(600, 0), (400, 1)], "gold and items");
    world.delete();
}

#[test]
fn a_bid_comes_back_to_the_shape_that_plays() {
    let world = world("refund");
    let mut house = House::open(&world);
    let [mut seller, mut buyer, mut rival] = [SELLER, BUYER, RIVAL].map(|name| house.player(name));
    house.sale(&mut seller, &mut buyer);
    change_shape(&mut buyer);
    rival.send("auction bid 900");
    rival.expect("A bid of");
    change_shape(&mut seller);
    the_clock_brings(&mut house.god, "Auction Concluded.");
    for shaped in [&mut seller, &mut buyer] {
        shaped.send("return");
        shaped.expect("You return to your original form.");
    }
    let ends = house.close(&[SELLER, BUYER, RIVAL]);
    assert_eq!(ends, [(900, 0), (1_000, 0), (100, 1)], "gold and items");
    world.delete();
}

#[test]
fn a_bid_comes_back_when_the_seller_is_gone() {
    let world = world("noseller");
    let mut house = House::open(&world);
    let [mut seller, mut buyer] = [SELLER, BUYER].map(|name| house.player(name));
    house.sale(&mut seller, &mut buyer);
    seller.hang_up();
    buyer.expect("Someone stole the seller!");
    buyer.expect("Your money has been returned.");
    house.god.expect("Someone stole the seller!");
    let ends = house.close(&[SELLER, BUYER]);
    assert_eq!(ends, [(0, 0), (1_000, 0)], "gold and items");
    world.delete();
}

/// Also when they take another shape after the bid, and when somebody makes them bid whose line
/// has dropped already.
#[test]
fn an_auction_ends_with_the_line_or_the_life_of_a_bidder() {
    let world = world("bidder");
    let mut house = House::open(&world);
    let [mut seller, mut buyer, mut rival] = [SELLER, BUYER, RIVAL].map(|name| house.player(name));
    house.sale(&mut seller, &mut buyer);
    change_shape(&mut buyer);
    buyer.hang_up();
    seller.expect("The auctioneer appears before you to return");

    rival.hang_up();
    house.god.expect("has lost");
    seller.send("auction dagger 100");
    seller.expect("A new item has been received");
    house.god.send(format!("force {RIVAL} auction bid 600"));
    house.god.expect("A bid of");
    house.god.send(format!("kill {RIVAL}"));
    seller.expect("The auctioneer appears before you to return");
    let ends = house.close(&[SELLER]);
    assert_eq!(ends, [(0, 1)], "gold and items");
    world.delete();
}

#[test]
fn a_nominee_who_is_gone_cannot_win_the_vote() {
    let world = world("vote");
    let mut house = House::open(&world);
    let [mut buyer, mut rival] = [BUYER, RIVAL].map(|name| house.player(name));
    let god = &mut house.god;
    for name in [BUYER, RIVAL] {
        god.send(format!("nominate {name}"));
        god.expect("added to nominees");
    }
    rival.hang_up();
    god.expect("has lost");
    god.send(format!("kill {RIVAL}"));
    god.expect("Ah! The blood!");
    god.send("vote");
    let list = god.expect("***********************************");
    assert!(list.contains("votes: propabuyer"), "{list:?}");
    assert!(!list.contains("votes: proparival"), "{list:?}");

    god.send("vote start");
    god.expect("A new vote has started");
    god.send(format!("vote {BUYER}"));
    god.expect("Thank you for your vote");
    buyer.send("quit");
    buyer.expect("Pick one: ");
    buyer.send("0");
    assert!(!buyer.is_open(PATIENCE));
    the_clock_brings(god, "The Winner has left TW, no reward can be given");
    house.close(&[]);
    world.delete();
}

/// A chain helm, for which nobody is too weak.
const HELM: i32 = 3078;
const ORC: i32 = 4004;
const TEMPLE: i64 = 3001;
const WAITS: &str = "It waits for you.";
const COMES: &str = "You get what the game could not store for you.";
const CONCLUDED: &str = "Auction Concluded.";

/// The same trade in the whole game without its clock, where the disk can refuse what becomes of the save
/// of the buyer.
struct Hall {
    game: Game,
    seller: u32,
    buyer: u32,
}

impl Hall {
    fn open() -> Hall {
        let mut game = Game::recorded(Build::Sanitize, BUYER);
        game.start_again(1);
        let god = game.make(GOD);
        game.types(god, "1");
        game.see(&format!("set {GOD} trust 9"));
        let [seller, buyer] = [SELLER, BUYER].map(|name| {
            let who = game.make(name);
            game.types(who, "1");
            who
        });
        let mut hall = Hall {
            game,
            seller,
            buyer,
        };
        hall.begins();
        hall
    }

    /// Both have 1,000 coins and nothing else, and are in the game. In the zone in which they come into it
    /// nobody of their level dies.
    fn begins(&mut self) {
        for name in [SELLER, BUYER] {
            self.game.see(&format!("place {name} {TEMPLE}"));
            self.game.see(&format!("empties {name}"));
            self.game.see(&format!("set {name} gold 1000"));
            self.game.see(&format!("set {name} bank 0"));
        }
    }

    /// Something is on sale, by the first of its words, and the buyer has bid 600 for it and is at the menu.
    /// Nobody can leave who has bid, but whoever dies in another shape is still in the auction.
    fn sale(&mut self, thing: &str) {
        self.game.see(&format!("shape {BUYER} {ORC}"));
        let sells = self
            .game
            .types(self.seller, &format!("auction {thing} 100"));
        assert!(sells.text().contains("A new item"), "{}", sells.text());
        // Whoever has just taken a shape has to wait before the next line that they type.
        let bids = format!("do {BUYER} {}", hex(b"auction bid 600"));
        for (request, read) in [(bids, "A bid of"), (format!("kill {BUYER}"), "Pick one: ")] {
            let text =
                [&*request, "pulse"].map(|ask| self.game.see(ask).clients[&self.buyer].text());
            assert!(text.concat().contains(read), "{request}: {text:?}");
        }
    }

    /// The first step of what becomes of the save of the buyer is refused as the seller reads this.
    fn refuses_until(&mut self, read: &str) {
        let (seller, buyer) = (self.seller, self.buyer);
        let (refused, text) = self
            .game
            .refused(1, |game| until(game, seller, buyer, read));
        assert!(refused.is_some() && text.contains(WAITS), "{text}");
    }

    fn comes_back(&mut self) {
        self.game.types(self.buyer, "1");
    }

    /// Two rounds of the auction.
    fn waits(&mut self) -> String {
        self.game.see("run 200").clients[&self.buyer].text()
    }

    /// The gold and the number of things in a save. What somebody had in hand when they died is in the bank.
    fn saved(&self, name: &str) -> (i32, usize) {
        let path = format!("players.d/{}/{name}", &name[..1]);
        let save = Save::decode(&fs::read(self.game.lib().join(path)).unwrap()).unwrap();
        (save.points.gold + save.points.bank, save.objects.len())
    }

    fn has(&mut self, thing: &str) -> bool {
        let text = self.game.types(self.buyer, "inventory").text();
        text.contains(thing)
    }

    fn close(self) {
        let mut reports = self.game.sanitizer_reports();
        reports.retain(|r| !KNOWN_UNDEFINED.iter().any(|file| r.starts_with(file)));
        assert_eq!(reports, Vec::<String>::new());
        self.game.end();
    }
}

fn until(game: &mut Game, who: u32, other: u32, read: &str) -> String {
    let mut all = String::new();
    // An auction has 240 pulses, and a vote 400.
    for _ in 0..30 {
        let seen = game.see("run 20");
        all += &seen.clients[&other].text();
        if seen.clients[&who].text().contains(read) {
            return all;
        }
    }
    panic!("nobody reads {read:?}: {all}");
}

/// Both servers take these steps. The disk of the Rust one can also fail while checking the swap.
pub(crate) fn paid_once(trace: &Trace) {
    const SPEC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../spec/debt.spock");
    Spec::new(SPEC, Some("sale"))
        .check(trace)
        .unwrap_or_else(|why| panic!("{why}\n{}", trace.text()));
}

/// Whichever step of the save is refused, the buyer has what they paid for in the end, and once. And as
/// soon as it is sold, neither the thing nor the gold is in the save of the other one.
#[test]
fn what_a_save_cannot_take_waits() {
    let mut hall = Hall::open();
    let mut steps = Vec::new();
    for operation in 1.. {
        hall.game.see(&format!("give {SELLER} {HELM}"));
        hall.sale("helm");
        let (seller, buyer) = (hall.seller, hall.buyer);
        let trace = Trace::new();
        let (gold, items) = hall.saved(BUYER);
        trace.init(json!({"buyer": gold, "in_save": items}));
        let amounts = |hall: &Hall| {
            let (buyer, in_save) = hall.saved(BUYER);
            let seller = hall.saved(SELLER).0 - 1000;
            json!({"seller": seller, "buyer": buyer, "in_save": in_save})
        };
        let (refused, read) = hall
            .game
            .refused(operation, |game| until(game, seller, buyer, CONCLUDED));
        let refused = refused.map(|refused| refused["op"].as_str().unwrap().to_owned());
        steps.extend(refused.clone());
        // When only the last step fails the new save is there.
        let is_there = refused.is_none() || steps.len() == SAVE.len();
        trace.step("sold", [is_there, true], amounts(&hall));
        assert_eq!(hall.saved(SELLER), (1600, 0), "{refused:?}");
        assert_eq!(hall.saved(BUYER), (400, usize::from(is_there)), "{steps:?}");
        assert_eq!(read.contains(WAITS), !is_there, "{refused:?}: {read}");
        hall.waits();
        trace.step("retry", (), amounts(&hall));
        paid_once(&trace);
        assert_eq!(hall.saved(BUYER), (400, 1), "{refused:?}");
        hall.comes_back();
        hall.begins();
        if refused.is_none() {
            break;
        }
    }
    assert_eq!(steps, SAVE);
    hall.close();
}

/// Whoever comes back before the next round has it in their hands then, a hero point too. For whoever is
/// deleted nothing waits, and what fades meanwhile is gone.
#[test]
fn what_waits_is_for_whoever_was_owed_it() {
    let mut hall = Hall::open();
    hall.game.see(&format!("give {SELLER} {HELM}"));
    hall.sale("helm");
    hall.refuses_until(CONCLUDED);
    hall.comes_back();
    assert!(!hall.has("chain helm"));
    assert!(hall.waits().contains(COMES));
    assert!(hall.has("chain helm"));
    assert_eq!(hall.saved(BUYER), (400, 1));

    hall.begins();
    let god = hall.game.connect("127.0.0.1").0;
    hall.game.types(god, GOD);
    for line in [session::PASSWORD, "", "1"] {
        hall.game.types(god, line);
    }
    hall.game.types(god, &format!("nominate {BUYER}"));
    hall.game.types(god, "vote start");
    hall.game.types(hall.seller, &format!("vote {BUYER}"));
    hall.game.types(hall.buyer, "quit");
    hall.refuses_until("Winner");
    let hero = |hall: &Hall| {
        let path = format!("players.d/{}/{BUYER}", &BUYER[..1]);
        let save = fs::read(hall.game.lib().join(path)).unwrap();
        Save::decode(&save).unwrap().points.hero
    };
    let had = hero(&hall);
    hall.waits();
    assert_eq!(hero(&hall), had + 1);
    hall.comes_back();

    // It comes back at the pulse in which it came, which is a little after the sale.
    hall.begins();
    hall.game.see(&format!("place {GOD} {TEMPLE}"));
    hall.game.see("run 250");
    let line = hex(format!("reimb {SELLER}").as_bytes());
    hall.game.see(&format!("do {GOD} {line}"));
    hall.game.see(&format!("wane {SELLER}"));
    hall.sale("ring");
    hall.refuses_until(CONCLUDED);
    hall.waits();
    assert_eq!(hall.saved(BUYER), (400, 0));
    hall.comes_back();

    hall.begins();
    hall.game.see(&format!("give {SELLER} {HELM}"));
    hall.sale("helm");
    hall.refuses_until(CONCLUDED);
    hall.game.types(hall.buyer, "5");
    let leaves = hall.game.types(hall.buyer, "yes");
    assert_eq!(leaves.state, None, "they are deleted: {}", leaves.text());
    hall.buyer = hall.game.make(BUYER);
    hall.comes_back();
    hall.waits();
    assert!(!hall.has("chain helm"));
    hall.close();
}

/// Of numbers as high as a purse holds, too: a bid is 100 coins above the last one, or above what the seller
/// wants, and nobody can want more than leaves room for that.
#[test]
fn a_price_leaves_room_for_a_bid() {
    const MOST: i32 = i32::MAX;
    let mut hall = Hall::open();
    let (seller, buyer) = (hall.seller, hall.buyer);
    let game = &mut hall.game;
    game.see(&format!("give {SELLER} {HELM}"));
    game.see(&format!("set {BUYER} gold {MOST}"));
    for (who, line, reads) in [
        (
            seller,
            format!("auction helm {}", MOST - 99),
            "What kind of minimum bid",
        ),
        (seller, format!("auction helm {}", MOST - 100), "A new item"),
        (
            buyer,
            format!("auction bid {}", MOST - 1),
            "You must bid at least 100",
        ),
        (buyer, format!("auction bid {MOST}"), "A bid of"),
        (buyer, "auction bid 500".into(), "You must bid at least 100"),
    ] {
        let read = game.types(who, &line).text();
        assert!(read.contains(reads), "{line}: {read}");
    }
    hall.close();
}

/// So many can be nominated, and only players. Whoever has voted has voted, also after coming back and with
/// another name.
#[test]
fn a_vote_counts_once_per_player() {
    const NOMINEES: usize = 100;
    const IN_TIME: &str = "Thank you for your vote";
    const NEW: &str = "Propanew";
    let mut game = Game::start(Build::Sanitize);
    game.start_again(1);
    let letters = || (b'a'..=b'z').map(char::from);
    let names = letters().flat_map(|one| letters().map(move |two| format!("propel{one}{two}")));
    let names: Vec<String> = [GOD.to_owned()]
        .into_iter()
        .chain(names)
        .take(NOMINEES + 1)
        .collect();
    let players: Vec<u32> = names.iter().map(|name| game.make(name)).collect();
    for &player in &players {
        game.types(player, "1");
    }
    game.see(&format!("set {GOD} trust 9"));
    let god = players[0];
    let reads = |game: &mut Game, who: u32, line: &str, read: &str| {
        let text = game.types(who, line).text();
        assert!(text.contains(read), "{line}: {text}");
    };

    reads(&mut game, god, "nominate grocer", "not present");
    // A monster with the name of a player does not stand before them.
    game.ask(&format!("comes {} {ORC} {TEMPLE}", names[1]));
    for name in &names[..NOMINEES] {
        let read = format!("Player {name} added");
        let text = game.types(god, &format!("nominate {name}")).text();
        assert!(text.to_lowercase().contains(&read.to_lowercase()), "{text}");
    }
    let (last, name) = (players[NOMINEES], &names[NOMINEES]);
    reads(&mut game, god, &format!("nominate {name}"), "as many");

    reads(&mut game, god, "vote start", "A new vote has started");
    for &player in &players[1..] {
        reads(&mut game, player, &format!("vote {GOD}"), IN_TIME);
    }
    reads(&mut game, god, &format!("vote {}", names[1]), IN_TIME);

    let twice = "you have already voted once";
    reads(&mut game, last, "quit", "");
    let left = game.types(last, "0");
    assert_eq!(left.state, None, "they are gone: {}", left.text());
    let back = game.connect("10.0.0.1").0;
    game.see("pulse");
    game.types(back, name);
    let mut comes = game.types(back, session::PASSWORD).state;
    while comes == Some(state::NEWS) {
        comes = game.types(back, "").state;
    }
    assert_eq!(comes, Some(state::MENU));
    game.types(back, "1");
    reads(&mut game, back, &format!("vote {GOD}"), twice);
    game.types(god, &format!("string char {} name {NEW}", names[2]));
    reads(&mut game, god, "vote", &format!("votes: {NEW}"));
    reads(&mut game, players[2], &format!("vote {GOD}"), twice);
    reads(&mut game, god, "vote", &format!("{NOMINEES} votes: "));

    let reports = game.sanitizer_reports();
    let mut new = reports
        .iter()
        .filter(|r| !KNOWN_UNDEFINED.iter().any(|file| r.starts_with(file)));
    assert_eq!(new.next(), None);
    game.end();
}

/// "Winner chosen by random": each of them wins now and then.
#[test]
fn a_tie_is_decided_by_chance() {
    let mut hall = Hall::open();
    let (seller, buyer) = (hall.seller, hall.buyer);
    let god = hall.game.connect("127.0.0.1").0;
    for line in [GOD, session::PASSWORD, "", "1"] {
        hall.game.types(god, line);
    }
    let mut won = [SELLER, BUYER].map(|_| false);
    for _ in 0..20 {
        for name in [SELLER, BUYER] {
            hall.game.types(god, &format!("nominate {name}"));
        }
        hall.game.types(god, "vote start");
        for (who, name) in [(seller, BUYER), (buyer, SELLER)] {
            hall.game.types(who, &format!("vote {name}"));
        }
        let read = until(&mut hall.game, seller, buyer, "WINNER");
        assert!(read.contains("We have a TIE!"), "{read}");
        for (won, name) in won.iter_mut().zip([SELLER, BUYER]) {
            *won |= read
                .to_lowercase()
                .contains(&format!("winner {name} winner"));
        }
        if won == [true; 2] {
            break;
        }
    }
    assert_eq!(won, [true; 2], "who has won");
    hall.close();
}

/// Whoever has connected last is the first whose connection is closed.
#[test]
fn everybody_has_back_what_is_on_sale_when_the_game_ends() {
    for [first, second] in [[SELLER, BUYER], [BUYER, SELLER]] {
        let world = world("reboot");
        let house = House::open(&world);
        let mut both = [first, second].map(|name| (name, house.player(name)));
        both.sort_by_key(|(name, _)| *name != SELLER);
        let [(_, seller), (_, buyer)] = &mut both;
        house.sale(seller, buyer);
        let ends = house.close(&[SELLER, BUYER]);
        assert_eq!(ends, [(0, 1), (1_000, 0)], "gold and items");
        world.delete();
    }
}
