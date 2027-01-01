fn planted_second_seat(name: Name, id: Id, seats: &mut Seats, mut arrival: Arrival) {
    let seat = Seat(name.clone()); //~ one-seat
    let _ = Seats(Default::default()); //~ one-seat
    let _ = seats::Seats::new(); //~ one-seat
    let _: rules::session::ownership::Links<Name> = Default::default(); //~ one-seat
    let (_, permit) = Permit::issue(name); //~ one-seat
    let _ = Arrival(permit); //~ one-seat
    let _ = Seats::discard; //~ one-seat
    let _ = arrival.0.spend(); //~ one-seat
    let _ = seats.body(id);
    let _ = arrival.body();
}
fn planted_unchecked_player(account: Account, new: Newcomer, id: Id, mut waiting: Seats) {
    let player = Player(account, grant); //~ one-seat
    let _ = Player::by_password; //~ one-seat
    let _ = Player::by_name; //~ one-seat
    let _ = Player::who_made(new); //~ one-seat
    let _ = waiting.return_to_menu(id, account); //~ one-seat
    let _ = waiting.back(id, player); //~ one-seat
}
fn planted_grant(seats: &mut Seats, grant: Grant<Name>) {
    let _ = Grant::password; //~ one-seat
    let _ = Grant::by_name; //~ one-seat
    let _ = Grant::newcomer; //~ one-seat
    let _ = links.attach(0, name); //~ one-seat
    let _ = links.release(0); //~ one-seat
    let _ = links.reserve(0, grant, name); //~ one-seat
    let _ = seats.0.enter(0, grant, name, false); //~ one-seat
    let _ = seats.0.to_menu(0); //~ one-seat
    let _ = seats.0.load(name, false); //~ one-seat
    let _ = seats.0.disconnect(0); //~ one-seat
    let _ = seats.0.gone(name); //~ one-seat
}
