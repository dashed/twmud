fn planted_unsaved(game: &mut impl Scene, who: CharacterId) { leaves(game, who); } //~ what-goes-together
fn planted_saved(game: &mut impl Scene, who: CharacterId) { if is_kept(game, who).is_some() { leaves(game, who); } }
