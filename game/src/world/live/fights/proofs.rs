//! A hold is part of the holder's fight, even when the captive has no opponent.

use rules::handles::Handles;

use super::{Beginning, CharacterId, End, Fights, Id};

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
    fights.aggressors.push(holder);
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
    assert!(fights.stop(who, end).is_some() == fought);
    assert!(fights.opponent(who).is_none());
    assert!(fights.opponent(holder).is_some() == (who != holder));
    assert!(fights.aggressors.contains(&holder) == (who != holder));
    let kept = who == third || who == captive && death && !fights_back;
    assert!(fights.holders.contains(&holder) == kept);
    assert!(fights.captor(captive) == kept.then_some(holder));
    kani::cover!(kept && who == captive);
    kani::cover!(!kept && who == captive && fights_back);
    kani::cover!(kept && who == third);
}
