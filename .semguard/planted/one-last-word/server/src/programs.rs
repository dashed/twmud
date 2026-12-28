
fn planted_greeting<P>(play: &Play<'_, P>, who: CharacterId) {
    let _ = game::telling::awake(play, who);
    let _ = play.game.world.is_awake(who); //~ one-last-word
}
