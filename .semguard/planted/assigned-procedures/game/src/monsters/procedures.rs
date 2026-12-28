mod installed {
    use super::*;

    fn of_kind(world: &World, who: CharacterId) { //~ assigned-procedures
        let _ = world.character(who);
    }

    fn with_number(world: &World, who: CharacterId) {
        let _ = world.numbered_monster(who);
    }
}
