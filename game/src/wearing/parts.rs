//! The parts of the body, as whoever puts something on names them, and what is read of each.

use crate::slot::Slot;
use crate::world::flags::WearFlags;

/// Where somebody means to put an item. What a bow is loaded with is not among them: nobody puts it
/// on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
#[repr(u8)]
pub enum Part {
    Light,
    Finger,
    Neck,
    Body,
    Head,
    Legs,
    Feet,
    Hands,
    Arms,
    Shield,
    About,
    Waist,
    Wrist,
    Wielded,
    Held,
}

/// What is so of a part of the body.
struct About {
    part: Part,
    /// What a player calls it.
    word: &'static str,
    /// What goes there.
    fits: WearFlags,
    /// Where it goes: to the first of these where nothing is.
    slots: &'static [Slot],
    /// What is read of what does not go there,
    unfit: &'static str,
    /// and when something is there already.
    taken: &'static str,
}

/// In the order in which their words are gone through.
const PARTS: [About; 15] = [
    About {
        part: Part::Light,
        word: "light",
        fits: WearFlags::WEAR_LIGHT,
        slots: &[Slot::Light],
        unfit: "That's not a light.\n\r",
        taken: "You are already holding a light source.\n\r",
    },
    About {
        part: Part::Finger,
        word: "finger",
        fits: WearFlags::WEAR_FINGER,
        slots: &[Slot::LeftFinger, Slot::RightFinger],
        unfit: "You can't wear that on your finger.\n\r",
        taken: "You are already wearing something on your fingers.\n\r",
    },
    About {
        part: Part::Neck,
        word: "neck",
        fits: WearFlags::WEAR_NECK,
        slots: &[Slot::FirstNeck, Slot::SecondNeck],
        unfit: "You can't wear that around your neck.\n\r",
        taken: "You can't wear any more around your neck.\n\r",
    },
    About {
        part: Part::Body,
        word: "body",
        fits: WearFlags::WEAR_BODY,
        slots: &[Slot::Body],
        unfit: "You can't wear that on your body.\n\r",
        taken: "You already wear something on your body.\n\r",
    },
    About {
        part: Part::Head,
        word: "head",
        fits: WearFlags::WEAR_HEAD,
        slots: &[Slot::Head],
        unfit: "You can't wear that on your head.\n\r",
        taken: "You already wear something on your head.\n\r",
    },
    About {
        part: Part::Legs,
        word: "legs",
        fits: WearFlags::WEAR_LEGS,
        slots: &[Slot::Legs],
        unfit: "You can't wear that on your legs.\n\r",
        taken: "You already wear something on your legs.\n\r",
    },
    About {
        part: Part::Feet,
        word: "feet",
        fits: WearFlags::WEAR_FEET,
        slots: &[Slot::Feet],
        unfit: "You can't wear that on your feet.\n\r",
        taken: "You already wear something on your feet.\n\r",
    },
    About {
        part: Part::Hands,
        word: "hands",
        fits: WearFlags::WEAR_HANDS,
        slots: &[Slot::Hands],
        unfit: "You can't wear that on your hands.\n\r",
        taken: "You already wear something on your hands.\n\r",
    },
    About {
        part: Part::Arms,
        word: "arms",
        fits: WearFlags::WEAR_ARMS,
        slots: &[Slot::Arms],
        unfit: "You can't wear that on your arms.\n\r",
        taken: "You already wear something on your arms.\n\r",
    },
    About {
        part: Part::Shield,
        word: "shield",
        fits: WearFlags::WEAR_SHIELD,
        slots: &[Slot::Shield],
        unfit: "You can't use that as a shield.\n\r",
        taken: "You are already using a shield\n\r",
    },
    About {
        part: Part::About,
        word: "about",
        fits: WearFlags::WEAR_ABOUT,
        slots: &[Slot::About],
        unfit: "You can't wear that about your body.\n\r",
        taken: "You already wear something about your body.\n\r",
    },
    About {
        part: Part::Waist,
        word: "waist",
        fits: WearFlags::WEAR_WAISTE,
        slots: &[Slot::Waist],
        unfit: "You can't wear that about your waist.\n\r",
        taken: "You already wear something about your waist.\n\r",
    },
    About {
        part: Part::Wrist,
        word: "wrist",
        fits: WearFlags::WEAR_WRIST,
        slots: &[Slot::LeftWrist, Slot::RightWrist],
        unfit: "You can't wear that around your wrist.\n\r",
        taken: "You already wear something around both wrists.\n\r",
    },
    About {
        part: Part::Wielded,
        word: "wield",
        fits: WearFlags::WIELD,
        slots: &[Slot::Wielded],
        unfit: "You can't wield that.\n\r",
        taken: "You are already wielding something.\n\r",
    },
    About {
        part: Part::Held,
        word: "hold",
        fits: WearFlags::HOLD,
        slots: &[Slot::Held],
        unfit: "You can't hold this.\n\r",
        taken: "You are already holding something.\n\r",
    },
];

