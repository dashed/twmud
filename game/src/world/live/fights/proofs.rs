//! A hold is part of the holder's fight, even when the captive has no opponent.
//! The number of attackers can be smaller than the number of people fighting.

use rules::handles::Handles;

use super::{Beginning, CharacterId, End, Fights, Id, MonsterFlags};

#[kani::proof]
#[kani::unwind(6)]
fn a_captive_need_not_fight_back() {
    // All return fights that a captive can have in a round of three people.
    let mut ids = Handles::new();
    let mut new = || -> CharacterId { Id::new(ids.insert(()).unwrap()) };
    let (holder, captive, third) = (new(), new(), new());
    let mut fights = Fights::default();
    let mut begin = |who: CharacterId, whom: CharacterId| {
        assert!(fights.fights.begin(who.birth(), whom.birth()) == Beginning::Begun);
    };
    begin(holder, captive);
    begin(third, captive);
    let fights_back = kani::any::<bool>();
    if fights_back {
        begin(captive, if kani::any() { holder } else { third });
    }
    fights.holders.push(holder);
    fights.fights.start_round();

    let who = if kani::any() {
        captive
    } else if kani::any() {
        holder
    } else {
        third
    };
    let death = kani::any::<bool>();
    let end = if death { End::Death } else { End::Stop };
    let fought = who != captive || fights_back;
    // The captive may already have taken the first turn of this round.
    let taken = fights_back && kani::any();
    if taken {
        let first = fights.fights.next_turn();
        assert!(first.is_some_and(|aim| aim.who() == captive.birth()));
    }
    let (other, off) = fights.stop(who, end);
    assert!(other.is_some() == fought);
    assert!(!other.is_some_and(|(_, too_few)| too_few));
    let before = MonsterFlags(kani::any());
    let bit = MonsterFlags::PATTACK;
    let after = before.without(off);
    assert!(after.has(bit) == (before.has(bit) && death && !fought));
    assert!(after.without(bit) == before.without(bit));
    let holder_after = if who == holder { bit.without(off) } else { bit };
    assert!(holder_after.has(bit) == (who != holder));
    kani::cover!(after.has(bit));
    kani::cover!(!after.has(bit) && before.has(bit) && !fought);
    assert!(fights.opponent(who).is_none());
    assert!(fights.opponent(holder).is_some() == (who != holder));
    let kept = who == third || who == captive && death && !fights_back;
    assert!(fights.holders.contains(&holder) == kept);
    assert!(fights.captor(captive) == kept.then_some(holder));
    kani::cover!(kept && who == captive);
    kani::cover!(!kept && who == captive && fights_back);
    kani::cover!(kept && who == third);

    // The holder stops, then begins again. The third attacker keeps their turn.
    // The holder waits for the next round and must take a fresh hold.
    if who == holder && !death {
        assert!(other == Some((captive, false)));
        let round = &mut fights.fights;
        assert!(round.begin(holder.birth(), captive.birth()) == Beginning::Begun);
        if fights_back && !taken {
            assert!(
                round
                    .next_turn()
                    .is_some_and(|aim| aim.who() == captive.birth())
            );
        }
        let next = round.next_turn().map(|aim| (aim.who(), aim.at()));
        assert!(next == Some((third.birth(), captive.birth())));
        assert!(round.next_turn().is_none());
        round.start_round();
        assert!(
            round
                .next_turn()
                .is_some_and(|aim| aim.who() == holder.birth())
        );
        assert!(fights.captor(captive).is_none());
        kani::cover!(taken, "a fight interrupted during a round");
    }
}

/// One step from any number of actual opponents and any shortfall the past may have left.
/// The server has a signed byte and only changes it on a successful start or stop.
#[kani::proof]
fn the_count_follows_each_arrival_and_departure() {
    let fighting: usize = kani::any();
    let missed = super::Uncounted(kani::any());
    kani::assume(missed.0 <= fighting);
    let count = missed.counted(fighting);
    assert!(count <= 127);
    assert!(count <= fighting);
    if missed.0 == 0 && fighting <= 127 {
        assert!(count == fighting);
    }
    if let Some(more) = fighting.checked_add(1) {
        let expected = if count <= 126 { count + 1 } else { count };
        assert!(missed.counted(more) == expected);
        assert!(missed.too_many(more) == (count == 127));
    }
    if fighting != 0 {
        let left = fighting - 1;
        let then = missed.after_stop(left);
        assert!(then.0 <= left);
        let expected = if count == 0 { 0 } else { count - 1 };
        assert!(then.counted(left) == expected);
        kani::cover!(fighting == 128 && count == 127 && then.counted(left) == 126);
        kani::cover!(left > 0 && count == 0);
    }
}

/// The tail of a crowded fight. A death, an interruption or an extraction must leave the right
/// people on the list even when the number reaches zero. Somebody handed over to another body
/// joins the fight there on that body's terms.
fn after_the_crowd(crowded: bool, moves: bool, end: End) {
    fn begin(fights: &mut Fights, who: CharacterId, whom: CharacterId) {
        assert!(fights.fights.begin(who.birth(), whom.birth()) == Beginning::Begun);
    }

    let mut ids = Handles::new();
    let mut new = || -> CharacterId { Id::new(ids.insert(()).unwrap()) };
    let (shape, own, first, last, other) = (new(), new(), new(), new(), new());
    let mut fights = Fights::default();
    begin(&mut fights, first, shape);
    begin(&mut fights, last, shape);
    begin(&mut fights, other, own);

    // From 128 actual opponents down to two or one, the same one remains uncounted.
    let missed = super::Uncounted::default().after_stop(127);
    assert!(missed.0 == 1);
    fights.uncounted.push((shape, missed));
    if crowded {
        fights.uncounted.push((own, missed));
    }
    let before = usize::from(!crowded);
    assert!(fights.attacker_count(own) == before);
    assert!(fights.attacker_count(shape) == 1);
    assert!(fights.stop(first, end).0 == Some((shape, false)));
    assert!(fights.stop(first, End::Stop).0.is_none());
    assert!(fights.attacker_count(shape) == 0);
    assert!(fights.opponent(last) == Some(shape));
    assert!(fights.attackers(shape).count() == 1);
    assert!(fights.attacker_count(own) == before);

    // Either the opponent goes over to the own body, or leaves the fight altogether.
    assert!(fights.stop(last, End::Stop).0 == Some((shape, true)));
    assert!(fights.missed(shape).0 == 0);
    assert!(fights.attackers(shape).next().is_none());
    if moves {
        begin(&mut fights, last, own);
    }
    assert!(fights.attacker_count(own) == before + usize::from(moves));
    assert!(fights.opponent(other) == Some(own));
    assert!(fights.opponent(last) == moves.then_some(own));
    assert!(fights.stop(other, End::Stop).0 == Some((own, !moves && crowded)));
    if moves {
        assert!(fights.stop(last, End::Stop).0 == Some((own, crowded)));
    }
    assert!(fights.fights.is_empty());
    assert!(fights.uncounted.is_empty());
}

#[kani::proof]
#[kani::unwind(6)]
fn a_shortfall_stays_with_its_body() {
    // Keep the four lists concrete. Check each both for a death and for an ordinary stop.
    let end = if kani::any() { End::Death } else { End::Stop };
    after_the_crowd(false, false, end);
    after_the_crowd(false, true, end);
    after_the_crowd(true, false, end);
    after_the_crowd(true, true, end);
    kani::cover!(end == End::Death);
    kani::cover!(end == End::Stop);
}
