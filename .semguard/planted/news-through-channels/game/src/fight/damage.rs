fn planted_news(scene: &mut impl Connections, text: &[u8]) {
    for who in scene.playing() { //~ news-through-channels
        scene.tell(who, text);
    }
}
fn planted_all(scene: &mut impl Telling) { scene.tell_all("Somebody died.\n\r", Audience::Everybody); } //~ news-through-channels
fn planted_channel(scene: &mut impl Telling) { crate::channels::announce(scene, Channel::Rumor, "Somebody died."); }
