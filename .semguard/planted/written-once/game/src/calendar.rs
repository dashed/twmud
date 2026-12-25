
mod planted {
    mod one {
        const DAYS_IN_A_WEEK: usize = 7; //~ written-once
        // Allowed: another number, a list, and what stands for nothing in particular.
        const LONGEST: usize = 7;
        const WORKDAYS: [u8; 2] = [2, 3];
        const FIRST: u8 = 1;

        pub fn is_sunday(day: u8) -> bool { //~ written-once
            day % 7 == 0
        }

        pub fn is_even(day: u8) -> bool { //~ written-once
            day & 1 == 0
        }

        // Allowed: the other `length` is of something else, and nothing says what `first` is of.
        pub fn length(week: [u8; 7]) -> usize {
            week.iter().filter(|day| **day != 0).count()
        }

        pub fn first() -> u8 {
            1
        }

        pub fn stop(days: &mut impl Iterator<Item = u8>) -> bool {
            days.next().is_some()
        }
    }

    mod two {
        const DAYS_IN_A_WEEK: i32 = 7; //~ written-once
        const LONGEST: usize = 31;
        const WORKDAYS: [u8; 2] = [2, 3];
        const FIRST: u8 = 1;

        // Written in another way, but of the same name, and it takes and gives the same.
        pub fn is_sunday(day: u8) -> bool { //~ written-once
            matches!(day, 0 | 7 | 14 | 21 | 28)
        }

        // The same under another name.
        pub fn comes_twice(day: u8) -> bool { //~ written-once
            day & 1 == 0
        }

        pub fn length(month: [u8; 31]) -> usize {
            month.iter().filter(|day| **day != 0).count()
        }

        pub fn first() -> u8 {
            2
        }

        // Allowed: these two only share a verb.
        pub fn stop(weeks: &mut impl Iterator<Item = u8>) -> bool {
            weeks.all(|day| day == 0)
        }
    }

    // What a method of `rules` does already.
    const fn hidden(flags: rules::flags::AffectFlags) -> rules::effects::change::Flags { //~ written-once
        Flags {
            affected: flags,
            ..Flags::NONE
        }
    }

    const INN: crate::world::number::RoomNumber = crate::world::number::RoomNumber(1800); //~ written-once
    // Allowed: a room without a name, and what is no room.
    const CELLAR: crate::world::number::RoomNumber = crate::world::number::RoomNumber(1801);
    const COINS: i32 = 3001;

    #[cfg(test)]
    mod tests {
        fn is_sunday(day: u8) -> bool {
            day == 7
        }
    }
}
