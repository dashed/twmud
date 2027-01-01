fn planted_unchecked_seats(adrift: &mut Adrift, player: Player) {
    let _: rules::session::ownership::Links<Name> = Default::default(); //~ one-seat
    let _ = adrift.take_for_rename(player.name()); //~ one-seat
    let _ = adrift.load_adrift(player.name().clone()); //~ one-seat
    let _ = Player::enters; //~ one-seat
}
