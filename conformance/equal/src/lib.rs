//! That a function of the C++ server and the rule in Rust that takes its place give the same, for
//! every input and not for samples. Kani proves it: see conformance/equal.sh, which cuts the C++
//! function out of the patched source each time.
//!
//! For each there is a file NAME.c, which calls the function, and one NAME.rs, which compares.

#[cfg(all(kani, feature = "game"))]
mod ability;
#[cfg(all(kani, feature = "game"))]
mod afar;
#[cfg(kani)]
mod affect;
#[cfg(kani)]
mod alignment;
#[cfg(all(kani, feature = "game"))]
mod areas;
#[cfg(all(kani, feature = "game"))]
mod armor;
#[cfg(all(kani, feature = "game"))]
mod attacks;
#[cfg(kani)]
mod bids;
#[cfg(all(kani, feature = "game"))]
mod blackjack;
#[cfg(all(kani, feature = "game"))]
mod builders;
#[cfg(all(kani, feature = "game"))]
mod chance;
#[cfg(kani)]
mod change;
#[cfg(all(kani, feature = "game"))]
mod contest;
#[cfg(kani)]
mod damage;
#[cfg(all(kani, feature = "game"))]
mod duels;
#[cfg(kani)]
mod experience;
#[cfg(all(kani, feature = "game"))]
mod flee;
#[cfg(all(kani, feature = "game"))]
mod hits;
#[cfg(kani)]
mod left;
#[cfg(all(kani, feature = "game"))]
mod lesson;
#[cfg(kani)]
mod level;
#[cfg(all(kani, feature = "game"))]
mod loading;
#[cfg(all(kani, feature = "game"))]
mod mistake;
#[cfg(kani)]
mod position;
#[cfg(all(kani, feature = "game"))]
mod recovery;
#[cfg(all(kani, feature = "game"))]
mod rested;
#[cfg(all(kani, feature = "game"))]
mod rooms;
#[cfg(all(kani, feature = "game"))]
mod saving;
#[cfg(all(kani, feature = "game"))]
mod scraps;
#[cfg(all(kani, feature = "game"))]
mod shops;
#[cfg(all(kani, feature = "game"))]
mod sight;
#[cfg(kani)]
mod skill;
#[cfg(kani)]
mod solo;
#[cfg(all(kani, feature = "game"))]
mod stabs;
#[cfg(kani)]
mod strength;
#[cfg(all(kani, feature = "game"))]
mod suggestion;
#[cfg(all(kani, feature = "game"))]
mod worth;
