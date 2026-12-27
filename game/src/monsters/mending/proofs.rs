//! Any signed value and protection, including the limits of the stored numbers.

use super::{Offer, Price, mend, offer};

/// The price can only be divided, exactly once. Check its divisor at that
/// operation and supply every possible integer result, including the one
/// from the real item's cost. The examples below also use real i32 division.
struct Value {
    damaged: bool,
    limit: i32,
    rate: i32,
}

impl std::ops::Div<i32> for Value {
    type Output = i32;

    fn div(self, points: i32) -> i32 {
        assert!(self.damaged && points > 0);
        assert_eq!(points, self.limit);
        self.rate
    }
}

/// Check the four sample purchases through the complete offer at their known inputs.
fn costs(level: u8, value: i32, now: i32, limit: i32, rate: i32, coins: u32) -> bool {
    let Offer::Mend { price, .. } = offer(level, true, value, [now, limit, 0, 0]) else {
        return false;
    };
    price.rate == rate && price.points == limit - now && price.coins() == coins
}

#[kani::proof]
fn each_mender_has_one_rate_and_one_limit() {
    let level: u8 = kani::any();
    kani::cover!(costs(25, 12, 0, 1, 12, 12));
    kani::cover!(costs(26, 12, 1, 2, 6, 12));
    kani::cover!(costs(level, -12, 0, 8, -1, 0));
    kani::cover!(costs(level, 1, 0, 2, 0, 0));

    let armor: bool = kani::any();
    let rate: i32 = kani::any();
    let now: i32 = kani::any();
    let limit: i32 = kani::any();
    let value = Value {
        damaged: armor && now < limit,
        limit,
        rate,
    };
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
            assert_eq!(price.rate, rate);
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
                // Division by two truncates toward zero.
                let left = sum - 2 * i64::from(to);
                assert!(left == 0 || left == sum.signum());
                kani::cover!(sum < 0);
            }
        }
    }

    // Every possible set of terms, including any result of the division above.
    let terms = Price {
        rate: kani::any(),
        points: kani::any(),
        twice: kani::any(),
    };
    let product = terms.rate.wrapping_mul(terms.points);
    assert_eq!(terms.coins(), Price::charge(product, terms.twice));
    let free = Price { rate: 0, ..terms };
    assert_eq!(free.coins(), 0);

    // Every possible single charge, including all products above. Its
    // low word doubles by addition. A set sign bit makes the repair free.
    let one: u32 = kani::any();
    let charged = Price::charge(one as i32, terms.twice);
    assert!(charged <= i32::MAX as u32);
    let bits = if terms.twice {
        one.wrapping_add(one)
    } else {
        one
    };
    assert_eq!(charged, if bits > i32::MAX as u32 { 0 } else { bits });
    let largest = Price {
        rate: i32::MAX,
        points: 1,
        twice: true,
    };
    kani::cover!(largest.coins() == 0);

    // In the ordinary range the price also agrees with exact arithmetic.
    let now: u8 = kani::any();
    let limit: u8 = kani::any();
    let rate = i32::from(kani::any::<i16>());
    if limit > now {
        let points = i32::from(limit - now);
        let now = i32::from(now);
        let limit = i32::from(limit);
        let Offer::Mend { price, to } = mend(level, rate, now, limit) else {
            panic!("damaged armor");
        };
        let price = price.coins();
        let single = rate * points;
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
