//! One step from any point, including inside the next read.

use super::{Choice, Filter, Name, State, What};

#[kani::proof]
fn only_player_text_comes_out() {
    let old: State = kani::any();
    let mut filter = Filter {
        state: old,
        name: kani::any(),
    };
    let byte: u8 = kani::any();
    let before = filter.name;
    let what = filter.next(byte);
    let plain = old == State::Data && byte != 0 && byte != 255;
    let quoted = old == State::Command && byte == 255;
    assert!((what == What::Text) == (plain || quoted));
    assert!((what == What::Take) == (old == State::Option(253) && byte == 201));
    assert!((what == What::Refuse) == (old == State::Option(254) && byte == 201));
    let end = old == State::SubCommand && byte == 240;
    assert!((what == What::Refresh) == (end && before.is_some_and(Name::refresh)));

    // The following read must start where this one left off. Whether the
    // next byte is for a message, a command or an option fixes the state.
    let next = filter.state;
    let inside = matches!(old, State::SubOption | State::Sub | State::SubCommand);
    assert!(matches!(next, State::Sub | State::SubCommand) == (inside && !end));
    let escape = byte == 255 && matches!(old, State::Data | State::Sub);
    assert!(matches!(next, State::Command | State::SubCommand) == escape);
    assert!((next == State::SubOption) == (old == State::Command && byte == 250));
    let option = old == State::Command && (251..=254).contains(&byte);
    assert!(matches!(next, State::Option(_)) == option);
    if let State::Option(verb) = next {
        assert!(verb == byte);
    }

    // Only the bytes of a GMCP message advance its name reader. Its
    // operation on a single byte is checked separately below.
    let payload = (old == State::Sub && byte != 255) || (old == State::SubCommand && byte == 255);
    let mut name = before;
    if end {
        name = None;
    } else if old == State::SubOption {
        name = (byte == 201).then_some(Name {
            length: 0,
            set: true,
            add: true,
        });
    } else if payload && let Some(n) = name.as_mut() {
        n.keep(byte);
    }
    assert!(filter.name == name);
    kani::cover!(plain, "a letter");
    kani::cover!(quoted, "doubled IAC");
    kani::cover!(what == What::Take, "DO GMCP");
    kani::cover!(what == What::Refuse, "DONT GMCP");
    kani::cover!(what == What::Refresh, "end of a request");
    kani::cover!(next == State::Command, "a read ends after IAC");
    kani::cover!(
        next == State::SubCommand && name.is_some(),
        "waiting for SE"
    );
    kani::cover!(
        old == State::SubCommand && payload && name.is_some(),
        "quoted byte in a request"
    );
    kani::cover!(end && what == What::Ignore, "another request");
}

#[kani::proof]
fn the_offer_is_answered_once() {
    use Choice::{Off, Offered, On};
    let old: Choice = kani::any();
    let what: What = kani::any();
    let mut now = old;
    let (fresh, reply) = now.answer(what);
    match what {
        What::Take => assert!(now == On),
        What::Refuse => assert!(now == Off),
        _ => assert!(now == old),
    }
    assert!(fresh == (now == On && (old != On || what == What::Refresh)));
    let answers = old != Offered && old != now;
    assert!(reply.is_some() == answers);
    if let Some([iac, verb, option]) = reply {
        assert!(iac == 255 && option == 201 && verb == if now == On { 251 } else { 252 });
    }
    if what != What::Refresh {
        let mut repeated = now;
        let (again, next) = repeated.answer(what);
        assert!(repeated == now && !again && next.is_none());
    }
    kani::cover!(old == Offered && fresh && !answers, "takes the offer");
    kani::cover!(old == On && answers, "turns it off");
    kani::cover!(old == On && fresh, "asks for all three again");
    kani::cover!(old == Off && answers, "turns it on again");
}

