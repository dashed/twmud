//! The two spell comparisons share a generator and a source line.
//! Each needs its own cases, replies and changes in the world.

use super::{Fixed, Messages};

pub const TYPED: Messages = Messages {
    test: "magic::a_typed_spell_goes_as_in_the_server",
    cases: 6_000,
    texts: &[
        ("cast", "Ok."),
        ("lost", "You lost your concentration"),
        ("faded", "The magic fades away"),
        ("too quiet", "silence"),
        ("no peace", "banned here"),
        ("no mana", "enough energy"),
        ("not learned", "Sorry, you can't do that"),
        ("a page goes blank", "The page goes blank"),
        ("hands full", "Cast without a hand free"),
        ("heard by name", "utters the words, '"),
        ("nobody", "Nobody here by that name"),
    ],
    others: &["pays", "a page is read", "waits", "a program", "dies of it"],
};

pub const ITEM: Messages = Messages {
    test: "magic::magic_comes_out_of_things_as_in_the_server",
    cases: 4_000,
    texts: &[
        ("not there", "You do not have that item"),
        ("not held", "You do not hold that item"),
        ("no potion", "You can only quaff potions"),
        ("no scroll", "Recite is normally used for scrolls"),
        ("no stick", "Use is normally only for"),
        ("drunk", "You quaff"),
        ("smashed", "*SMASH*"),
        ("read", "You recite"),
        ("not understood", "You can't understand this"),
        ("too quiet", "way to quiet"),
        ("tapped", "You tap"),
        ("pointed", "You point"),
        ("an empty staff", "The staff seems powerless"),
        ("an empty wand", "The wand seems powerless"),
        ("no spell in a potion", "Illegal Potion Spell"),
        ("no spell in a staff", "Illegal Staff Spell"),
        ("no spell elsewhere", "Illegal spell"),
        ("faded", "The magic fades away"),
        ("no peace", "banned here"),
        ("whom", "should this be done to"),
    ],
    others: &["ridden", "used up", "a charge less", "waits"],
};

pub(super) fn plans() -> [Fixed; 2] {
    [TYPED, ITEM].map(|plan| Fixed {
        capability: "spells",
        what: "spell",
        file: "magic.rs",
        test: plan.test,
        cases: plan.cases,
        labels: plan.labels(),
    })
}
