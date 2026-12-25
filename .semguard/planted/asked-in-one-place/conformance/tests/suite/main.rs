mod planted_renamed {
    use std::env::var as planted_reads; //~ asked-in-one-place
    fn planted_seed() -> u64 { planted_reads("PLANTED").map_or(1, |seed| seed.parse().unwrap()) } //~ asked-in-one-place
}
fn planted_all() -> usize { std::env::vars().count() } //~ asked-in-one-place
fn planted_asks_well() -> Option<u64> { conformance::asked::Asked::ConformanceSeed.number() }
