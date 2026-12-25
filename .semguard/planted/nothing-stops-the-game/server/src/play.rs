pub fn planted_unwrap(x: Option<u8>) -> u8 { x.unwrap() } //~ nothing-stops-the-game
pub fn planted_expect(x: Option<u8>) -> u8 { x.expect("it is there") } //~ nothing-stops-the-game
pub fn planted_panic() { panic!("no") } //~ nothing-stops-the-game
pub fn planted_unreachable() { unreachable!() } //~ nothing-stops-the-game
pub fn planted_assert(x: u8) { assert!(x > 1); } //~ nothing-stops-the-game
pub fn planted_reason(x: Option<u8>) -> u8 {
    x.unwrap() // semguard: -nothing-stops-the-game -- planted, with a reason
}
