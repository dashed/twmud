//! Whoever buys, sells and asks in a shop: `game::shops` must say, take and hand over what the server's
//! own shop.c does.

use conformance::land::Own;
use conformance::scratch_for_process;
use conformance::shops::{Goods, Trade, Ware};
use conformance::world::NOW;
use game::calendar::hour::Calendar;
use game::effects::numbers::{Numbers, Strength};

use super::asking::clock;
use super::socials::{deeds, server};
use super::*;

const BUY: u16 = 56;
const SELL: u16 = 57;
const VALUE: u16 = 58;
const LIST: u16 = 59;

const PLR_ECHO: i64 = 1 << 9;
const PLR_NOTELL: i64 = 1 << 7;
const AFF_SILENCE: i64 = 1 << 21;
const SILENCE: i64 = 1 << 10;
const ITEM_INVISIBLE: u64 = 1 << 5;
const ITEM_NODROP: u64 = 1 << 7;

/// The keepers, and those who come to them.
const KEEPERS: [usize; 2] = [0, 1];
const CUSTOMERS: [usize; 2] = [2, 3];

/// The number, the names, the kind, the cost and the four values. All are things.
/// The last two are those that everybody makes.
const KINDS: [(i32, &str, i8, i32, [i32; 4]); 11] = [
    (1, "lamp brass", 1, 10, [0, 0, 24, 0]),
    (2, "wand oak", 3, 5_000, [10, 10, 10, 44]),
    (3, "staff ash", 4, 7_600, [10, 10, 5, 38]),
    (4, "sword long", 5, 5_001, [0, 3, 8, 3]),
    (5, "shield", 9, 100, [2, 8, 0, 0]),
    (6, "rag", 13, 2, [0; 4]),
    (7, "bottle", 17, 4, [8, 8, 5, 0]),
    (8, "gem", 8, 2_000_000, [0; 4]),
    (9, "air", 12, 0, [0; 4]),
    (3_050, "scroll identify", 2, 2_000, [10, 0, 0, 0]),
    (4_102, "scroll old", 2, 700, [10, 0, 0, 0]),
];

#[derive(Clone, Debug)]
struct Case {
    scene: Scene,
    goods: Goods,
    hour: usize,
    /// They come into the world as a new monster does.
    open: bool,
    wares: Vec<(usize, Ware)>,
    coins: Vec<u32>,
    trades: Vec<Trade>,
}

fn items(lamp_price: i32) -> String {
    let kind = |(number, names, kind, cost, [a, b, c, d]): &(i32, &str, i8, i32, [i32; 4])| {
        let short = match *names {
            "lamp brass" => "~NA lamp",
            names => names,
        };
        format!(
            "#{number}\n{names} thing~\n{short}~\nIt lies here.~\n~\n{kind} 0 1\n{a} {b} {c} {d}\n\
             {} {cost} 0\n0 0 0\n",
            number % 7
        )
    };
    let mut kinds = KINDS;
    kinds[0].3 = lamp_price;
    kinds.iter().map(kind).collect()
}

/// The shop of a keeper in the first room or in the second.
fn some_shop(g: &mut Source, keeper: usize, room: i64) -> String {
    let mut lines = vec![format!("#{keeper}~")];
    for _ in 0..5 {
        let sells = match g.bool_with(0.3) {
            true => -1,
            false => g.pick(&KINDS).0,
        };
        lines.push(sells.to_string());
    }
    lines.push((*g.pick(&["1.0", "1.15", "2.5", "0.3", "0.0"])).to_owned());
    lines.push((*g.pick(&["1.0", "0.15", "0.9", "3.0", "0.0"])).to_owned());
    for _ in 0..5 {
        lines.push(g.pick(&[1, 2, 3, 4, 5, 8, 9, 13, 17, 0]).to_string());
    }
    let mut says = |plain: &str, others: &[&str]| {
        let text = match g.bool_with(0.6) {
            true => plain,
            false => *g.pick(others),
        };
        lines.push(format!("{text}~"));
    };
    let of_the_name = [
        "Nope, sorry %s, not today.",
        "%s, no 100%% of it.",
        "  %s  Sorry!",
        "Nothing for you.",
        "",
    ];
    for plain in [
        "%s No such ware.",
        "%s You have none.",
        "%s I buy no such ware.",
        "%s I am broke.",
        "%s You are poor.",
    ] {
        says(plain, &of_the_name);
    }
    let of_the_price = ["That is %s's for %d!", "%s Thanks.", "Thanks.", "%s%d"];
    says("%s That makes %d.", &of_the_price);
    says("%s You get %d.", &of_the_price);
    lines.push(g.int(0..=2).to_string());
    lines.push(g.int(0..=2).to_string());
    lines.push((keeper + 1).to_string());
    lines.push("0".into());
    lines.push(room.to_string());
    let hours: &[[i32; 4]] = &[
        [0, 28, 0, 0],
        [0, 28, 0, 0],
        [0, 28, 0, 0],
        [0, 28, 0, 0],
        [0, 28, 0, 0],
        [0, 28, 0, 0],
        [8, 11, 14, 20],
        [6, 22, 0, 0],
        [12, 10, 11, 9],
    ];
    lines.extend(g.pick(hours).iter().map(ToString::to_string));
    lines.push(
        g.pick(&[0, 100, 15_000, 2_000_000_000, i32::MAX])
            .to_string(),
    );
    lines.join("\n") + "\n"
}

