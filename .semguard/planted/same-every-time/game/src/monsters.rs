struct PlantedSet { all: std::collections::HashSet<u8> } //~ same-every-time
fn planted_order(all: std::collections::HashMap<u8, u8>) -> Option<u8> { all.into_keys().next() } //~ same-every-time
fn planted_stream() -> impl Random { crate::random::generators::Generators::at(1) } //~ same-every-time
static PLANTED_COUNT: std::sync::atomic::AtomicU32 = planted(); //~ same-every-time
struct PlantedChance;
impl Random for PlantedChance { fn draw(&mut self) -> u32 { 4 } } //~ same-every-time
fn planted_known(all: std::collections::BTreeMap<u8, u8>) -> Option<u8> { all.into_keys().next() }
#[cfg(test)]
mod planted_same { struct Drawn; impl crate::random::Random for Drawn {} }
