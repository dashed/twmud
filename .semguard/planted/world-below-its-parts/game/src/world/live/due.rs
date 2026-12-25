fn planted_part(world: &World, who: CharacterId) -> bool { crate::sounds::is_deaf(world, who) } //~ world-below-its-parts
fn planted_looks(world: &World, who: CharacterId) -> bool { crate::sight::sees(world, who, who) } //~ world-below-its-parts
fn planted_number(level: i32) -> i32 { crate::recovery::amounts::most_hit_points(level) }
#[cfg(test)]
mod planted_tests { use crate::sounds::is_deaf; }
