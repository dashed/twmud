//! Any signed value and protection, including the limits of the stored numbers.

use super::{Offer, Price, mend, offer};

/// For the four examples, check both the exact terms and their price.
fn costs(price: Price, rate: i32, points: i32, coins: u32) -> bool {
    let these = Price {
        rate,
        points,
        twice: price.twice,
    };
    price == these && these.coins() == coins
}

#[kani::proof]
fn each_mender_has_one_rate_and_one_limit() {
    let level: u8 = kani::any();
    let armor: bool = kani::any();
    let value: i32 = kani::any();
    let now: i32 = kani::any();
    let limit: i32 = kani::any();
    let bid = offer(level, armor, value, [now, limit, kani::any(), kani::any()]);
    match bid {
        Offer::Other => {
            assert!(!armor);
            kani::cover!(limit > now);
        }
        Offer::WornOut => {
            assert!(armor && limit <= 0);
            kani::cover!(limit == 0 && now > 0);
            kani::cover!(limit < 0);
        }
        Offer::Fine => {
            assert!(armor && limit > 0 && now >= limit);
            kani::cover!(now == limit);
        }
        Offer::Mend { price, to } => {
            assert!(armor && limit > 0 && limit > now && to >= now && to <= limit);
            assert_eq!(price.rate, value / limit);
            assert_eq!(price.points, (i64::from(limit) - i64::from(now)) as i32);
            assert_eq!(price.twice, level > 25);
            let sum = i64::from(now) + i64::from(limit);
            if level > 25 {
                assert_eq!(to, limit);
            } else if sum > i64::from(i32::MAX) {
                // The wrapped sum is negative. The old protection survives.
                assert_eq!(to, now);
                kani::cover!(now == i32::MAX - 1);
            } else {
                assert_eq!(i64::from(to), sum / 2);
                kani::cover!(sum < 0);
            }
            kani::cover!(
                level == 25 && now == 0 && limit == 1 && value == 12 && costs(price, 12, 1, 12)
            );
            kani::cover!(
                level == 26 && now == 1 && limit == 2 && value == 12 && costs(price, 6, 1, 12)
            );
            kani::cover!(value == -12 && now == 0 && limit == 8 && costs(price, -1, 8, 0));
            kani::cover!(value == 1 && now == 0 && limit == 2 && costs(price, 0, 2, 0));
        }
    }

    // Every possible set of terms, including any result of the division above.
    let terms = Price {
        rate: kani::any(),
        points: kani::any(),
        twice: kani::any(),
    };
    let charged = terms.coins();
    assert!(charged <= i32::MAX as u32);
    if terms.rate == 0 {
        assert_eq!(charged, 0);
    }

    // The low word gives the original signed charge. Its sign bit makes
    // the whole repair free, after doubling where applicable.
    let one = (terms.rate as u32).wrapping_mul(terms.points as u32);
    let bits = if terms.twice {
        one.wrapping_add(one)
    } else {
        one
    };
    assert_eq!(charged, if bits > i32::MAX as u32 { 0 } else { bits });
    kani::cover!(terms.twice && terms.rate == i32::MAX && terms.points == 1 && charged == 0);

    // In the ordinary range the price also agrees with exact arithmetic.
    let now = i32::from(kani::any::<u8>());
    let limit = i32::from(kani::any::<u8>());
    let rate = i32::from(kani::any::<i16>());
    if limit > now {
        let Offer::Mend { price, to } = mend(level, rate, now, limit) else {
            panic!("damaged armor");
        };
        let price = price.coins();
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
