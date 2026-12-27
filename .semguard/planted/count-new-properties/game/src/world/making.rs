fn planted_not_counted(item: &mut ItemTraits, kind: &ItemTemplate, random: &mut impl Random) {
    let _ = add_property(item, random); //~ count-new-properties
    let _ = varied(kind.number, as_in_the_file(kind), random); //~ count-new-properties
    let _ = varied_item(kind, random); //~ count-new-properties
}

fn planted_chosen(choice: Chosen, item: &mut ItemTraits, random: &mut impl Random) {
    let _ = choice.apply_property(item, random); //~ count-new-properties
    let _ = Chosen::apply_property(choice, item, random); //~ count-new-properties
}

fn planted_chosen_counted(world: &mut World, choice: Chosen, item: &mut ItemTraits, random: &mut impl Random) {
    let added = choice.apply_property(item, random);
    world.count_property(added);
    let next = Chosen::apply_property(choice, item, random);
    world.count_property(next);
}

fn planted_counted(world: &mut World, item: &mut ItemTraits, random: &mut impl Random) {
    let added = add_property(item, random);
    world.count_property(added);
}
