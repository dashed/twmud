fn planted_asks_again<S: crate::skills::UserScene>(stage: &mut S, call: crate::commands::Call<'_>) {
    let _ = crate::skills::ask(stage, call); //~ skills-through-their-table
}
