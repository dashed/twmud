fn planted_again() -> bool { game::random::generators::Generators::at(1).is_ok() } //~ same-every-time
fn planted_clients(all: std::collections::HashMap<u8, u8>) -> usize { all.len() }
