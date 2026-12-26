fn planted_kept(play: &mut Play<'_, CharacterId>, call: game::commands::Call<'_>) {
    let ask = game::skills::ask; //~ skills-through-their-table
    let _ = ask(play, call);
}
