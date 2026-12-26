fn planted_shove<S: crate::skills::UserScene>(scene: &mut S, call: crate::commands::Call<'_>) -> bool {
    crate::skills::ask(scene, call).is_some() //~ skills-through-their-table
}
fn planted_decides<S: crate::skills::UserScene>(scene: &mut S) -> bool {
    use crate::skills::using::decides as may;
    may(scene, Skill::Bash, b"").is_some() //~ skills-through-their-table
}
// Whoever goes through the table, and what a use has come to.
fn planted_allowed(stage: &mut impl crate::skills::Played, call: crate::commands::Call<'_>) -> bool {
    crate::skills::feats::use_skill(stage, call).is_ok()
}
fn planted_went(drawn: crate::skills::Drawn) -> bool {
    drawn == crate::skills::Drawn::Well
}
