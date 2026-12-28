mod by_number_alone {
    use super::*;
    use crate::world::live::World;

    fn give(world: &World, teacher: CharacterId) { //~ assigned-procedures
        let _ = world.numbered_monster(teacher).and_then(Lesson::of);
    }
}
