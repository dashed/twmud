//! What a reset does in `game`, in the words of `drive/zones.c`: what the two print must be the
//! same, line for line.

use game::random::Random;
use game::world::live::Item;

pub mod small;

/// Random numbers that are written down, and 0 after the last, as `script` has them in the driver:
/// `number` takes the rest of each, as in the server. It keeps which were asked for.
#[derive(Default)]
pub struct Script {
    next: std::vec::IntoIter<i64>,
    /// From where to where each draw went.
    pub asked: Vec<(i32, i32)>,
}

impl Script {
    pub fn new(numbers: &[i64]) -> Script {
        Script {
            next: numbers.to_vec().into_iter(),
            asked: Vec::new(),
        }
    }
}

impl Random for Script {
    fn number(&mut self, from: i32, to: i32) -> i32 {
        self.asked.push((from, to));
        let count = i64::from(to) - i64::from(from) + 1;
        from + (self.next.next().unwrap_or(0) % count) as i32
    }

    fn number_range(&mut self, _: i32, _: i32) -> i32 {
        panic!("nothing here asks the other generator")
    }
}

/// `print_item` in the driver.
pub fn item(item: &Item) -> String {
    let values: String = item.values.iter().map(|v| format!("{v} ")).collect();
    let effects = item.effects.iter();
    let effects: String = effects.map(|e| format!("{}:{} ", e.on, e.by)).collect();
    format!(
        "item {}|{}|{}|{}|{values}|{}|{}|{effects}",
        item.number(),
        item.short_description,
        item.name,
        item.flags.0,
        item.level,
        item.beat,
    )
}
