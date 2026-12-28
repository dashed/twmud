
fn planted_later_callback(during: &WhileDying<'_>) {
    let _ = during.death.who();
    let _ = WhileDying::new(during.death); //~ one-last-word
}

fn planted_later_strength(death: Settled, now: crate::calendar::UnixTime) -> Settled {
    Settled::after_words(death, None, now) //~ one-last-word
}

fn planted_another_view(death: &Settled) {
    let _ = WhileDying::from_speech(death); //~ one-last-word
}

fn planted_pose(words: crate::moment::LastWords<'_, u8>) {
    words.sits(1, crate::world::live::Down::Sleeping); //~ one-last-word
    words.gets_up(1, false); //~ one-last-word
}
