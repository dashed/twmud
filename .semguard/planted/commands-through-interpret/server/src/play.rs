fn planted_does(play: &mut Play<'_>, given: &Given<'_>) { crate::handlers::doing(planted()).map(|does| does(play, given)); } //~ commands-through-interpret
fn planted_line(play: &mut Play<'_>, who: CharacterId) { Acting::of(play, who).does(b"open door"); }
