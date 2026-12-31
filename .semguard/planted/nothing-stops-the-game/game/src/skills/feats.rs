fn planted_sets(affected: crate::world::flags::AffectFlags) -> crate::spells::gives::Step {
    crate::spells::gives::sets(crate::spells::gives::Who::Actor, affected) //~ nothing-stops-the-game
}
