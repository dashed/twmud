#[cfg(kani)]
mod planted {
    mod proofs {
        #[kani::proof]
        fn says_nothing() { let x: u8 = kani::any(); assert!(x > 3); } //~ proof-reaches-its-cases
        #[kani::proof]
        #[kani::should_panic]
        fn fails_and_says_nothing() { asks(kani::any()); } //~ proof-reaches-its-cases
        #[kani::proof]
        fn says_so() { let x: u8 = kani::any(); kani::cover!(x == 0, "nothing"); }
        #[kani::proof]
        fn says_so_two_calls_away() { through(kani::any()); }
        fn asks(x: u8) { assert!(x > 3); }
        fn through(x: u8) { covered(x); }
        fn covered(x: u8) { kani::cover!(x == 1, "one"); }
    }
}
