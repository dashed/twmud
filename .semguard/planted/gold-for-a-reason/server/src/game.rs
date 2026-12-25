fn planted_prize(world: &mut World, who: CharacterId) {
    use game::world::live::money::{Outside, Purse};
    let _ = world.pay(Purse::Outside(Outside::New), Purse::Hand(who), 100); //~ gold-for-a-reason
}
