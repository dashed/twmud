mod index_programs {
    use crate::moment::Here;
    use crate::program::{CharacterNumber, World};

    fn of<W: World>(world: &W, mob: Here<W::Character>) {
        let _ = world.number_of(mob, CharacterNumber::Number); //~ index-programs
        let _ = world.monster_with_script(mob);
    }

    fn reads<W: World>(world: &W, mob: Here<W::Character>) {
        let _ = world.number_of(mob, CharacterNumber::Number);
    }
}
