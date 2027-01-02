
fn raw_equipment(view: &impl View, world: &World, who: CharacterId, slot: Slot) {
    let _ = view.world(); //~ visible-equipment
    let _ = world.worn(who, slot); //~ visible-equipment
    let _ = world.flags_of(who); //~ visible-equipment
    let _ = looking::outfit(view, who);
    let _ = oneself::affecting(view, who);
}
