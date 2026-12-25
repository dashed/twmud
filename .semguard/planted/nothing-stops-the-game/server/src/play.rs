pub fn planted_unwrap(x: Option<u8>) -> u8 { x.unwrap() } //~ nothing-stops-the-game
pub fn planted_expect(x: Option<u8>) -> u8 { x.expect("it is there") } //~ nothing-stops-the-game
pub fn planted_panic() { panic!("no") } //~ nothing-stops-the-game
pub fn planted_unreachable() { unreachable!() } //~ nothing-stops-the-game
pub fn planted_assert(x: u8) { assert!(x > 1); } //~ nothing-stops-the-game
pub fn planted_name(name: &str) -> game::commands::CommandNumber {
    game::commands::CommandNumber::of(name) //~ nothing-stops-the-game
}
pub const fn planted_in_a_const_fn(x: u8) { assert!(x > 1); } //~ nothing-stops-the-game
const _: () = assert!(1 < 2);
pub const PLANTED_NAME: game::commands::CommandNumber = game::commands::CommandNumber::of("look");
pub fn planted_reason(x: Option<u8>) -> u8 {
    x.unwrap() // semguard: -nothing-stops-the-game -- planted, with a reason
}
