fn planted_stab(scene: &mut impl crate::spells::working::Magic, who: CharacterId, whom: CharacterId) {
    crate::fight::aims::stabs(scene, who, whom, false); //~ fights-by-the-table
    scene.attacks(who, whom); //~ fights-by-the-table
}
fn planted_aura(scene: &mut impl crate::fight::FeelsAura, who: CharacterId, whom: CharacterId) {
    let _ = scene.feels_aura(who, whom, 1, crate::skills::Aura::Ice); //~ fights-by-the-table
}
// Whoever asks first, and who only looks at a weapon.
fn planted_turn(scene: &mut impl crate::spells::working::Magic, who: CharacterId, whom: CharacterId) {
    crate::spells::working::turns_on(scene, who, whom);
    let _ = crate::fight::aims::weapon_kind(scene.world(), who);
}
fn planted_count(world: &World, who: CharacterId) {
    let _ = world.attackers(who).count(); //~ fights-by-the-table
    let _ = world.attacker_count(who);
}
