//! How many of a kind a zone brings. Only [`Reset`](super::reset::Reset) makes something for a zone,
//! and it asks here each time, so a zone never brings more than its file allows.

use super::reset::Start;
use crate::random::Random;
use crate::world::code::{Coded, ItemKind};

/// Whether one more monster comes, when there are `count` of its kind.
pub fn is_monster_wanted(limit: i32, count: i32) -> bool {
    count < limit
}

/// Whether an item stays that a zone has just made: `UnderLimit` in db.object.c. `count` is how many
/// there are of its kind now, with this one.
///
/// With a limit of 0 or 1 it always comes when the server starts: `UNIQUE_LOAD` and
/// `ONCE_PER_REBOOT` in config.h. Later it is like any other limit, so with 0 it does not come back.
/// Treasure, keys and some others always come while there are fewer than the limit with the new one,
/// so there are never as many as that. The rest comes not every time, and up to the limit.
pub fn is_item_wanted(
    limit: i32,
    count: i32,
    start: Start,
    kind: Coded<ItemKind>,
    level: i64,
    random: &mut impl Random,
) -> bool {
    use ItemKind::*;
    if start == Start::First && is_unique(limit) {
        return true;
    }
    if let Some(Treasure | Trash | Key | Money | Board | DrinkContainer | Other) = kind.known() {
        return count < limit;
    }
    if is_any_number(limit) {
        return true;
    }
    // The item keeps its long level. UnderLimit takes an int at each reset.
    let chance = match level as i32 {
        ..100 => 95,
        100..120 => 85,
        120.. => 65,
    };
    random.percent() < chance && count <= limit
}

fn is_unique(limit: i32) -> bool {
    limit == 0 || limit == 1
}

fn is_any_number(limit: i32) -> bool {
    limit == -1 || limit == -2
}

/// For every limit, every count, every kind and level, and whatever number is drawn.
#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::world::code::Code;

    struct Any;

    impl Random for Any {
        fn number(&mut self, _: i32, _: i32) -> i32 {
            panic!("a limit asks the other generator")
        }

        fn number_range(&mut self, from: i32, to: i32) -> i32 {
            let drawn = kani::any();
            kani::assume(from <= drawn && drawn <= to);
            drawn
        }
    }

    /// It comes as long as there is room for it, and only then.
    #[kani::proof]
    fn a_monster_does_not_come_over_the_limit() {
        use crate::world::live::Count;
        use crate::world::number::MonsterNumber;

        let (limit, count): (i32, i32) = (kani::any(), kani::any());
        let with_it = i64::from(count) + 1;
        assert!(is_monster_wanted(limit, count) == (with_it <= i64::from(limit)));
        kani::cover!(is_monster_wanted(limit, count), "it comes");

        // A missing body or a second entry hidden by the same number
        // has no indexed kind. A shape already taken no longer counts.
        let number = MonsterNumber(kani::any());
        let kind = MonsterNumber(kani::any());
        let indexed: bool = kani::any();
        let taken: bool = kani::any();
        let total = Count {
            in_game: kani::any(),
            in_files: kani::any(),
            ..Count::default()
        };
        let seen = total.at_monster_reset(number, indexed.then_some((kind, taken)));
        let released = indexed && kind == number && !taken && total.in_game > 0;
        let then = i64::from(total.in_game) + i64::from(total.in_files) - i64::from(released);
        assert!(i64::from(seen) == then.min(i64::from(i32::MAX)));
        assert!(is_monster_wanted(limit, seen) == (then < i64::from(limit)));
        kani::cover!(released && seen == 0 && limit == 1, "a leader can come");
        kani::cover!(
            released && total.in_game == 2 && seen == 1 && limit == 2,
            "its follower too"
        );
        kani::cover!(
            indexed && taken && kind == number && seen == 1,
            "already taken"
        );
        kani::cover!(!indexed && kind == number && seen == 1, "no indexed body");
        kani::cover!(indexed && kind != number && seen == 1, "another kind");
    }

    /// Whatever stays is within the limit, but for what comes once when the server starts, and for a
    /// limit that says any number.
    #[kani::proof]
    #[kani::unwind(30)]
    fn an_item_does_not_stay_over_the_limit() {
        // A newly loaded player already has the items. Only the reset
        // before enters_world can still see the previous total.
        let (live, files, waiting): (u32, u32, usize) = (kani::any(), kani::any(), kani::any());
        let total = crate::world::live::Count {
            in_game: live,
            in_files: files,
            ..Default::default()
        };
        let then = u64::from(live).saturating_sub(waiting as u64) + u64::from(files);
        assert_eq!(
            total.before_entry(waiting),
            then.min(i32::MAX as u64) as i32
        );
        kani::cover!(
            live == 2 && waiting == 1 && files == 0,
            "a held cup and one new cup"
        );
        kani::cover!(
            live == 2 && waiting == 0 && files == 1,
            "the held cup already counted and another still in a file"
        );
        let (limit, count, kind, level) = (kani::any(), kani::any(), kani::any(), kani::any());
        let start = if kani::any() {
            Start::First
        } else {
            Start::Later
        };
        let kind = Coded::<ItemKind>::from_number(kind);
        let stays = is_item_wanted(limit, count, start, kind, level, &mut Any);
        if stays && count > limit {
            assert!(is_any_number(limit) || start == Start::First && is_unique(limit));
        }
        kani::cover!(stays && count == limit, "the last one that may come");
        kani::cover!(!stays && count < limit, "luck was against it");
        kani::cover!(kind.number() == ItemKind::Key.number() && stays, "a key");
    }

    /// Of what is unique, no second one comes later while the first is still there.
    #[kani::proof]
    #[kani::unwind(30)]
    fn a_later_reset_does_not_bring_a_second_one() {
        use crate::world::live::Count;

        let (limit, kind, level) = (kani::any(), kani::any(), kani::any());
        let copies = Count {
            in_game: kani::any(),
            in_files: kani::any(),
            ..Count::default()
        };
        // One in the game is the one just made. An earlier one may be in a file.
        kani::assume(is_unique(limit) && copies.in_game > 0);
        kani::assume(copies.in_game > 1 || copies.in_files > 0);
        let count = copies.all();
        kani::cover!(
            copies.in_game == 1 && copies.in_files == 1 && limit == 1,
            "the first one is in a file"
        );
        kani::cover!(count == 2, "the first one, and the new one");
        let kind = Coded::<ItemKind>::from_number(kind);
        assert!(!is_item_wanted(
            limit,
            count,
            Start::Later,
            kind,
            level,
            &mut Any
        ));
    }
}
