fn planted_name(argument: &[u8]) -> &[u8] {
    crate::world::template::without_space(argument) //~ arguments-in-one-place
}
fn planted_handed_on(argument: Option<&[u8]>) -> Option<&[u8]> {
    argument.map(crate::world::template::without_space) //~ arguments-in-one-place
}
fn planted_well(argument: &[u8]) -> &[u8] { crate::commands::whole(argument) }
fn planted_by_hand(argument: &[u8]) -> &[u8] { argument.trim_ascii_start() } //~ arguments-in-one-place
