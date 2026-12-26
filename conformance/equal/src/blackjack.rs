//! Blackjack in casino.c. Each proof starts at the same decision as the server.
//! The table order, purses, draws and text belong to the comparison in stories.

use game::world::live::money::house_takes;
use game::world::live::tables::cards::{Card, Suit, best, is_blackjack, least};
use game::world::live::tables::{End, Outcome, Payment, Wager, busted, finish, opening};

#[repr(C)]
#[derive(Clone, Copy)]
struct Amounts {
    bank: i32,
    prize: i32,
    bet: i32,
    lines: i32,
}

unsafe extern "C" {
    fn cpp_points(cards: *mut u8, n: i32, low: &mut i32, high: &mut i32, dealer: &mut i32);
    fn cpp_deals(seen: &mut Amounts, cards: *mut u8);
    fn cpp_stays(seen: &mut Amounts, player: i32, dealer: i32);
    fn cpp_hits(seen: &mut Amounts, low: i32);
}

fn card(raw: u8) -> Card {
    // All four suits and even unused upper bits are immaterial.
    let rank = raw & 15;
    kani::assume((1..=13).contains(&rank));
    Card::new(rank, Suit::Hearts).unwrap()
}

#[kani::proof]
#[kani::unwind(15)]
fn both_hands_count_the_same() {
    let mut raw = kani::any::<[u8; 12]>();
    let cards = raw.map(card);
    let count = kani::any::<u8>();
    // Even the hand with the final card that busts is at most twelve long.
    kani::assume((2..=12).contains(&count));
    let (mut low, mut high, mut dealer) = (0, 0, 0);
    unsafe {
        cpp_points(
            raw.as_mut_ptr(),
            count.into(),
            &mut low,
            &mut high,
            &mut dealer,
        )
    };
    let hand = &cards[..usize::from(count)];
    assert!(least(hand) == low as u32);
    assert!(best(hand) == high as u32);
    assert!(high == dealer);
    kani::cover!(count == 12 && low > 21, "the last card busts");
    kani::cover!(low == 10 && high == 20, "an ace counts eleven");
    kani::cover!(low == 11 && high == 11 && raw[0] == 17, "an ace counts one");
}

fn game() -> (Wager, Amounts) {
    let coins = kani::any::<u32>();
    kani::assume((100..=10_000).contains(&coins));
    let bank = kani::any::<i32>();
    // After the bank goes broke no new wagers are taken. At most ten hands
    // can still win, and each one gets at most 25,000.
    kani::assume(bank >= -250_000);
    let seen = Amounts {
        bank,
        prize: 0,
        bet: coins as i32,
        lines: 0,
    };
    (Wager::new(coins).unwrap(), seen)
}

fn agrees(before: Amounts, after: Amounts, wager: Wager, end: Option<End>, lines: i32) {
    let (prize, change) = match end.map(|end| wager.pays(end)) {
        Some(Payment::Player(prize)) => (prize.amount(), -(prize.amount() as i32)),
        Some(Payment::Dealer) => (0, house_takes(before.bank, wager.amount()) as i32),
        Some(Payment::Neither) | None => (0, 0),
    };
    assert!(after.prize == prize as i32);
    assert!(after.bank == before.bank + change);
    assert!(after.bet == if end.is_some() { 0 } else { before.bet });
    assert!(after.lines == lines);
}

#[kani::proof]
#[kani::unwind(6)]
fn both_can_have_blackjack() {
    let (wager, before) = game();
    kani::assume(before.bank > 0);
    let mut raw = kani::any::<[u8; 4]>();
    let [a, b, c, d] = raw.map(card);
    let player = is_blackjack([a, b]);
    let dealer = is_blackjack([c, d]);
    let mut there = before;
    unsafe { cpp_deals(&mut there, raw.as_mut_ptr()) };
    let end = opening(player, dealer);
    agrees(
        before,
        there,
        wager,
        end,
        i32::from(player) + i32::from(dealer),
    );
    kani::cover!(
        player && dealer && there.bank < 0,
        "paid even when both win"
    );
    kani::cover!(
        player && before.bet == 101 && there.prize == 252,
        "half a coin"
    );
    kani::cover!(dealer && before.bank == i32::MAX && !player, "a full bank");
    kani::cover!(end.is_none(), "they play on");
}

#[kani::proof]
fn a_hit_costs_the_same() {
    let (wager, before) = game();
    let mut there = before;
    let low = kani::any::<u32>();
    // The hand had at most 21 points and took one more card.
    kani::assume((3..=31).contains(&low));
    unsafe { cpp_hits(&mut there, low as i32) };
    let bust = busted(low);
    agrees(
        before,
        there,
        wager,
        bust.then_some(End::Bust),
        i32::from(bust),
    );
    kani::cover!(low == 21, "still playable");
    kani::cover!(low == 22, "the stake is gone");
}

fn same_decision(rule: impl Fn(u32, u32) -> Option<Outcome>) {
    let (wager, before) = game();
    let (player, dealer) = (kani::any::<u32>(), kani::any::<u32>());
    // The dealer draws only below 17. One card brings at most ten more.
    kani::assume((2..=21).contains(&player) && (2..=26).contains(&dealer));
    let mut there = before;
    unsafe { cpp_stays(&mut there, player as i32, dealer as i32) };
    let end = rule(player, dealer);
    let lines = match end {
        Some(Outcome::DealerBust) => 2,
        Some(_) => 1,
        None => 0,
    };
    agrees(before, there, wager, end.map(End::Stayed), lines);
    kani::cover!(dealer == 16 && end.is_none(), "draws another");
    kani::cover!(
        dealer == 17 && end == Some(Outcome::Tie),
        "each has seventeen"
    );
    kani::cover!(
        there.bank < 0 && end == Some(Outcome::DealerBust),
        "paid on credit"
    );
    kani::cover!(
        end == Some(Outcome::Loss) && there.bank == i32::MAX,
        "up to the limit"
    );
}

#[kani::proof]
fn same_draw_and_payment() {
    same_decision(finish);
}

#[kani::proof]
#[kani::should_panic]
fn a_draw_on_seventeen_here_is_noticed() {
    same_decision(|player, dealer| {
        if dealer == 17 && player != 17 {
            None
        } else {
            finish(player, dealer)
        }
    });
}
