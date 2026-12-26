fn planted_prize() -> rules::progress::Progress {
    rules::progress::Progress::new(1_000_000, [50; 11]) //~ levels-in-one-place
}
mod planted_renamed {
    use rules::progress::Progress as Career;
    fn begins(levels: Vec<[u8; 11]>) -> Vec<Career> {
        let new = Career::new; //~ levels-in-one-place
        levels.into_iter().map(|levels| new(0, levels)).collect()
    }
}
// What somebody has.
fn planted_asks(progress: &rules::progress::Progress) -> i64 {
    progress.experience()
}
