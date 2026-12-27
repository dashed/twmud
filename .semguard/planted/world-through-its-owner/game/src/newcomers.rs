fn planted_unfinished_meal(
    world: &mut World,
    who: crate::world::live::CharacterId,
    body: Item,
    random: &mut impl crate::random::Random,
) {
    let _ = world.leaves_remains(who, body, 5, random); //~ world-through-its-owner
}

fn planted_early_goodbye(world: &mut World, who: crate::world::live::CharacterId) {
    world.nudges(who, None); //~ world-through-its-owner
    world.settles_down(who, crate::world::live::life::Down::Sitting); //~ world-through-its-owner
    world.goes_down(who, crate::world::live::Down::Sitting);
}

fn planted_early_memory(world: &mut World, who: crate::world::live::CharacterId) {
    let _ = world.orc_memory(who); //~ world-through-its-owner
}

fn planted_free_practice(world: &mut World, who: crate::world::live::CharacterId) {
    let _ = world.buys_practice(who); //~ world-through-its-owner
}

fn planted_untimely_blast(world: &mut World, who: crate::world::live::CharacterId) {
    let _ = world.for_blast(who); //~ world-through-its-owner
}

fn planted_early_round(world: &mut World, who: crate::world::live::CharacterId) {
    world.mayor_hears(6); //~ world-through-its-owner
    let _ = world.mayor_turn(who, 20, false); //~ world-through-its-owner
}

fn planted_early_delivery(world: &mut World, who: crate::world::live::CharacterId) {
    world.next_delivery(who, crate::world::live::Delivery::ToDump); //~ world-through-its-owner
}

fn planted_untimed(world: &mut World, item: Item, place: Place) {
    let _ = world.add_item(item, place); //~ world-through-its-owner
}

fn planted_quiet_trap(world: &mut World, who: crate::world::live::CharacterId) {
    world.lays_a_trap(who, crate::world::live::Trap::Fire); //~ world-through-its-owner
}
fn planted_curse(world: &mut World, who: CharacterId) {
    let _ = world.feels_the_eye(who); //~ world-through-its-owner
}

fn planted_quiet_trail(world: &mut World, who: crate::world::live::CharacterId) {
    let _ = world.follows_trail(who, None); //~ world-through-its-owner
    world.stops_hunting(who); //~ world-through-its-owner
    world.is_patient(who, 9); //~ world-through-its-owner
}
fn planted_accounts(world: &mut World) {
    world.count_property(true); //~ world-through-its-owner
    world.pawnshop_pays(1); //~ world-through-its-owner
}
