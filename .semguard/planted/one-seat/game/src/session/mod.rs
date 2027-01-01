fn planted_unchecked_seats(seats: &mut Seats, player: Player, id: Id) {
    let _: rules::session::ownership::Links<Name> = Default::default(); //~ one-seat
    let _: rules::session::ownership::seats::Seats<Name> = Default::default(); //~ one-seat
    let _ = Seats::new(); //~ one-seat
    let _ = seats.rename(player.name(), name, false); //~ one-seat
    let _ = seats.load_adrift(player.name().clone(), false); //~ one-seat
    let _ = seats.remove_adrift(player.name()); //~ one-seat
    let _ = seats.leave_adrift(id); //~ one-seat
    let _ = seats.view(id); //~ one-seat
    let _ = Player::enters; //~ one-seat
    let _ = seats.has_adrift(player.name());
    let _ = seats.controller(player.name());
}
