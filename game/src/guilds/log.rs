//! `guilds.log`, and what somebody reads of it: `glog`, `read_glog` and `last` in guilds.c.

use crate::commands::number;
use crate::world::live::guilds::log::{Deed, Entry, Log};

/// What the file has, each entry in four lines, and `69` behind the last. One that breaks off has what is
/// there: nothing but this list hangs on it.
pub fn read(file: &[u8]) -> Log {
    let mut lines = file.split(|byte| *byte == b'\n');
    let mut entries = Vec::new();
    while let Some(name) = lines.next().filter(|line| !line.starts_with(b"69")) {
        let mut next = || Some(number(lines.next()?).unwrap_or(0));
        let (Some(deed), Some(amount), Some(guild)) = (next(), next(), next()) else {
            break;
        };
        entries.push(Entry {
            name: name.into(),
            deed,
            amount,
            guild,
        });
    }
    Log::of(entries)
}

pub fn write(log: &Log) -> Vec<u8> {
    let mut file = Vec::new();
    for entry in log.entries() {
        let Entry {
            name,
            deed,
            amount,
            guild,
        } = entry;
        file.extend_from_slice(name.as_bytes());
        file.extend(format!("\n{deed}\n{amount}\n{guild}\n").as_bytes());
    }
    file.extend(b"69\n");
    file
}

/// What a member of the guild reads: `Ann withdrew 5 Gold.` A god reads the guild as well. Nothing if
/// nobody can do such a thing.
pub(super) fn shown(entry: &Entry, guild: Option<&[u8]>) -> Vec<u8> {
    let all = [
        (Deed::BringsExperience, "deposited", "Exp", "into"),
        (Deed::BringsGold, "deposited", "Gold", "into"),
        (Deed::TakesGold, "withdrew", "Gold", "from"),
    ];
    let is_this = |(deed, ..): &(Deed, _, _, _)| *deed as i32 == entry.deed;
    let Some((_, does, what, whose)) = all.into_iter().find(is_this) else {
        return Vec::new();
    };
    let mut line = entry.name.as_bytes().to_vec();
    line.extend(format!(" {does} {} {what}", entry.amount).as_bytes());
    if let Some(guild) = guild {
        line.extend([b" ", whose.as_bytes(), b" ", guild].concat());
    }
    line.push(b'.');
    line
}
