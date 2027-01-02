
mod private_inventory {
    fn outfit(view: &impl View, who: CharacterId) { //~ visible-equipment
        let _ = view.world().worn(who, Slot::Body);
    }
}
