// What `lockstep` tells the server that it starts.
fn planted_told() -> Option<String> { std::env::var("PLANTED").ok() }
