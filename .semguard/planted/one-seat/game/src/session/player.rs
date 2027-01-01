fn planted_second_seat(name: Name, id: Id, connected: &mut Connected, mut arrival: Arrival) {
    let seat = Seat(name.clone()); //~ one-seat
    let _ = Arrival::issue(name.clone()); //~ one-seat
    let (_, permit) = Permit::issue(name); //~ one-seat
    let _ = Arrival(permit); //~ one-seat
    let _ = connected.attach(id, seat); //~ one-seat
    let _ = Connected::release; //~ one-seat
    let _ = arrival.0.spend(); //~ one-seat
    let _ = connected.body(id);
    let _ = arrival.body();
}
fn planted_unchecked_player(account: Account, new: Newcomer, seat: Seat, mut waiting: Adrift) {
    let player = Player(account); //~ one-seat
    let _ = Player::by_password; //~ one-seat
    let _ = Player::by_name; //~ one-seat
    let _ = Player::who_made(new); //~ one-seat
    let _ = seat.left(account); //~ one-seat
    let _ = waiting.back(player); //~ one-seat
}
