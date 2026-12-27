//! What is read of socials, poses and blows, as the C++ server has it after it has read its files
//! (`deeds` in `drive/telling.c`) and as [`Deeds`] has it: both as the same JSON.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use game::world::template::{Deed, Deeds, WithCodes};
use game::world::text::Text;
use serde_json::{Value, json};

/// The texts in the game as shipped, shared by fights and socials.
pub(crate) fn shipped() -> &'static Deeds {
    static DEEDS: OnceLock<Deeds> = OnceLock::new();
    let load = || Deeds::load(&crate::world::files(&crate::repo().join("lib")));
    DEEDS.get_or_init(|| load().unwrap_or_else(|e| panic!("{e}")))
}

/// What the C++ server has of the files in this directory, or nothing if it ends over them.
pub fn read_by_the_server(program: &Path, dir: &Path) -> Option<Value> {
    let mut server = Command::new(program)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null()) // the server's log
        .spawn()
        .unwrap();
    let mut input = server.stdin.take().unwrap();
    writeln!(input, "deeds {}", dir.display()).unwrap();
    drop(input);
    let answer = server.wait_with_output().unwrap().stdout;
    serde_json::from_slice(&answer).ok()
}

fn read(text: &[u8]) -> Value {
    let digits = text.iter().map(|byte| format!("{byte:02x}"));
    digits.collect::<String>().into()
}

fn plain(text: &Text) -> Value {
    read(text.as_bytes())
}

fn coded(text: &WithCodes) -> Value {
    read(text.as_bytes())
}

fn deed(deed: &Deed) -> Value {
    json!([coded(&deed.actor), coded(&deed.other), coded(&deed.room)])
}

/// The same of ours.
pub fn describe(deeds: &Deeds) -> Value {
    let socials = deeds.socials.iter().enumerate().map(|(which, is)| {
        let mut all = vec![
            is.command.into(),
            i64::from(is.hidden).into(),
            is.position.into(),
            (deeds.socials.place(is.command) == Some(which)).into(),
            plain(&is.alone.actor),
            coded(&is.alone.room),
        ];
        match &is.towards {
            None => all.push(Value::Null),
            Some(is) => all.extend([
                coded(&is.deed.actor),
                coded(&is.deed.room),
                coded(&is.deed.other),
                plain(&is.nobody),
                plain(&is.oneself.actor),
                coded(&is.oneself.room),
            ]),
        }
        Value::from(all)
    });
    let poses = deeds.poses.iter().map(|pose| {
        let texts = pose.of_class.iter();
        let texts = texts.flat_map(|posed| [coded(&posed.actor), coded(&posed.room)]);
        let level = std::iter::once(pose.level.into());
        level.chain(texts).collect::<Value>()
    });
    let blows = deeds.blows.iter().map(|is| {
        json!([
            is.attack,
            1,
            deed(&is.kills),
            deed(&is.misses),
            deed(&is.hits),
            deed(&is.at_a_god),
        ])
    });
    let socials: Value = socials.collect();
    json!([socials, poses.collect::<Value>(), blows.collect::<Value>()])
}
