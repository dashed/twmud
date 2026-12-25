#[ephyra::test(gen = ephyra::gens::bool(), tests = 5)]
fn planted_property(_: bool) {} //~ properties-leave-a-line
fn planted_check() -> ephyra::Report { ephyra::check(&Config::default(), ephyra::gens::bool(), |_| true) } //~ properties-leave-a-line
fn planted_shrinker() { ephyra::check_shrinker(&Config::default(), ephyra::gens::bool(), |_| true, |_| 1).assert_passed() }
