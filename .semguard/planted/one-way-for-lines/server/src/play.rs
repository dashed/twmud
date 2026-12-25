pub fn planted_line(who: &mut crate::acting::Acting<'_>) { game::commands::interpret(who, b"look"); } //~ one-way-for-lines
pub fn planted_right(who: &mut crate::acting::Acting<'_>) { who.does(b"look"); }
