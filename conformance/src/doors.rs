//! Somebody opens, closes, locks and unlocks doors and containers in a small land: the commands of
//! the C++ server (`drive/movement.c`).

use crate::movement::{Event, Land, Server, event};

/// What came of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Worked {
    /// Who has read what, in this order.
    pub read: Vec<(usize, String)>,
    /// `exit_info` of each room's six exits, -1 where there is none.
    pub doors: Vec<i64>,
    /// `CONT_*` of each thing.
    pub things: Vec<i64>,
}

fn read(events: impl IntoIterator<Item = Event>) -> Vec<(usize, String)> {
    let read = events.into_iter().map(|event| match event {
        Event::Tell(who, text) => (who, text),
        other => panic!("{other:?}"),
    });
    read.collect()
}

impl Server {
    /// Somebody types `line`; or it is `burst` and the number of a direction, and they break the door
    /// there open. An error says how the server ended.
    pub fn work(&mut self, land: &Land, who: usize, line: &str) -> Result<Worked, String> {
        let mut requests = land.requests();
        requests.push(format!("do {who} {line}"));
        self.ask(&requests)?;
        let answer = self.answer()?;
        let events = answer["events"].as_array().unwrap().iter().map(event);
        let all = |what: &str| {
            let all = answer[what].as_array().unwrap().iter();
            all.map(|n| n.as_i64().unwrap()).collect()
        };
        Ok(Worked {
            read: read(events),
            doors: all("doors"),
            things: all("things"),
        })
    }
}
