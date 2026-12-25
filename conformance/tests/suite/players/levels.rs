//! One level more after the other, in the C++ server (`advance_level`) and in the world of `game`, with
//! the same random numbers.

use ephyra::GenExt;
use game::calendar::UnixTime;
use game::class::Class;
use game::random::generators::Generators;
use game::world::live::player::Hands;

use super::*;

/// The highest of anybody here, for whom both have a title.
const HIGHEST: u8 = 50;
const BY_THE_NEW_RULE: i32 = 1;

/// Somebody of some classes, and what they rise in, each time by chance from this seed.
#[derive(Clone, Debug)]
struct Climb {
    save: Save,
    rises: Vec<(Class, u32)>,
}

fn climb(g: &mut Source) -> Climb {
    let mut save = character(g);
    let mut classes = Class::ALL.to_vec();
    while classes.len() > g.int(1..=4) {
        classes.remove(g.index(classes.len()));
    }
    let rises: Vec<_> = (0..g.int(1..=6))
        .map(|_| (*g.pick(&classes), g.int(1..=u32::MAX)))
        .collect();
    save.class = 0;
    (save.level, save.max_level) = ([0; 16], [0; 16]);
    for class in &classes {
        let place = *class as usize;
        save.class |= 1 << place;
        save.level[place] = g.int(1..=HIGHEST - 6);
        // Whoever has died was higher once.
        let lost = if g.int(0..=2) == 0 { g.int(1..=6) } else { 0 };
        save.max_level[place] = save.level[place] + lost;
    }
    for (n, ability) in save.abilities.iter_mut().enumerate() {
        *ability = if n == 1 { 0 } else { g.int(3..=25) };
    }
    save.practices = g.int(0..=120);
    if g.int(0..=4) == 0 {
        save.trust = g.int(1..=9);
    }
    Climb { save, rises }
}

#[test]
fn a_level_brings_the_same_in_both_servers() {
    let mut both = Both::start();
    let outcomes = [
        "never had before",
        "had it before they died",
        "by the old rule",
        "by the new rule",
        "only one class",
        "several classes",
        "a monk",
        "a monk who forgets it",
        "a god",
    ];
    reaches(&outcomes, 300, climb.boxed(), |climb| {
        let save = named(climb.save, NAME);
        let (file, _) = game::save::read(&save.encode()).unwrap().accept_losses();
        fs::write(both.files.save_path(NAME), save.encode()).unwrap();
        both.server.login(NAME).unwrap();
        let entered = enter(&mut both.world, arrival(NAME.as_bytes()), file, &mut Lowest);
        let (who, room) = (entered.who, entered.room);
        // What a monk has lost by rising in another class. The C++ server takes it at the next login.
        let mut lost = Hands::default();
        for (class, seed) in climb.rises {
            let before = both.world.character(who).unwrap().player().unwrap();
            let (learned, trained) = (&before.learned, before.hands);
            let (rule, highest) = (learned.hit_point_rule, learned.highest[class as usize]);
            let mut random = Generators::at(UnixTime(seed.into()));
            let level = both.world.gains_a_level(who, class, &mut random).unwrap();
            let mut there = both.server.rise(class, seed).unwrap();
            assert_eq!(there[0], format!("rose {}", random.library.draw()));
            let after = both.world.character(who).unwrap().player().unwrap();
            if after.hands == Hands::default() {
                lost.dice += trained.dice;
                lost.sides += trained.sides;
            }
            for line in &mut there {
                let less = |what: &str, less: i32| {
                    let number: i32 = line.strip_prefix(what)?.parse().ok()?;
                    Some(format!("{what}{}", number - less))
                };
                let kept = less("dice\t", lost.dice).or_else(|| less("sides\t", lost.sides));
                if let Some(kept) = kept {
                    *line = kept;
                }
            }
            both.is_same(there, (who, room), &format!("{class:?} {level}"));

            let classes = both.world.classes_of(who).unwrap();
            let is_new = level > highest;
            cover(is_new, "never had before");
            cover(!is_new, "had it before they died");
            cover(is_new && rule != BY_THE_NEW_RULE, "by the old rule");
            cover(is_new && rule == BY_THE_NEW_RULE, "by the new rule");
            cover(is_new && classes.is_pure(), "only one class");
            cover(is_new && !classes.is_pure(), "several classes");
            cover(is_new && class == Class::Monk, "a monk");
            cover(lost != Hands::default(), "a monk who forgets it");
            cover(save.trust > 0, "a god");
        }
        both.server.leave(LEFT.0, LEFT.1).unwrap();
        let _ = leave(&mut both.world, who, LEFT.0, LEFT.1.into()).unwrap();
        assert_eq!(both.world.check(), Vec::<String>::new());
    });
    both.stop();
}
