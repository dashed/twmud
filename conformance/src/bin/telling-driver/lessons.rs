//! Offer the rings to the high mentat. Compare each command and show
//! Spock the remaining inventory, both prices, the result and the reply.

use conformance::hero::training::{BLACK, BLUE, Classroom, MENTAT, RED, School, hears, ring};
use conformance::{scratch_for_process, steps};
use serde_json::{Value, json};

fn reply(school: &mut School<'_>, what: &str) -> &'static str {
    let (events, took) = school.visit(MENTAT, 0, 72, what);
    assert!(took);
    if hears(&events, "turns to dust.") {
        "Paid"
    } else if hears(&events, "useless to me") {
        "Wrong"
    } else {
        assert!(hears(&events, "more experienced"));
        "TooPoor"
    }
}

pub(super) fn serve() {
    let path = std::env::var_os("TELLING").expect("TELLING is not set");
    let dir = scratch_for_process("lessons");
    let here = Classroom::new(10_000_000, 1_800_000);
    let mut school = None;
    let mut seen = Value::Null;
    steps::serve(|request| {
        let answer = match request.map(|(name, _)| name) {
            None => {
                let mut fresh = here.school(path.as_ref(), &dir);
                for (n, item) in [BLUE, RED, BLACK, BLUE].into_iter().enumerate() {
                    fresh.bring(0, &ring(item, n as i32 + 1));
                }
                school = Some(fresh);
                "Ready"
            }
            Some("ask_list") => {
                let (events, took) = school.as_mut().unwrap().visit(MENTAT, 0, 59, "");
                assert!(took && hears(&events, "I take the following items"));
                "List"
            }
            Some("give_red") if seen["red"] == 0 => return (false, seen.clone()),
            Some("give_blue") if seen["blue"] == 0 => return (false, seen.clone()),
            Some("give_red") => reply(school.as_mut().unwrap(), "red teacher21"),
            Some("give_blue") => reply(school.as_mut().unwrap(), "blue teacher21"),
            Some("give_black") => reply(school.as_mut().unwrap(), "black teacher21"),
            Some(other) => panic!("no such action: {other}"),
        };
        let school = school.as_mut().unwrap();
        let [experience, gold, mana, ..] = school.result(0);
        let carries = school.inventory(0);
        let count = |number| carries.iter().filter(|item| item.number == number).count();
        seen = json!({
            "blue":count(BLUE),"red":count(RED),"black":count(BLACK),
            "experience":experience,"gold":gold,"mana":mana,"answer":answer
        });
        (true, seen.clone())
    });
}
