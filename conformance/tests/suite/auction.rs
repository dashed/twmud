//! Who the auction and the vote are about may change shape, die or lose the line before they
//! end. What they are owed goes to them, wherever they are, and nothing is done with a
//! character that the server has freed (patch 0080): it runs with the sanitizers, which stop it
//! at the first use of one.

use std::fs;
use std::time::Duration;

use conformance::compile::Build;
use conformance::playable::{PASSWORD, character};
use conformance::save::{Object, Save};
use conformance::server::{Client, Server, World, tail};
use ephyra::Source;

use crate::sweep::KNOWN_UNDEFINED;

const SELLER: &str = "propaseller";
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