fn some_ware(g: &mut Source, who: usize) -> Ware {
    let common = &KINDS[KINDS.len() - 2..];
    let (number, _, kind, cost, values) = match CUSTOMERS.contains(&who) && g.bool_with(0.15) {
        true => *g.pick(common),
        false => *g.pick(&KINDS),
    };
    let mut ware = Ware {
        number,
        cost,
        weight: *g.pick(&[1, 1, 1, 5, 60, 400]),
        kind,
        level: 0,
        flags: 0,
        values,
    };
    if g.bool_with(0.35) {
        ware.cost = *g.pick(&[-1, 0, 1, 7, 2_300, 1_999_999, i32::MAX]);
    }
    if g.bool_with(0.5) {
        ware.values = std::array::from_fn(|_| *g.pick(&[-1, 0, 1, 2, 3, 8, 10, 16, 40]));
    }
    for (flag, likely) in [(ITEM_INVISIBLE, 0.1), (ITEM_NODROP, 0.07)] {
        if g.bool_with(likely) {
            ware.flags |= flag;
        }
    }
    ware
}

/// What somebody types behind a command: most often the name of something that is there.
fn some_words(g: &mut Source, there: &[i32]) -> String {
    let names: Vec<_> = KINDS.iter().map(|kind| kind.1).collect();
    let is_there = |kind: &&(i32, &'static str, i8, i32, [i32; 4])| there.contains(&kind.0);
    let there: Vec<_> = KINDS.iter().filter(is_there).map(|kind| kind.1).collect();
    let first = |names: &str| names.split(' ').next().unwrap().to_owned();
    let name = match g.int(0..10) {
        0..3 => "thing".to_owned(),
        3..8 if !there.is_empty() => first(g.pick(&there)),
        _ => first(g.pick(&names)),
    };
    let whole = |g: &mut Source| match there.is_empty() {
        true => *g.pick(&names),
        false => *g.pick(&there),
    };
    match g.int(0..13) {
        0..=4 => format!(" {name}"),
        5 | 6 => format!(" {}*{name}", g.int(0..=10)),
        7 => format!(" {}.{name}", g.int(0..=4)),
        8 => format!("  {}", *g.pick(&names)),
        9 => (*g.pick(&["", " ", " all", " 3*", " *lamp", " all.lamp"])).to_owned(),
        10 => format!(" 2*2.{name}"),
        11 => format!(" {}*{}{}", g.int(1..=3), *g.pick(&["", "", " "]), whole(g)),
        _ => " unicorn".into(),
    }
}

fn some_case(g: &mut Source) -> Case {
    let keeper = |g: &mut Source, name: &str, room| Character {
        room: Some(room),
        body: ACT_ISNPC,
        words: format!("{name} keeper").as_str().into(),
        flags: some_of(g, &[PLR_ECHO], 0.3),
        affected: some_of(g, &[AFF_SILENCE], 0.03),
        level: 30,
        ..somebody(name)
    };
    let customer = |g: &mut Source, name: &str| Character {
        words: name.to_lowercase().as_str().into(),
        flags: some_of(g, &[PLR_COLOR, PLR_ECHO], 0.5) | some_of(g, &[PLR_NOTELL], 0.03),
        affected: some_of(g, &[AFF_INVISIBLE, AFF_DETECT_INVISIBLE], 0.2)
            | some_of(g, &[AFF_BLIND, AFF_SILENCE], 0.03),
        trust: *g.pick(&[0, 0, 0, 0, 0, 3, 4, 9]),
        level: *g.pick(&[1, 1, 9, 40, 125]),
        own: Some(Own {
            numbers: Numbers {
                strength: Strength {
                    points: *g.pick(&[1, 9, 14, 18]),
                    percent: 0,
                },
                dexterity: *g.pick(&[1, 3, 12, 17]),
                ..Numbers::default()
            },
            since: NOW.0,
            ..Own::default()
        }),
        ..somebody(name)
    };
    let second_room = usize::from(g.bool_with(0.2));
    let mut characters = vec![
        keeper(g, "Laron", 0),
        keeper(g, "Hugo", second_room),
        customer(g, "Ann"),
        customer(g, "Ben"),
    ];
    for who in KEEPERS {
        characters[who].own = None;
    }
    let mut scene = scene(characters);
    scene.land.items.clear();
    scene.land.rooms = vec![
        Room {
            flags: some_of(g, &[SILENCE], 0.03) | some_of(g, &[DARK], 0.05),
            ..Room::default()
        },
        Room::default(),
    ];
    scene.land.ask_monsters();
    scene.connections = CUSTOMERS.map(Some).to_vec();
    if g.bool_with(0.05) {
        scene.connections.pop();
    }
    let shops: Vec<_> = KEEPERS
        .into_iter()
        .map(|keeper| {
            // The shop of the second one may be where they are not.
            let room = usize::from(keeper == 1 && g.bool_with(0.2));
            some_shop(g, keeper, scene.land.number_of(room))
        })
        .collect();
    let purse = |g: &mut Source| {
        *g.pick(&[
            0,
            5,
            100,
            3_000,
            100_000,
            2_000_000,
            2_000_001,
            2_147_000_000,
            i32::MAX.unsigned_abs(),
        ])
    };
    let mut coins: Vec<_> = (0..scene.land.characters.len()).map(|_| purse(g)).collect();
    if g.bool_with(0.2) {
        coins[0] = i32::MAX.unsigned_abs();
    }
    let everybody = [0, 0, 0, 0, 1, 2, 2, 2, 3];
    let wares = (0..g.int(6..=16)).map(|_| {
        let who = *g.pick(&everybody);
        (who, some_ware(g, who))
    });
    let wares: Vec<_> = wares.collect();
    let trades = (0..10).map(|_| {
        let command = match g.bool_with(0.08) {
            true => *g.pick(&[25, 70, 84, 207, 172, 1]),
            false => *g.pick(&[BUY, BUY, BUY, BUY, SELL, SELL, SELL, SELL, VALUE, LIST]),
        };
        let who = *g.pick(&CUSTOMERS);
        let keeper = *g.pick(&[0, 0, 0, 1]);
        let from = match command {
            SELL | VALUE => who,
            _ => keeper,
        };
        let there = wares.iter().filter(|(holder, _)| *holder == from);
        let there: Vec<_> = there.map(|(_, ware)| ware.number).collect();
        let argument = match command {
            25 | 70 => (*g.pick(&[" laron", " keeper", " 2.keeper", " ann", ""])).to_owned(),
            _ => some_words(g, &there),
        };
        Trade {
            keeper,
            who,
            command,
            argument: argument.as_str().into(),
        }
    });
    let trades = trades.collect();
    Case {
        trades,
        goods: Goods {
            items: items(KINDS[0].3),
            shops: shops.concat(),
        },
        hour: g.int(0..24),
        open: g.bool_with(0.7),
        wares,
        coins,
        scene,
    }
}

const SEEN: [&str; 31] = [
    "a count and two words",
    "a grin",
    "a price for less than there is",
    "a price for several",
    "a sale",
    "a second one is thrown away",
    "a threat",
    "another one is made",
    "closed",
    "drinks",
    "more is asked by the poor",
    "names behind",
    "no gold for it",
    "no gold with the keeper",
    "no magic",
    "no room for more gold",
    "no such ware",
    "no ware",
    "not taken",
    "nothing is left",
    "nothing to buy",
    "not wanted",
    "nobody has a price",
    "puke",
    "the last one",
    "the purse is full",
    "too heavy",
    "too many",
    "what is there is sold",
    "worthless things go",
    "wrong kind",
];

#[test]
fn a_shop_trades_as_the_servers_does() {
    let mut server = server();
    let dir = scratch_for_process("shops");
    let clocks: Vec<Calendar> = (0..24).map(|hours| clock(NOW.0, hours)).collect();
    let play = |server: &mut Server, case: Case| {
        server.lay_out(&case.scene);
        server.has_a_disk(true);
        server.stocks(&case.goods, &dir);
        server.begin(&clocks[case.hour]);
        let mut ours = Ours::with_goods(&case.scene, &case.goods);
        ours.deeds = Some(deeds());
        ours.calendar = Some(&clocks[case.hour]);
        let mut seed = 0;
        let mut next = |server: &mut Server, ours: &mut Ours| {
            seed += 1;
            server.chances(seed);
            ours.chances(seed);
        };
        if case.open {
            for keeper in KEEPERS {
                next(server, &mut ours);
                server.opens(keeper);
                ours.opens(keeper);
                assert_eq!(ours.wares(), server.wares(), "{keeper} opens");
            }
        }
        for (who, ware) in &case.wares {
            next(server, &mut ours);
            server.carries(*who, ware);
            ours.carries(*who, ware);
        }
        // The gold of a shop that has just opened is that of its file.
        for (who, &coins) in case.coins.iter().enumerate() {
            if !case.open || CUSTOMERS.contains(&who) {
                server.has_coins(who, coins);
                ours.has_coins(who, coins);
            }
        }
        let mut had = server.wares();
        for trade in &case.trades {
            next(server, &mut ours);
            let (theirs, took) = server.trades(trade);
            assert_eq!(ours.trades(trade), (theirs.clone(), took), "{trade:?}");
            let has = server.wares();
            assert_eq!(ours.wares(), has, "{trade:?}, after {theirs:?}");
            assert_eq!(ours.land.world.check(), Vec::<String>::new());
            if trade.keeper != trade.who {
                note(trade, took, &theirs, &had, &has);
            }
            had = has;
        }
        had
    };
    reaches(&SEEN, 1500, some_case, |case| {
        play(&mut server, case);
    });

    // A god can play the keeper. The same purse pays and gets the price.
    // The keeper who talks to themselves never hears the total.
    let mut checked = Server::checked(&driver("telling", Build::Sanitize));
    checked.read_deeds(&conformance::repo().join("lib"));
    let mut own = |command, words: &str, coins: u32, costs: &[i32]| {
        let keeper = Character {
            body: ACT_ISNPC,
            words: "Laron keeper".into(),
            ..somebody("Laron")
        };
        let mut scene = scene(vec![keeper]);
        scene.land.items.clear();
        scene.land.ask_monsters();
        let room = scene.land.number_of(0);
        let shops = format!(
            "#0~\n1\n-1\n-1\n-1\n-1\n1.0\n1.0\n1\n0\n0\n0\n0\n\
             No~\nNo~\nNo~\nNo~\nNo~\nSold~\nBought~\n0\n0\n1\n0\n{room}\n0\n28\n0\n0\n100\n"
        );
        let (number, _, kind, _, values) = KINDS[0];
        let lamp = |&cost| Ware {
            number,
            cost,
            weight: 1,
            kind,
            level: 0,
            flags: 0,
            values,
        };
        let has = play(
            &mut checked,
            Case {
                scene,
                goods: Goods {
                    // A fresh lamp is made each time the keeper buys their own stock.
                    items: items(if command == BUY { costs[0] } else { KINDS[0].3 }),
                    shops,
                },
                hour: 12,
                open: false,
                wares: costs.iter().map(|cost| (0, lamp(cost))).collect(),
                coins: vec![coins],
                trades: vec![Trade {
                    keeper: 0,
                    who: 0,
                    command,
                    argument: words.into(),
                }],
            },
        );
        assert_eq!(has[0].0, i64::from(coins));
        has[0].1.iter().map(|ware| ware.cost).collect::<Vec<_>>()
    };
    // A keeper pays into the same purse three times. The three
    // prices together are more than the most a purse can hold.
    let price = 800_000_000;
    assert_eq!(own(BUY, " 3*lamp", 1_000_000_000, &[price]), [price; 4]);
    // Items arrive at the front. Count the requested one again after taking it out.
    assert_eq!(own(SELL, " lamp", 100, &[10]), [10]);
    assert_eq!(own(SELL, " 2.lamp", 100, &[7, 10]), [7, 10]);
    assert_eq!(own(SELL, " lamp", 100, &[7, 10]), [7]);
    let full = i32::MAX.unsigned_abs();
    assert_eq!(own(BUY, " lamp", full - 10, &[10]), [10, 10]);
    assert_eq!(own(BUY, " lamp", full - 9, &[10]), [10]);
    conformance::inventory::behavior::shows_behaviors(
        "telling::shops::a_shop_trades_as_the_servers_does",
        &[conformance::inventory::behavior::Observation::paired(
            "mob special",
            "shop_keeper",
            "telling::shops::a_shop_trades_as_the_servers_does",
            "mob shop_keeper",
            "trade:buy_sell_list",
            "wares_and_gold_matched",
            "wares_and_gold_matched",
        )],
    );
}

type Everybody = Vec<conformance::shops::Has>;

fn note(trade: &Trade, took: bool, events: &[Event], had: &Everybody, has: &Everybody) {
    let read = events.iter().filter_map(|event| match event {
        Event::Read(who, text) if *who == trade.who => {
            Some(String::from_utf8_lossy(text.as_bytes()).into_owned())
        }
        _ => None,
    });
    let read = read.collect::<String>();
    let argument = String::from_utf8_lossy(trade.argument.as_bytes()).into_owned();
    let shelf = |all: &Everybody| all[trade.keeper].1.len();
    let hands = |all: &Everybody| all[trade.who].1.len();
    let coins = |all: &Everybody| all[trade.who].0;
    let bought = read.matches("You buy ").count();
    let gone = shelf(had) as i64 - shelf(has) as i64;
    cover(!took, "not taken");
    cover(read.contains("No magic here"), "no magic");
    cover(
        read.contains("try that again") || read.contains("Scram"),
        "a threat",
    );
    let says_closed = |event: &Event| matches!(event, Event::Said(..));
    cover(events.iter().any(says_closed), "closed");
    cover(read.contains("can't carry that much weight"), "too heavy");
    cover(read.contains("can't carry that many items"), "too many");
    cover(
        read.contains("have no room for any more gold"),
        "no room for more gold",
    );
    cover(
        read.contains("possibly carry any more coins"),
        "the purse is full",
    );
    cover(read.contains("run out of those"), "nothing is left");
    cover(read.contains("Nothing!!"), "nothing to buy");
    cover(read.contains("do not need any of those"), "not wanted");
    cover(read.contains("grins happily"), "a grin");
    cover(read.contains("pukes") || read.contains("throws up"), "puke");
    cover(read.contains("No such ware"), "no such ware");
    cover(read.contains("You have none"), "no ware");
    cover(read.contains("I buy no such ware"), "wrong kind");
    cover(read.contains("I am broke"), "no gold with the keeper");
    cover(read.contains("You are poor"), "no gold for it");
    cover(
        read.contains("sorry ann, not") || read.contains("sorry ben, not"),
        "names behind",
    );
    cover(
        read.contains(" of ale") || read.contains(" of whisky"),
        "drinks",
    );
    cover(
        bought > 1 && read.contains("That makes"),
        "a price for several",
    );
    cover(
        bought > 0 && coins(has) == 0 && coins(had) > 0,
        "the last one",
    );
    cover(bought > 0 && gone < bought as i64, "another one is made");
    cover(
        trade.command == BUY && gone > bought as i64,
        "worthless things go",
    );
    let sold = trade.command == SELL && hands(has) < hands(had);
    cover(sold, "a sale");
    cover(sold && gone == 0, "a second one is thrown away");
    cover(sold && coins(has) == coins(had), "nobody has a price");
    let (count, name) = argument.split_once('*').unwrap_or_default();
    cover(
        bought > 0 && !count.is_empty() && name.trim().contains(' '),
        "a count and two words",
    );
    let asks_for_several =
        argument.contains('*') && !argument.contains("0*") && !argument.contains("1*");
    cover(
        asks_for_several && bought == 1,
        "a price for less than there is",
    );
    cover(bought > 0 && gone == bought as i64, "what is there is sold");
    let lists = trade.command == LIST && read.contains(" gold coins.");
    cover(
        lists && had[trade.keeper].0 == 0,
        "more is asked by the poor",
    );
}
