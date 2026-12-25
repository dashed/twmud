pub fn planted_quiet() -> bool { std::env::var("X").is_ok() } //~ game-is-quiet
#[cfg(test)]
mod planted_allowed { fn f() { std::fs::read("x").unwrap(); } }
