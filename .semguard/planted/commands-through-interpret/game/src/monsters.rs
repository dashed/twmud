fn planted_opens(scene: &mut impl Scene, who: CharacterId) { crate::doors::command(scene, who, b"door", Work::Open); } //~ commands-through-interpret
fn planted_sees(scene: &mut impl Scene, who: CharacterId) { crate::looking::look(scene, who, b""); }
