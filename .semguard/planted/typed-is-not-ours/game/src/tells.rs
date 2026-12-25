fn planted_text(typed: String) -> &'static str { typed.leak() } //~ typed-is-not-ours
fn planted_box(typed: Vec<u8>) -> &'static [u8] { Box::leak(typed.into_boxed_slice()) } //~ typed-is-not-ours
#[cfg(test)]
mod planted_leaks { fn f() -> &'static str { String::new().leak() } }
