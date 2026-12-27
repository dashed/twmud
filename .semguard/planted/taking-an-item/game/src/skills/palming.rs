fn planted_ignores_traps(stage: &mut impl Handling, who: CharacterId, item: ItemId) {
    let _ = stage.world_mut().put(item, crate::world::live::Place::Carried(who)); //~ taking-an-item
    let _ = carrying::take(stage, who, item);
}
