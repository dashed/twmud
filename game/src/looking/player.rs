//! What a god reads of somebody with `player`: `do_player` in act.wizard.c.

use super::{Eyes, items, people};
use crate::commands::{begins, first_that_counts};
use crate::find::{self, People, Wanted, unseen};
use crate::gods::whom::{Inspect, Right, right};
use crate::oneself;
use crate::telling::{Line, Telling, pronoun};
use crate::world::live::{CharacterId, Place};
use crate::world::trust::{GOD, LORD, Trust};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
enum Part {
    Score,
    Attributes,
    Affects,
    Equipment,
    Inventory,
    Container,
    All,
}

impl Part {
    /// The order counts: `a` is attributes, and `al` is all.
    fn read(word: &[u8]) -> Option<Part> {
        [
            ("score", Part::Score),
            ("attr", Part::Attributes),
            ("aff", Part::Affects),
            ("eq", Part::Equipment),
            ("inv", Part::Inventory),
            ("cont", Part::Container),
            ("all", Part::All),
        ]
        .into_iter()
        .find_map(|(name, part)| begins(word, name).then_some(part))
    }

    fn allowed(self, trust: Trust) -> bool {
        match self {
            Part::Score | Part::Attributes | Part::Affects => true,
            Part::Equipment | Part::Inventory => trust >= GOD,
            Part::Container | Part::All => trust >= LORD,
        }
    }
}

/// A player can ask about a monster, too. A monster, including a player in that shape, cannot ask.
pub fn player(game: &mut impl Eyes, who: CharacterId, argument: &[u8]) {
    let world = game.world();
    if world.character(who).and_then(|is| is.player()).is_none() {
        return;
    }
    let (word, rest) = first_that_counts(argument);
    if word == b"list" {
        return usage(game, who);
    }
    let (name, rest) = first_that_counts(rest);
    if name.is_empty() {
        return game.tell(who, Line::Colored(b"$CRPlayer who?$CN\n\r"));
    }
    let Some(other) = find::person(game, who, Wanted::read(&name), People::World) else {
        return game.tell(
            who,
            Line::Colored(b"$CRNo player or mobile by that name in the world.$CN\n\r"),
        );
    };
    // Whoever is above the one asking hears of the attempt even for a word that means nothing.
    let Ok(right) = right::<Inspect>(world, who, other) else {
        let subject = pronoun(game, other, ["It", "He", "She"]);
        let whose = pronoun(game, other, ["its", "his", "her"]);
        let refusal = [
            b"$CR".as_slice(),
            subject,
            b" would disapprove of you looking at ",
            whose,
            b" information.\n\r",
        ]
        .concat();
        let notice = [
            b"$CR".as_slice(),
            unseen::real_names(world, who),
            b" just tried to do a player ",
            &word,
            b" on you.\n\r",
        ]
        .concat();
        game.tell(who, Line::Colored(&refusal));
        return game.tell(other, Line::Colored(&notice));
    };
    let trust = world.rank(who).trust;
    let Some(part) = Part::read(&word).filter(|part| part.allowed(trust)) else {
        return game.tell(
            who,
            "Invalid command type for player, try player list for a listing.\n\r",
        );
    };
    report(game, right, part, rest);
}

fn usage(game: &mut impl Eyes, who: CharacterId) {
    let trust = game.world().rank(who).trust;
    game.tell(
        who,
        Line::Colored(b"Usage:  $CBplayer$CN [ $Cglist$CN | $Cgscore$CN | $Cgattr$CN | $Cgaff$CN "),
    );
    if Part::Inventory.allowed(trust) {
        game.tell(who, Line::Colored(b"| $Cginv$CN | $Cgeq$CN "));
    }
    if Part::Container.allowed(trust) {
        game.tell(who, Line::Colored(b"| $Cgcont$CN | $Cgall$CN "));
    }
    game.tell(who, Line::Colored(b"] $Cb<character>$CN\n\r"));
}

fn report(game: &mut impl Eyes, right: Right<Inspect>, part: Part, rest: &[u8]) {
    let (who, other) = (right.by(), right.to());
    let world = game.world();
    let name = unseen::real_names(world, other);
    let possessions = Place::Carried(other);
    let heading = |what: &[u8]| {
        [
            b"------------------".as_slice(),
            name,
            b"'s ",
            what,
            b"------------------\n\r",
        ]
        .concat()
    };
    let now = game.now();
    match part {
        Part::Score => {
            game.tell(who, &heading(b"score"));
            oneself::score_for(game, other, who, now);
        }
        Part::Attributes => {
            game.tell(who, &heading(b"attributes"));
            oneself::attributes_for(game, other, who, now);
        }
        Part::Affects => {
            game.tell(who, &heading(b"affects"));
            oneself::affects_for(game, other, who);
        }
        Part::Equipment => {
            game.tell(who, &heading(b"equipment"));
            people::equipment(game, who, other);
        }
        Part::Inventory | Part::All => {
            game.tell(who, &heading(b"inventory"));
            let detail = match part {
                Part::All => items::Detail::Contents,
                _ => items::Detail::Plain,
            };
            items::list(game, who, possessions, detail);
        }
        Part::Container => {
            let (word, _) = first_that_counts(rest);
            // Any matching item is enough, even one that can hold nothing.
            let found = unseen::item_in(world, possessions, Wanted::read(&word));
            let Some((id, item)) = found.and_then(|id| Some((id, world.item(id)?))) else {
                let text = [
                    b"There is no container named \"".as_slice(),
                    &word,
                    b"\" in ",
                    name,
                    b"'s inventory.\n\r",
                ]
                .concat();
                return game.tell(who, &text);
            };
            let title = [b"container: ".as_slice(), item.short_description.as_bytes()].concat();
            game.tell(who, &heading(&title));
            items::list(game, who, Place::Inside(id), items::Detail::Plain);
        }
    }
}

#[cfg(kani)]
mod proofs {
    use super::{Part, Trust};

    #[kani::proof]
    fn only_a_lord_can_read_what_is_inside() {
        let trust: i8 = kani::any();
        let part: Part = kani::any();
        let allowed = part.allowed(Trust::from_number(trust));
        let inside = matches!(part, Part::Container | Part::All);
        let belongings = matches!(part, Part::Equipment | Part::Inventory);
        kani::cover!(trust == 7 && inside && !allowed);
        kani::cover!(trust == 8 && inside && allowed);
        kani::cover!(trust == 6 && belongings && allowed);
        assert_eq!(
            allowed,
            (!inside || trust >= 8) && (!belongings || trust >= 6)
        );
    }
}
