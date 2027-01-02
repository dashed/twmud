
mod different_effects {
    fn describe(summary: Affects) { //~ visible-effects
        let _ = summary.names();
    }
}
