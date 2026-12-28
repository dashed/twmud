mod index_programs {
    use crate::moment::Here;
    use crate::program::{CharacterNumber, ItemNumber, World};

    fn script_of<W: World>(
        world: &W,
        room: W::Room,
        mob: Here<W::Character>,
        item: Here<W::Item>,
    ) {
        let _ = world.room_with_script(room);
        let _ = world.number_of(mob, CharacterNumber::Number); //~ index-programs
        let _ = world.number_of_item(item, ItemNumber::Number); //~ index-programs
        let _ = world.monster_with_script(mob);
        let _ = world.item_with_script(item);
    }
}
