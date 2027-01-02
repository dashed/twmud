
mod own_listing {
    fn listed(effects: &Effects) { //~ visible-effects
        let _ = effects.list(); //~ visible-effects
    }

    fn affects_for(effects: &Effects) { //~ visible-effects
        let mut reading = effects.listing();
        let _ = reading.take();
    }
}
