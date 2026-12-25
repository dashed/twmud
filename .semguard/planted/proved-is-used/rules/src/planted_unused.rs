pub fn nobody_calls_this() -> u8 { 1 } //~ proved-is-used

pub struct Planted(u8);

impl Planted {
    // Allowed: `Default` calls it, and that is how the game gets one.
    pub fn new() -> Planted {
        Planted(helps())
    }

    pub fn only_a_test_asks_this(&self) -> u8 { //~ proved-is-used
        self.0
    }
}

pub fn helps() -> u8 {
    7
}

impl Default for Planted {
    fn default() -> Planted {
        Planted::new()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn asks() { //~ tests-that-run
        assert_eq!(super::Planted::new().only_a_test_asks_this(), 7);
    }
}
