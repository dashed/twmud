mod planted {
    use super::{ItemNumber, MonsterNumber, World, listed};

    fn by_number(world: &World) -> Option<ItemNumber> {
        let (_, kind) = listed(world.item_kinds(), b"bell", ItemNumber)?; //~ selected-kind
        Some(kind.number)
    }

    fn another_number(world: &World) -> Option<MonsterNumber> {
        let (_, kind) = listed(world.monster_kinds(), b"fox", MonsterNumber)?; //~ selected-kind
        Some(kind.number)
    }

    fn with_entry(world: &World) -> Option<u32> {
        let (_, kind) = listed(world.item_kinds(), b"bell", ItemNumber)?;
        Some(world.item_count(kind.entry())?.in_game)
    }

    fn still_numeric(world: &World, number: MonsterNumber) -> bool {
        world.monster_kinds().find(number).is_some()
    }
}