/// Where an item goes that could go to several parts, and that nobody has named one for: to the first
/// of these.
const BEST: [Part; 14] = [
    Part::Held,
    Part::Wielded,
    Part::Body,
    Part::Head,
    Part::About,
    Part::Legs,
    Part::Feet,
    Part::Hands,
    Part::Arms,
    Part::Waist,
    Part::Wrist,
    Part::Neck,
    Part::Finger,
    Part::Shield,
];

impl Part {
    const fn about(self) -> &'static About {
        &PARTS[self as usize]
    }

    /// The first whose word begins with what a player has typed.
    pub(super) fn named(typed: &[u8]) -> Option<Part> {
        let begins = |about: &&About| about.word.as_bytes().starts_with(typed);
        PARTS.iter().find(begins).map(|about| about.part)
    }

    /// Where such an item goes that is no light. None if it goes nowhere, or only where a light goes.
    pub(super) fn best(wear: WearFlags) -> Option<Part> {
        BEST.into_iter().find(|part| part.takes(wear))
    }

    /// Whether such an item is made for this part.
    pub(super) fn takes(self, wear: WearFlags) -> bool {
        wear.has(self.about().fits)
    }

    pub(super) fn slots(self) -> &'static [Slot] {
        self.about().slots
    }

    pub(super) fn unfit(self) -> &'static str {
        self.about().unfit
    }

    pub(super) fn taken(self) -> &'static str {
        self.about().taken
    }
}

/// What is read when something goes to a place: before its name and behind it for whoever puts it on,
/// and for the others in the room. `perform_wear`.
pub(super) struct Said {
    pub before: &'static str,
    pub behind: &'static str,
    pub others: &'static str,
}

const NECK: Said = Said {
    before: "You wrap ",
    behind: " around your neck.\n\r",
    others: "$n wraps $p around $s neck.",
};
const ON_FINGER: &str = "$n slides $p onto $s finger.";
const ON_WRIST: &str = "$n slips $p around $s wrist.";

/// In the order of the slots, without the last.
const SAID: [Said; 18] = [
    Said {
        before: "You light ",
        behind: " and hold it.\n\r",
        others: "$n lights $p and holds it.",
    },
    Said {
        before: "You slide ",
        behind: " onto your right finger.\n\r",
        others: ON_FINGER,
    },
    Said {
        before: "You slide ",
        behind: " onto your left finger.\n\r",
        others: ON_FINGER,
    },
    NECK,
    NECK,
    Said {
        before: "You pull ",
        behind: " over your body.\n\r",
        others: "$n pulls $p over $s body.",
    },
    Said {
        before: "You place ",
        behind: " on your head.\n\r",
        others: "$n places $p on $s head.",
    },
    Said {
        before: "You slip into ",
        behind: ".\n\r",
        others: "$n slips into $p.",
    },
    Said {
        before: "You place ",
        behind: " on your feet.\n\r",
        others: "$n places $p on $s feet.",
    },
    Said {
        before: "You put ",
        behind: " on your hands.\n\r",
        others: "$n puts $p on $s hands.",
    },
    Said {
        before: "You wear ",
        behind: " on your arms.\n\r",
        others: "$n wears $p on $s arms.",
    },
    Said {
        before: "You start using ",
        behind: ".\n\r",
        others: "$n starts using $p as shield.",
    },
    Said {
        before: "You wrap ",
        behind: " about your body..\n\r",
        others: "$n wraps $p about $s body.",
    },
    Said {
        before: "You tie ",
        behind: " around your waist.\n\r",
        others: "$n ties $p around $s waist.",
    },
    Said {
        before: "You slip ",
        behind: " around your right wrist.\n\r",
        others: ON_WRIST,
    },
    Said {
        before: "You slip ",
        behind: " around your left wrist.\n\r",
        others: ON_WRIST,
    },
    Said {
        before: "You pull out ",
        behind: " and wield it.\n\r",
        others: "$n pulls out $p and wields it.",
    },
    Said {
        before: "You grab onto ",
        behind: ".\n\r",
        others: "$n grabs $p.",
    },
];

/// None for the one slot that is of no part.
pub(super) fn read_of(slot: Slot) -> Option<&'static Said> {
    SAID.get(slot.number())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each table is in the order of what it is asked by, and every slot but one is of one part.
    #[test]
    fn each_part_has_its_own_slots() {
        for (place, about) in PARTS.iter().enumerate() {
            assert_eq!(about.part as usize, place);
        }
        let of_parts = PARTS.iter().flat_map(|about| about.slots);
        let mut slots: Vec<Slot> = of_parts.copied().collect();
        slots.sort();
        assert_eq!(slots, Slot::ALL[..18]);
        assert!(read_of(Slot::Held).is_some() && read_of(Slot::Loaded).is_none());
    }

    #[test]
    fn the_first_word_that_begins_so_is_meant() {
        let named = |typed: &str| Part::named(typed.as_bytes());
        assert_eq!(named("h"), Some(Part::Head));
        assert_eq!(named("ha"), Some(Part::Hands));
        assert_eq!(named("w"), Some(Part::Waist));
        assert_eq!(named("hands"), Some(Part::Hands));
        assert_eq!(named("handsome"), None);
    }
}
