fn planted_room_number(number: RoomNumber, world: &World) {
    let _ = of_room(number); //~ rooms-at-startup
    let _ = assignments().next(); //~ rooms-at-startup
    let _ = Rooms::assign(world); //~ rooms-at-startup
}
