fn planted_link() -> std::path::PathBuf { conformance::compile::driver("monsters", conformance::compile::Build::Normal) } //~ spock-drives-what-is-linked
fn planted_game() -> conformance::session::Game { conformance::session::Game::start(conformance::compile::Build::Normal) } //~ spock-drives-what-is-linked
fn planted_given(program: std::path::PathBuf) -> conformance::session::Game { conformance::session::Game::of(program) }
