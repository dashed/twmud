//! `guilds.log`: `glog` and `read_glog` in guilds.c.

use crate::commands::number;
use crate::world::live::guilds::log::{Entry, Log};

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
