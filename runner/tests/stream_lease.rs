//! The game stream's clock and command boundary, without sleeps or sockets.

use std::time::{Duration, Instant};

#[path = "../src/web/lease.rs"]
mod lease;
use lease::Lease;

#[test]
fn a_refresh_takes_over_once_and_starts_its_own_sequence() {
    let now = Instant::now();
    let mut game = Lease::new();
    assert!(game.owns(1));
    assert!(!game.attach(0, now));
    assert!(!game.claim(1, 0));
    assert!(!game.claim(2, 1));
    assert!(!game.claim(1, 2));
    assert!(game.claim(1, 1));
    assert!(!game.attach(1, now));
    assert!(!game.claim(1, 1));
    assert!(game.claim(1, 2));
    assert!(game.attach(u64::MAX, now));
    game.detach(1, now);
    assert!(!game.owns(1));
    assert!(!game.claim(1, 3));
    assert!(!game.attach(2, now));
    assert!(!game.attach(u64::MAX, now));
    assert!(game.owns(u64::MAX));
    assert!(!game.claim(u64::MAX, u64::MAX));
    assert!(game.claim(u64::MAX, 1));
    assert!(!game.expire(now + Duration::from_secs(120)));
}

#[test]
fn a_detached_game_resumes_only_before_its_deadline() {
    let now = Instant::now();
    let deadline = now + Duration::from_secs(60);
    let before = deadline - Duration::from_nanos(1);
    let mut game = Lease::new();
    game.detach(1, now);
    assert!(!game.owns(1));
    assert!(!game.claim(1, 1));
    assert!(!game.attach(1, before));
    assert!(!game.expire(before));
    assert!(game.attach(3, before));
    assert!(!game.expire(deadline));
    assert!(game.claim(3, 1));
    game.detach(3, deadline);
    game.detach(3, deadline + Duration::from_secs(59));
    assert!(game.expire(deadline + Duration::from_secs(60)));

    // The writer can arrive before a background timeout sweep.
    let mut late = Lease::new();
    late.detach(1, now);
    assert!(!late.attach(2, deadline));
    assert!(late.expire(deadline));
    assert!(!late.attach(3, deadline));
}

#[test]
fn a_finished_game_cannot_have_another_writer() {
    let now = Instant::now();
    for detached in [false, true] {
        let mut game = Lease::new();
        if detached {
            game.detach(1, now);
        }
        game.finish();
        game.detach(1, now);
        assert!(!game.attach(2, now));
        assert!(!game.owns(1));
        assert!(!game.claim(1, 1));
        assert!(!game.claim(2, 1));
        assert!(game.expire(now));
    }
}
