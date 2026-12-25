//! `show_score` in act.info.c.

use rules::experience::for_next;
use rules::position::Position;

use crate::calendar::UnixTime;
use crate::class::{Class, Levels};
use crate::recovery;
use crate::skills::dodging;
use crate::telling::{Act, Connections, Line, Telling, To, name};
use crate::world::flags::{MonsterFlags, PlayerFlags};
use crate::world::live::{CharacterId, Condition, Player, World};

use super::Pieces;

/// What the server calls each class here, in the order of the classes.
const SHORT: [&str; Class::ALL.len()] = [
    "Ma", "Cl", "Wa", "Th", "Kn", "Dr", "Ps", "Ra", "Sh", "Mo", "Ba",
];

/// What a god can be, by the bits of [`God::position`](savefile::record::God): `pos_list` in
/// cmdtab.c.
const OFFICES: [&str; 14] = [
    "project_manager",
    "assistant_manager",
    "head_builder",
    "head_questor",
    "coder",
    "builder",
    "ambassador",
    "questor",
    "newbie_helper",
    "webmaster",
    "senior_coder",
    "senior_builder",
    "damned",
    "noposition",
];

/// What they are, how they are and what they have.
pub fn score(game: &mut impl Connections, who: CharacterId, now: UnixTime) {
    if let Some(pieces) = sheet(game, who, now) {
        pieces.tell(game, who);
        does_now(game, who);
        let courage = courage(game.world(), who);
        game.tell(who, Line::Colored(courage.as_bytes()));
    }
}

fn sheet(game: &impl Connections, who: CharacterId, now: UnixTime) -> Option<Pieces> {
    let world = game.world();
    let (they, numbers) = (world.character(who)?, world.numbers_of(who)?);
    let (life, classes) = (they.life(), world.classes_of(who)?);
    let player = they.player();
    let is_god = player.is_some_and(|player| player.rank.trust != 0);
    let called = they.about().short_description.as_bytes();
    let mut pieces = Pieces::default();

    if they.traits().flags.has(MonsterFlags::IT) {
        pieces.plain(match game.sees_colors(who) {
            true => "\x1b[35mYou are IT!\x1b[0m  Tag someone!\n\r",
            false => "You are IT!  Tag someone!\n\r",
        });
    }
    if player.is_some() && !is_god {
        let has = |which| they.conditions().of(which);
        if has(Condition::Drunk) > 10 {
            pieces.colored("$CwYou are intoxicated.\n\r$CN");
        }
        // -1 is somebody who never is.
        if has(Condition::Full) < 2 && has(Condition::Full) != -1 {
            pieces.colored("$Cw You are hungry...\n\r$CN");
        }
        if has(Condition::Quenched) < 2 && has(Condition::Quenched) != -1 {
            pieces.colored("$Cw You are thirsty...\n\r$CN");
        }
    }

    let named = |before: &str, after: &str| [before.as_bytes(), called, after.as_bytes()].concat();
    let levels = life.levels();
    let count = classes.count();
    if is_god {
        pieces.colored(named("$CwYou are $CY", "$Cw, an immortal.\n\r$CN"));
        let office = player.map_or(0, |player| player.rank.god.position);
        let offices = OFFICES.iter().enumerate();
        let theirs = offices.filter(|(bit, _)| office >> bit & 1 != 0);
        let theirs: String = theirs.map(|(_, office)| format!(" {office}")).collect();
        pieces.colored(format!("$CwYou are a{theirs}.\n\r"));
    } else if count == 1 {
        let titles = titles(&levels, numbers.sex > 1 || numbers.sex < 0);
        let level = life.level();
        let after = format!(" $Cwa level $CG{level} $Cc{titles}$CN. \n\r");
        pieces.colored(named("$CwYou are $CY", &after));
    }
    if count > 1 && !is_god {
        pieces.colored(named("$CwYou are $CY", "$Cw, a multiclass player.$CN\n\r"));
    }
    if count > 1 || is_god {
        let levels = with_level(&levels).map(|(short, level)| format!("$CC{short}:{level}$CN "));
        let levels: String = levels.collect();
        pieces.colored(format!("Your levels: {levels}\n\r"));
    }

    let most = recovery::body(game, who, now)?;
    let (hit, mana, moves) = (
        life.hit_points(),
        they.energy().mana(),
        they.energy().movement(),
    );
    pieces.colored(format!(
        "You have:$Cr {hit}({}) hit,$Cm {mana}({}) mana and $Cb{moves}({}) move points$CN.\n\r",
        most.most_hit_points(),
        most.most_mana(),
        most.most_movement()
    ));
    let armor = i32::from(numbers.armor) + i32::from(dodging(&world.abilities_of(who)?));
    pieces.colored(format!(
        "Your ac is$Cr(-100 to 20) {}$CN with your dexterity bonus.\n\r",
        (armor / 10).clamp(-100, 20)
    ));
    pieces.colored(format!(
        "You hit bare handed for$CG {}d{}$CN points of damage.\n\r",
        numbers.dice, numbers.sides
    ));
    pieces.colored(format!(
        "Your hit bonus is$CG {}$CN and your damage bonus is $CG{}$CN.\n\r",
        numbers.hit_bonus, numbers.damage_bonus
    ));
    if !is_god {
        let experience = life.experience();
        pieces.colored(format!("You have earned$CG {experience} exp$CN "));
        let needs = with_level(&levels).map(|(short, level)| {
            let more = for_next(level) - experience;
            format!("{short}$CG:{more}$CN ")
        });
        let needs: String = needs.collect();
        pieces.colored(format!(
            "and you need$CG {needs}$CNtill you next level.$CN\n\r"
        ));
    }
    let gold = world.money(who)?.in_hand().cast_signed();
    pieces.colored(format!("You own$Cy {gold}$CN gold and you are$CN "));
    Some(pieces)
}

