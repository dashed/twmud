fn planted_potion(play: &mut Play<'_, CharacterId>, working: game::spells::working::Working) {
    let _ = game::spells::working::work(play, working); //~ magic-through-its-caster
}
fn planted_kept() {
    let kept = game::spells::working::work::<Play<'_, CharacterId>>; //~ magic-through-its-caster
}
// What everybody may do: let somebody use their magic, and ask what a spell does.
fn planted_typed(play: &mut Play<'_, CharacterId>, call: &game::commands::Call) {
    game::spells::use_magic(play, call);
    let _ = game::spells::working::doing(Skill::Armor);
}
