mod installed {
    use super::*;

    fn of_kind(world: &World, who: CharacterId) { //~ assigned-procedures
        let _ = world.character(who);
        let _ = world.monster_kinds();
    }

    mod without_template {
        use super::*;

        fn of_kind(world: &World, who: CharacterId, kind: MonsterNumber) -> bool { //~ assigned-procedures
            world.numbered_monster(who) == Some(kind)
        }
    }

    fn with_number(world: &World, who: CharacterId) {
        let _ = world.numbered_monster(who);
    }
}

fn planted_turn(scene: &mut impl Driver, kind: MonsterNumber) {
    let _ = as_listed(scene, kind); //~ assigned-procedures
    let _ = perform(scene, kind, listed(kind)); //~ assigned-procedures
    let _ = of_kind(scene.world(), scene.player(), kind);
}
