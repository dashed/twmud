#[cfg(test)]
mod planted_tests {
    #[test]
    fn nobody_runs_this() {} //~ tests-that-run
    #[test]
    #[should_panic]
    fn nor_this() { panic!() } //~ tests-that-run
    fn helps() {}
}
