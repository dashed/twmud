//! The programs of monsters, items, rooms and zones, on the C++ server and in Rust.

pub mod both;
mod complaint;
pub mod host;
pub mod play;
pub mod shipped;
pub mod tables;
mod thing;

/// The same room program for the walks and the live command comparison.
/// A replacement changes NOTE. The next visitor first hears what was
/// kept by this room before that replacement.
pub fn room_bell(note: u8) -> String {
    format!(
        r#"#define NOTE {note}
>command_prog(knock, place=$rm, ch=$n) {{
  %heard = GetVar(place, "heard")
  if(VarType(heard) == 0) {{
    SendToChar("The room remembers " + Str(heard), ch)
  }}
  SetVar(place, "heard", NOTE)
  SendToChar("The bell rings. Note " + Str(NOTE), ch)
  return 1
}}
"#
    )
}
