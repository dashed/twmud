fn planted_visit(
    zones: &mut Zones,
    who: CharacterId,
    room: RoomId,
    parts: &mut Parts<'_, impl Random>,
) {
    let _ = zones.wake_for_load(who, room, parts); //~ entry-of-a-load
}
