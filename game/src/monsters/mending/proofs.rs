//! What an offer for armor made in the game can change.

use super::{Offer, mend, offer};

#[kani::proof]
fn each_mender_has_one_rate_and_one_limit() {
    let level: u8 = kani::any();
    let armor: bool = kani::any();
    let value: i32 = kani::any();
    let now = i32::from(kani::any::<u8>());
    let limit = i32::from(kani::any::<u8>());
    let bid = offer(level, armor, value, [now, limit, kani::any(), kani::any()]);
    match bid {
        Offer::Other => {
            assert!(!armor);
            kani::cover!(limit > now);
        }
        Offer::WornOut => {
            assert!(armor && limit == 0);
            kani::cover!(now > 0);
        }
        Offer::Fine => {
            assert!(armor && limit != 0 && now >= limit);
            kani::cover!(now == limit);
        }
        Offer::Mend { price, to } => {
            assert!(armor && limit > now && to >= now && to <= limit);
            assert!(price <= i32::MAX as u32);
            // The unit rate proved below is the one the offer actually uses.
            assert!(bid == mend(level, value / limit, now, limit));
            if value / limit == 0 {
                assert_eq!(price, 0);
            }
            if level <= 25 {
                assert!(matches!(now + limit - 2 * to, 0 | 1));
            } else {
                assert_eq!(to, limit);
            }
            kani::cover!(level == 25 && now == 0 && limit == 1 && value == 12 && price == 12);
            kani::cover!(level == 26 && now == 1 && limit == 2 && value == 12 && price == 12);
            kani::cover!(value == -12 && now == 0 && limit == 8 && price == 0);
            kani::cover!(value == 1 && now == 0 && limit == 2 && price == 0);
        }
    }

    // Give the mender any unit rate, independently of the first division.
    let rate = i32::from(kani::any::<i16>());
    if limit > now {
        let Offer::Mend { price, to } = mend(level, rate, now, limit) else {
            panic!("damaged armor");
        };
        let single = rate * (limit - now);
        if level <= 25 {
            assert_eq!(price, single.max(0) as u32);
            assert!(matches!(now + limit - 2 * to, 0 | 1));
            kani::cover!(level == 25 && rate == 1 && price > 0 && to == 0);
        } else {
            assert_eq!(price, (single * 2).max(0) as u32);
            assert_eq!(to, limit);
            kani::cover!(level == 26 && rate == 1 && price > 0);
        }
        kani::cover!(rate < 0 && price == 0);
    }
}
