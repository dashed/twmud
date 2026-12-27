fn planted_interest(world: &mut World, who: CharacterId) {
    let new = Purse::Outside(crate::world::live::money::Outside::New); //~ gold-for-a-reason
    let _ = world.pay(new, Purse::Bank(who), 100);
}
mod planted_renamed {
    use crate::world::live::money::{Money as Riches, Outside as Nowhere, Purse};
    fn burns(world: &mut World, who: CharacterId) {
        let _ = world.pay(Purse::Hand(who), Purse::Outside(Nowhere::Item), 100); //~ gold-for-a-reason
    }
    fn brings() -> Riches {
        Riches::new(1_000_000, 0) //~ gold-for-a-reason
    }
    fn brings_all(gold: Vec<(i32, i32)>) -> Vec<Riches> {
        let new = Riches::new; //~ gold-for-a-reason
        gold.into_iter().map(|(hand, bank)| new(hand, bank)).collect()
    }
}
mod planted_bare {
    use crate::world::live::money::Outside::{self, *};
    fn why() -> Outside {
        Save //~ gold-for-a-reason
    }
}
// From one to another, and what somebody has.
fn planted_allowed(world: &mut World, who: CharacterId, whom: CharacterId, has: &Money) -> u32 {
    let _ = world.pay(Purse::Hand(who), Purse::Hand(whom), 100);
    has.in_hand()
}
fn planted_spending(world: &mut World, who: CharacterId) {
    let gone = Purse::Outside(crate::world::live::money::Outside::Spent); //~ gold-for-a-reason
    let _ = world.pay(Purse::Hand(who), gone, 1);
}
fn planted_reads(world: &mut World, who: CharacterId) {
    let payment = Purse::Outside(crate::world::live::money::Outside::Spent); //~ gold-for-a-reason
    let _ = world.pay(Purse::Hand(who), payment, 10_000);
}
fn planted_bid(world: &mut World, who: CharacterId, lot: crate::world::live::LotId) {
    let _ = world.pay(Purse::Hand(who), Purse::Lot(lot), 100); //~ gold-for-a-reason
}
