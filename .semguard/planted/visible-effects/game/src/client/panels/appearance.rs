
mod different_effects {
    fn describe(summary: Affects) { //~ visible-effects
        let _ = summary.names();
    }
}

fn made_up(name: String) -> NamedEffect {
    NamedEffect::Spell(name) //~ visible-effects
}
