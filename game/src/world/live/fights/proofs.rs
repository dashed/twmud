//! A hold is part of the holder's fight, even when the captive has no opponent.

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
        assert!(other == Some(captive));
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
