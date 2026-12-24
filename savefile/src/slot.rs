//! The places on the body: the files of the world and the saves have the same numbers for them.

/// Where on the body something is worn. The numbers are in the world's files, and the order is the
/// one in which `equipment` lists what somebody wears.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Slot {
    Light,
    RightFinger,
    LeftFinger,
    FirstNeck,
    SecondNeck,
    Body,
    Head,
    Legs,
    Feet,
    Hands,
    Arms,
    Shield,
    About,
    Waist,
    RightWrist,
    LeftWrist,
    Wielded,
    Held,
    /// What a bow is loaded with.
    Loaded,
}

impl Slot {
    pub const ALL: [Slot; 19] = [
        Slot::Light,
        Slot::RightFinger,
        Slot::LeftFinger,
        Slot::FirstNeck,
        Slot::SecondNeck,
        Slot::Body,
        Slot::Head,
        Slot::Legs,
        Slot::Feet,
        Slot::Hands,
        Slot::Arms,
        Slot::Shield,
        Slot::About,
        Slot::Waist,
        Slot::RightWrist,
        Slot::LeftWrist,
        Slot::Wielded,
        Slot::Held,
        Slot::Loaded,
    ];

    pub fn from_number(number: usize) -> Option<Slot> {
        if number < Slot::ALL.len() {
            Some(Slot::ALL[number])
        } else {
            None
        }
    }

    pub fn number(self) -> usize {
        self as usize
    }
}