#[kani::proof]
fn the_next_letter_keeps_only_the_names_that_match() {
    let before: Name = kani::any();
    kani::assume(before.length <= 513);
    let mut after = before;
    let byte: u8 = kani::any();
    after.keep(byte);
    let at = usize::from(before.length);
    let matches = |word: &[u8]| match at.cmp(&word.len()) {
        std::cmp::Ordering::Less => word[at] == byte.to_ascii_lowercase(),
        std::cmp::Ordering::Equal => byte == b' ',
        std::cmp::Ordering::Greater => true,
    };
    assert!(after.set == (before.set && matches(b"core.supports.set")));
    assert!(after.add == (before.add && matches(b"core.supports.add")));
    assert!(usize::from(after.length) == (at + 1).min(513));
    assert!(after.refresh() == ((16..512).contains(&at) && (after.set || after.add)));
    kani::cover!(at == 16 && after.refresh(), "exactly the name");
    kani::cover!(at == 17 && byte == b' ' && after.refresh(), "before a list");
    kani::cover!(at == 511 && after.refresh(), "exactly 512 bytes");
    kani::cover!(
        at == 512 && !after.refresh() && after.set,
        "one byte too many"
    );
}

#[kani::proof]
#[kani::should_panic]
fn sending_will_on_every_do_would_answer_twice() {
    let mut choice = Choice::On;
    let (fresh, reply) = choice.answer(What::Take);
    kani::cover!(!fresh && reply.is_none(), "already on");
    assert!(reply.is_some());
}

/// A refresh reopens every panel, even when only one was last changed.
#[kani::proof]
#[kani::unwind(6)]
fn only_changes_travel_until_a_refresh() {
    use super::{Panel, Terminal};

    // Every payload here is one byte. Keep all four unique allocations
    // and choose the data symbolically, never a pointer into one of them.
    let mut terminal = Terminal {
        last: [
            Vec::with_capacity(1),
            Vec::with_capacity(1),
            Vec::with_capacity(1),
            Vec::with_capacity(1),
        ],
        ..Terminal::default()
    };
    let bytes = [kani::any::<u8>()];
    let other = [kani::any::<u8>()];
    let n: u8 = kani::any();
    kani::assume(usize::from(n) < Panel::ALL.len());
    let kind = Panel::ALL[usize::from(n)];
    for panel in Panel::ALL {
        assert!(!terminal.changed(panel, &bytes));
    }
    assert!(terminal.answer(What::Take).is_none());
    for first in Panel::ALL {
        assert!(terminal.changed(first, &bytes));
    }
    let changed = bytes != other;
    for panel in Panel::ALL {
        let value = if panel == kind { other } else { bytes };
        assert!(terminal.changed(panel, &value) == (panel == kind && changed));
        assert!(!terminal.changed(panel, &value));
    }
    assert!(terminal.answer(What::Take).is_none());
    for panel in Panel::ALL {
        let value = if panel == kind { other } else { bytes };
        assert!(!terminal.changed(panel, &value));
    }
    let switches = kani::any::<bool>();
    if switches {
        assert!(terminal.answer(What::Refuse) == Some(super::STOP));
        assert!(!terminal.enabled());
        assert!(terminal.answer(What::Refresh).is_none());
        for hidden in Panel::ALL {
            assert!(!terminal.changed(hidden, &other));
        }
        assert!(terminal.answer(What::Take) == Some(super::OFFER));
    } else {
        assert!(terminal.answer(What::Refresh).is_none());
    }
    for again in Panel::ALL {
        let value = if again == kind { other } else { bytes };
        assert!(terminal.changed(again, &value));
        assert!(!terminal.changed(again, &value));
    }
    kani::cover!(kind == Panel::Name && changed, "a new name");
    kani::cover!(kind == Panel::Room && !changed, "the same room");
    kani::cover!(kind == Panel::Vitals && changed, "new hit points");
    kani::cover!(
        kind == Panel::Appearance && changed,
        "a change of equipment"
    );
    kani::cover!(
        switches && !changed,
        "same data after turning panels back on"
    );
    kani::cover!(!switches && changed, "a refresh after a change");
}