fn with_level(levels: &Levels) -> impl Iterator<Item = (&'static str, u8)> {
    let all = SHORT.into_iter().zip(levels.0);
    all.filter(|(_, level)| *level != 0)
}

/// One for each class: `ClassTitles`.
fn titles(levels: &Levels, is_woman: bool) -> String {
    let has = Class::ALL
        .into_iter()
        .filter(|class| levels.of(*class) != 0);
    let titles: Vec<_> = has
        .map(|class| class.title(levels.of(class), is_woman))
        .collect();
    titles.join("/")
}

/// Their position, in the line that has begun.
fn does_now(game: &mut impl Connections, who: CharacterId) {
    let world = game.world();
    let Some(they) = world.character(who) else {
        return;
    };
    let text = match they.life().position().known() {
        Some(Position::Dead) => "$Cwumm, dead.$CN\n\r",
        Some(Position::MortallyWounded) => "$Cwwounded, get help.$CN\n\r",
        Some(Position::Incapacitated) => "$Cwincapacitated, seek a cleric.$CN\n\r",
        Some(Position::Stunned) => "$Cwstunned. Just lie down.$CN\n\r",
        Some(Position::Sleeping) => "$Cwsound asleep.$CN\n\r",
        Some(Position::Resting) => "$Cwresting comfortably.$CN\n\r",
        Some(Position::Sitting) => "$Cwsitting down.$CN\n\r",
        Some(Position::Fighting) => match world.opponent(who) {
            Some(other) => {
                let act = Act::new("$CRfighting$CY $N$Cw!$CN\n\r", who).towards(other);
                return game.act(&act, To::Actor);
            }
            None => "$Cwfighting absolutely nothing.$CN\n\r",
        },
        Some(Position::Mounted) if let Some(mount) = world.mount(who) => {
            let mount = name(game, mount, who).to_owned();
            for part in [b"$Cwriding on ".as_slice(), &mount, b".$CN\n\r"] {
                game.tell(who, Line::Colored(part));
            }
            return;
        }
        Some(Position::Standing | Position::Mounted) => "$Cwstanding.$CN\n\r",
        None => "$Cwabsolutely nowhere.$CN\n\r",
    };
    game.tell(who, Line::Colored(text.as_bytes()));
}

/// When they flee. The choice to do so goes along into another shape, but not at how many hit points:
/// there they flee when the game says.
fn courage(world: &World, who: CharacterId) -> String {
    let flees = |player: &Player| player.settings.flags.has(PlayerFlags::WIMPY);
    if !world.player_of(who).is_some_and(flees) {
        return "$CgYou are being a brave adventurer today.$CN\n\r".to_owned();
    }
    let player = world.character(who).and_then(|is| is.player());
    match player.map_or(0, |player| player.settings.wimpy) {
        0 => "$CYYou are a coward.$CN\n\r".to_owned(),
        at => format!("$CyYou are a coward and will flee at$Cg {at}$Cy hit points.$CN\n\r"),
    }
}
