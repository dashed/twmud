
mod own_listing {
    fn listed(effects: &Effects) { //~ visible-effects
        let _ = effects.list(); //~ visible-effects
    }

    fn affects_for(effects: &Effects) { //~ visible-effects
        let mut reading = effects.listing();
        let _ = reading.take();
    }

    mod different_names {
        fn listed(summary: &Affects) { //~ visible-effects
            let mut reading = summary.effects.listing();
            let _ = reading.take().map(|_| "a spell");
        }
    }
}
