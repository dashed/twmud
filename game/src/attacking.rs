//! What somebody types to begin a fight, to help in one and to get out of it: `hit`, `kill`, `assist`,
//! `rescue`, `taunt`, `hrescue`, `divert`, `circle` and `flee`. act.offensive.c and skills.c.
//!
//! Whoever is badly hurt may run away without typing anything, and so may a monster that is afraid:
//! [`flees`].

use rules::position::Position;

use crate::class::Levels;
use crate::commands::{Call, first_that_counts};
use crate::fight::{self, Blow, Strikes};
use crate::find::{People, Wanted, person};
use crate::peace::Peace;
use crate::pulse::ROUND;
use crate::random::Random;
use crate::sight::{can_see, trust};
use crate::skills::{Ability, Contest, Cost, Draw, Drawn, Mana, Played, Skill, Trial, ask};
use crate::slot::Slot;
use crate::spells::saving::Saving;
use crate::spells::working::{Magic, saves};
use crate::telling::{Act, Line, Stage, Telling, To};
use crate::world::flags::{AffectFlags, DoorFlags, Immunities, MonsterFlags, RoomFlags};
use crate::world::live::{Character, CharacterId, Feeling, Gone, Here, RoomId, World};
use crate::world::number::Direction;
use crate::{feelings, hunt, learning, movement};

/// Whoever has begun a fight, or gone into one, waits so long for their next command.
const TO_STRIKE: u32 = ROUND + 2;

// ---- Beginning ----

/// Somebody strikes whom they name: `do_hit`.
///
/// Nobody sits down to play blackjack yet, where this word means something else.
pub fn hit(scene: &mut (impl Strikes + Peace), who: CharacterId, argument: &[u8]) {
    let world = scene.world();
    let Some(position) = world.character(who).map(|who| who.life().position()) else {
        return;
    };
    if position.number() < Position::Fighting as i8 {
        return scene.tell(who, "Maybe you should get on your feet first.");
    }
    if scene.is_peaceful_around(who) {
        return scene.tell(who, "You feel too peaceful to contemplate violence.\n\r");
    }
    let (name, _) = first_that_counts(argument);
    if name.is_empty() {
        return scene.tell(who, "Hit who?\n\r");
    }
    let Some(whom) = person(scene, who, Wanted::read(&name), People::Here) else {
        return scene.tell(who, NOT_HERE);
    };
    if whom == who {
        scene.tell(who, "You hit yourself..OUCH!.\n\r");
        let act = Act::new("$n hits $mself, and says OUCH!", who);
        return scene.act(&act.towards(whom), To::Room);
    }
    if let Err(why) = may_strike(scene, who, whom) {
        return match why {
            Why::Unseen => scene.tell(who, NOT_HERE),
            Why::Protected => scene.tell(who, "I'm sorry...you can not hit that player.\n\r"),
            Why::God => scene.tell(who, "Y'know, I really dont think thats a good idea!\n\r"),
            Why::Friend => {
                let text = "$N is just such a good friend, you simply can't hit $M.";
                scene.act(&Act::new(text, who).towards(whom), To::Actor);
            }
        };
    }
    let is_up = matches!(
        position.known(),
        Some(Position::Standing | Position::Mounted)
    );
    if !is_up || scene.world().opponent(who) == Some(whom) {
        return scene.tell(who, "You do the best you can!\n\r");
    }
    let _ = scene.strikes(who, whom, Blow::Plain);
    scene.world_mut().holds_back(who, TO_STRIKE);
}

const NOT_HERE: &str = "They aren't here.\n\r";

enum Why {
    /// A god who does not want to be seen by them.
    Unseen,
    /// Players may not fight all players.
    Protected,
    God,
    /// It is their master, who has charmed them.
    Friend,
}

fn may_strike(scene: &impl Stage, who: CharacterId, whom: CharacterId) -> Result<(), Why> {
    let world = scene.world();
    let (Some(is), Some(them)) = (world.character(who), world.character(whom)) else {
        return Err(Why::Unseen);
    };
    let player = them.player();
    let hides_from = player.map_or(0, |player| i32::from(player.rank.invisible));
    let is_charmed = world
        .flags_of(who)
        .is_some_and(|flags| flags.affected.has(AffectFlags::CHARM));
    if hides_from > trust(is, &scene.world().rank(who)) {
        Err(Why::Unseen)
    } else if (is.is_player() && them.is_player() || world.is_free_for_all())
        && world.may_attack(who, whom).is_err()
    {
        Err(Why::Protected)
    } else if player.is_some_and(|player| player.is_god()) {
        Err(Why::God)
    } else if is_charmed && world.leader(who) == Some(whom) {
        Err(Why::Friend)
    } else {
        Ok(())
    }
}

/// Everybody strikes with this word, but for a god who has the power: whoever they name dies at once,
/// and nobody gets anything for it. A player loses nothing by it but what they carry: `do_kill`.
pub fn kill(scene: &mut (impl Strikes + Peace + fight::Dying), who: CharacterId, argument: &[u8]) {
    let own = own_trust(scene, who);
    if own < TRUST_OF_A_LESSER_GOD {
        return hit(scene, who, argument);
    }
    let (name, _) = first_that_counts(argument);
    if name.is_empty() {
        return scene.tell(who, "Kill who?\n\r");
    }
    let Some(whom) = person(scene, who, Wanted::read(&name), People::Here) else {
        return scene.tell(who, NOT_HERE);
    };
    if whom == who {
        return scene.tell(who, "Your mother would be so sad.. :(\n\r");
    }
    let is_monster = |is: &Character| is.player().is_none();
    let is_monster = scene.world().character(whom).is_some_and(is_monster);
    if own < TRUST_OF_A_LORD && !is_monster {
        return;
    }
    let act = |text| Act::new(text, who).towards(whom);
    scene.act(&act("You chop $M to pieces! Ah! The blood!"), To::Actor);
    let felt = Act::new("$N chops you to pieces!", whom).towards(who);
    scene.act(&felt, To::Actor);
    scene.act(&act("$n brutally slays $N"), To::Room);
    if let Some(death) = scene.world_mut().kill(whom) {
        fight::is_slain(scene, death.unrewarded());
    }
}

/// `TRUST_LRGOD` and `TRUST_LORD`
const TRUST_OF_A_LESSER_GOD: i32 = 5;
const TRUST_OF_A_LORD: i32 = 8;

fn own_trust(scene: &impl Stage, who: CharacterId) -> i32 {
    let is = scene.world().character(who);
    is.map_or(0, |is| trust(is, &scene.world().rank(who)))
}

// ---- Helping ----

/// Whoever has so many around them can be helped by nobody else.
const MOST_AROUND: usize = 6;

/// Somebody strikes whom somebody else fights: `do_assist`.
pub fn assist(scene: &mut (impl Strikes + Peace), who: CharacterId, argument: &[u8]) {
    if scene.is_peaceful_around(who) {
        return scene.tell(who, "No one should need assistance here.\n\r");
    }
    let (name, _) = first_that_counts(argument);
    let Some(friend) = person(scene, who, Wanted::read(&name), People::Here) else {
        return scene.tell(who, "Who do you want to assist?\n\r");
    };
    let world = scene.world();
    let refusal = match world.opponent(who) {
        _ if friend == who => Some("Oh, by all means, help yourself...\n\r"),
        Some(whom) if whom == friend => Some("That would be counterproductive?\n\r"),
        Some(_) => Some("You have your hands full right now\n\r"),
        None if world.attackers(friend).count() >= MOST_AROUND => {
            Some("You can't get close enough to them to assist!\n\r")
        }
        None => None,
    };
    if let Some(refusal) = refusal {
        return scene.tell(who, refusal);
    }
    let Some(whom) = world.opponent(friend) else {
        let act = Act::new("But $E's not fighting anyone.", who).towards(friend);
        return scene.act(&act, To::Actor);
    };
    if world.may_attack(who, whom).is_err() {
        return scene.tell(who, "You're not allowed to kill that person.\n\r");
    }
    let _ = scene.strikes(who, whom, Blow::Plain);
    // It is the one who is helped who waits, as in the server.
    scene.world_mut().holds_back(friend, TO_STRIKE);
}

/// Nobody waits by the draw itself, and each of these says what it takes.
const FREE: Cost = Cost {
    mana: Mana::Nothing,
    rounds: 0,
};
const BY_ONE_DRAW: Trial = Trial {
    draw: Draw::Known,
    well: FREE,
    badly: FREE,
};

/// How somebody makes an attacker turn on them, and what is read when nothing can come of it.
struct Relief {
    is_the_enemy: &'static str,
    out_of_reach: &'static [u8],
    takes: Takes,
    too_tired: &'static str,
}

/// It takes so much, and half as much if it goes badly.
enum Takes {
    Movement(i16),
    Mana(i16),
}

const RESCUE: Relief = Relief {
    is_the_enemy: "How can you rescue someone you are trying to kill?\n\r",
    out_of_reach: b"$CwYou can't get close enough to them to rescue!\n\r",
    takes: Takes::Movement(10),
    too_tired: "You don't have enough mobility to attempt a rescue.",
};

/// It is a rescue in all but what it takes, also in what is read of it.
const TAUNT: Relief = Relief {
    is_the_enemy: "How can you taunt someone you are trying to kill?\n\r",
    out_of_reach: b"$CwYou can't get close enough for them to hear you!\n\r",
    takes: Takes::Mana(20),
    too_tired: "You don't have enough energy to taunt them",
};

impl Takes {
    fn can_pay(&self, world: &World, who: CharacterId) -> bool {
        let is = world.character(who);
        is.is_some_and(|is| match self {
            Takes::Movement(all) => is.energy().movement() >= *all,
            Takes::Mana(all) => is.energy().mana() >= *all,
        })
    }

    fn pays(&self, world: &mut World, who: CharacterId, drawn: Drawn) {
        let part = match drawn {
            Drawn::Well => 1,
            Drawn::Badly => 2,
        };
        match self {
            Takes::Movement(all) => world.pay_movement(who, i32::from(*all) / part),
            Takes::Mana(all) => world.pay_mana(who, i32::from(*all) / part),
        }
    }
}

/// Whoever has so many around them is out of reach.
const MOST_TO_RESCUE: usize = 3;

/// Somebody takes the place of somebody else in a fight: `do_rescue`.
pub fn rescue<S: Played>(stage: &mut S, call: Call<'_>) {
    relieves(stage, call, &RESCUE);
}

/// The same with words: `do_taunt`.
pub fn taunt<S: Played>(stage: &mut S, call: Call<'_>) {
    relieves(stage, call, &TAUNT);
}

fn relieves<S: Played>(stage: &mut S, call: Call<'_>, how: &Relief) {
    let me = stage.player();
    let Some(able) = ask(stage, call) else { return };
    let Some(friend) = able.target(stage) else {
        return;
    };
    let world = stage.world();
    if world.opponent(me) == Some(friend) {
        return stage.tell(me, how.is_the_enemy);
    }
    if world.attackers(friend).count() >= MOST_TO_RESCUE {
        return stage.tell(me, Line::Colored(how.out_of_reach));
    }
    let act = |text| Act::new(text, me).towards(friend);
    let room = world.room_of(me);
    let mut people = room.into_iter().flat_map(|room| world.people(room));
    let Some(attacker) = people.find(|one| world.opponent(*one) == Some(friend)) else {
        drop(people);
        return stage.act(&act("But nobody is fighting $M?"), To::Actor);
    };
    drop(people);
    if !how.takes.can_pay(world, me) {
        let act = Act::new(how.too_tired, me);
        return stage.act(&act.hidden(), To::Actor);
    }

    let drawn = able.draw(stage, &BY_ONE_DRAW);
    how.takes.pays(stage.world_mut(), me, drawn);
    match drawn {
        Drawn::Badly => {
            let mine = act("$CYYou try to rescue $N but fail utterly.");
            stage.act(&mine, To::Actor);
            let theirs = act("$CY$n tries to rescue you but fails utterly.");
            stage.act(&theirs.hidden(), To::Other);
            let others = act("$CY$n tries to rescue $N but fails utterly.");
            stage.act(&others.hidden(), To::Room);
        }
        Drawn::Well => {
            let text = b"$CGBanzai!$Cw To the rescue...$CN\n\r";
            stage.tell(me, Line::Colored(text));
            let theirs = "$CGYou are rescued by $N, you are confused!";
            stage.act(&Act::new(theirs, friend).towards(me), To::Actor);
            stage.act(&act("$Cg$n $CGheroically rescues $Cg$N.$CN"), To::Room);
            if stage.world().opponent(friend) == Some(attacker) {
                fight::stop(stage, friend);
            }
            turn_on_each_other(stage, me, attacker);
            stage.world_mut().holds_back(friend, 2 * ROUND);
        }
    }
}

/// Whomever the two fight now, they fight each other from now on.
fn turn_on_each_other(stage: &mut impl Magic, one: CharacterId, other: CharacterId) {
    for who in [other, one] {
        if stage.world().opponent(who).is_some() {
            fight::stop(stage, who);
        }
    }
    stage.faces(one, other);
    stage.faces(other, one);
}

/// Somebody leaps to the front, and all who fight somebody of their group fight them instead:
/// `do_heroic_rescue`. Whoever rescues does not strike back by it.
pub fn heroic_rescue<S: Played>(stage: &mut S, call: Call<'_>) {
    const LEAP: i16 = 10;
    let me = stage.player();
    let Some(able) = ask(stage, call) else { return };
    let world = stage.world();
    let room = world.room_of(me);
    let people: Vec<_> = (room.into_iter())
        .flat_map(|room| world.people(room))
        .collect();
    if !people.iter().any(|one| world.opponent(*one).is_some()) {
        return stage.tell(me, "But there is no battle here!?!?\n\r");
    }
    let left = world.character(me).map(|me| me.energy().movement());
    if left.is_none_or(|left| left < LEAP) {
        let text = "You are too low on mobility to attempt a rescue.\n\r";
        return stage.tell(me, text);
    }
    match able.draw(stage, &BY_ONE_DRAW) {
        Drawn::Badly => {
            stage.world_mut().pay_movement(me, i32::from(LEAP) / 2);
            let text = "You try to plow your way to the front of the battle but stumble.\n\r";
            stage.tell(me, text);
        }
        Drawn::Well => {
            stage.world_mut().pay_movement(me, LEAP.into());
            let act = Act::new("$n leaps heroically to the front of the battle!", me);
            stage.act(&act, To::Room);
            let text = "You heroically leap to the front of the battle!\n\r";
            stage.tell(me, text);
            for enemy in people {
                takes_over(stage, me, enemy);
            }
        }
    }
    stage.world_mut().holds_back(me, 2 * ROUND);
}

/// This one fights somebody else of the group of whoever rescues, if they do, and no longer.
fn takes_over(stage: &mut impl Magic, me: CharacterId, enemy: CharacterId) {
    let world = stage.world();
    let Some(friend) = world.opponent(enemy) else {
        return;
    };
    if enemy == me || friend == me || world.are_grouped(me, enemy) || !world.are_grouped(friend, me)
    {
        return;
    }
    let act = |text| Act::new(text, me).towards(friend).hidden();
    let theirs = act("$n leaps to your rescue, you are confused!");
    stage.act(&theirs, To::Other);
    stage.act(&act("You rescue $N!"), To::Actor);
    stage.act(&act("$n rescues $N!"), To::Room);
    fight::stop(stage, friend);
    fight::stop(stage, enemy);
    stage.faces(enemy, me);

    let world = stage.world_mut();
    let alignment = |who| world.character(who).map_or(0, |is| is.traits().alignment);
    let better = (alignment(friend) - alignment(enemy) / 2) / 50;
    world.leans(me, better);
    world.holds_back(friend, 2 * ROUND);
}

const DIVERTS: Contest = Contest {
    between_equals: 10,
    counts: &[Ability::Dexterity, Ability::Intelligence, Ability::Wisdom],
    armor: false,
    against: Immunities(0),
};

/// Somebody makes whom they fight turn on a monster: `do_divert`.
pub fn divert<S: Played>(stage: &mut S, call: Call<'_>) {
    let me = stage.player();
    let Some(able) = ask(stage, call) else { return };
    if stage.world().opponent(me).is_none() {
        let text = "You have to be fighting someone to divert them!";
        return stage.tell(me, text);
    }
    let Some(monster) = able.target(stage) else {
        return;
    };
    let world = stage.world();
    let Some(enemy) = world.opponent(me) else {
        return;
    };
    let is_crowded = |who| world.attackers(who).count() > 5;
    let refusal = if world.character(monster).is_some_and(Character::is_player) {
        Some(Line::Colored(b"$CgHey, no diverting to players!!!\n\r"))
    } else if enemy == monster {
        Some(Line::Plain(b"You can't make someone fight themselves!"))
    } else if world.mount(monster).is_some() {
        Some(Line::Colored(
            b"$CYThey can't fight someone on a horse!\n\r",
        ))
    } else if is_crowded(me) {
        Some(Line::Colored(
            b"$CYThere are too many people watching you!\n\r",
        ))
    } else if is_crowded(monster) {
        Some(Line::Colored(b"$CYThey can't fight anyone else!\n\r"))
    } else {
        None
    };
    if let Some(refusal) = refusal {
        return stage.tell(me, refusal);
    }
    let (Some(one), other) = (world.contender(me), world.contender(enemy)) else {
        return;
    };
    let chance = DIVERTS.chance(world.chance_of(me, Skill::Divert), &one, other.as_ref());
    let act = |text| Act::new(text, me).towards(monster);
    if chance.comes(stage.random()) {
        stage.world_mut().pay_movement(me, 15);
        let text = b"$CGYaa!$Cw they fell for it!$CN\n\r";
        stage.tell(me, Line::Colored(text));
        let theirs = Act::new("$CG$n have turned to $N!", enemy).towards(monster);
        stage.act(&theirs, To::Actor);
        let others = act("$Cg$n $CGdiverts the fight to $Cg$N.$CN");
        stage.act(&others, To::Room);
        if stage.world().opponent(enemy) == Some(me) {
            fight::stop(stage, enemy);
        }
        fight::stop(stage, me);
        stage.faces(monster, enemy);
        stage.faces(enemy, monster);
    } else {
        stage.world_mut().pay_movement(me, 10);
        let mine = act("$CYYou try to divert the fight to $N but fail utterly.");
        stage.act(&mine, To::Actor);
        let theirs = act("$CY$n tries to divert the fight over your way, but failed!.");
        stage.act(&theirs.hidden(), To::Other);
        let others = act("$CY$n tries to divert the fight to $N but fails utterly.");
        stage.act(&others.hidden(), To::Room);
    }
    stage.world_mut().holds_back(me, 2 * ROUND);
}

// ---- From behind ----

/// Somebody comes behind whom they name and stabs them. Whoever fights is too busy: `do_backstab`.
pub fn backstab<S: Played>(stage: &mut S, call: Call<'_>) {
    let me = stage.player();
    let Some(able) = ask(stage, call) else { return };
    let Some(whom) = able.target(stage) else {
        return;
    };
    let world = stage.world();
    let left = world.character(me).map(|me| me.energy().movement());
    let refusal = if world.attackers(me).next().is_some() {
        "There's no way to reach that back while you're fighting!\n\r"
    } else if world.opponent(me).is_some() {
        "You're too busy to backstab.\n\r"
    } else if left.is_none_or(|left| left < 10) {
        "You are too low on movement to sneak up and backstab.\n\r"
    } else if can_backstab(stage, me, whom) {
        return stabs_in_the_back(stage, me, whom, false);
    } else {
        return;
    };
    stage.tell(me, refusal);
}

/// Somebody gets behind whom others fight and stabs them, in the middle of a fight: `do_backstab` with
/// 376.
pub fn circle<S: Played>(stage: &mut S, call: Call<'_>) {
    let me = stage.player();
    let Some(able) = ask(stage, call) else { return };
    // Whom it is for is asked as for a backstab: they have to be named.
    let Some(whom) = able.target_of(stage, Skill::Backstab) else {
        return;
    };
    let world = stage.world();
    let left = world.character(me).map(|me| me.energy().movement());
    if world.opponent(whom) == Some(me) {
        let act = Act::new("$E's paying far too much attention to you.", me);
        return stage.act(&act.towards(whom), To::Actor);
    }
    if world.opponent(me).is_none() {
        let text = "You would be better off to backstab first.\n\r";
        return stage.tell(me, text);
    }
    if left.is_none_or(|left| left < 15) {
        let text = "You are too low on movement to circle around for another backstab.\n\r";
        return stage.tell(me, text);
    }
    if !can_backstab(stage, me, whom) {
        return;
    }
    let act = |text| Act::new(text, me).towards(whom).hidden();
    let others = act("$n circles around behind $N for a backstab...");
    stage.act(&others, To::Room);
    let mine = act("You circle around behind $N for a backstab...");
    stage.act(&mine, To::Actor);
    let text = "You notice some movement out of the corner of your eye.\n\r";
    stage.tell(whom, text);
    stabs_in_the_back(stage, me, whom, true);
}

/// Whether anything keeps somebody from the back of somebody else. If so, they read what.
pub(crate) fn can_backstab(stage: &mut impl Stage, me: CharacterId, whom: CharacterId) -> bool {
    let world = stage.world();
    let is_huge = world
        .character(whom)
        .is_some_and(|is| is.traits().flags.has(MonsterFlags::HUGE));
    if is_huge {
        let act = Act::new("$N is MUCH too large to backstab", me);
        stage.act(&act.towards(whom), To::Actor);
        return false;
    }
    let refusal = if world.worn(me, Slot::Wielded).is_none() {
        "You poke him in the ribs with your finger.\n\r"
    } else if world.mount(me).is_some() {
        "You couldn't possibly sneak up on someone while riding this beast!\n\r"
    } else if world.mount(whom).is_some() {
        "You can't possibly jump over their mount and backstab!\n\r"
    } else if world.attackers(whom).count() >= 4 {
        "You can't get close enough to them to backstab!\n\r"
    } else if !fight::stabs(world, me) {
        "Only piercing or stabbing weapons can be used to backstab.\n\r"
    } else {
        return true;
    };
    stage.tell(me, refusal);
    false
}

/// They have come behind somebody and stab, and may be noticed. If they are, it is a blow as any other,
/// or none for whoever [circles](circle).
pub(crate) fn stabs_in_the_back<S: Magic>(
    stage: &mut S,
    me: CharacterId,
    whom: CharacterId,
    circles: bool,
) {
    let world = stage.world();
    let is_busy = world.opponent(whom).is_some();
    let helps = i32::from(is_busy) * 4 - i32::from(!can_see(stage, whom, me)) * 4;
    if world.opponent(me).is_some() {
        fight::stop(stage, me);
    }
    stage.faces(me, whom);
    let is_safe = |stage: &mut S, by: Skill, bonus: i32| {
        let safety = stage.world().safety(whom, me, by, bonus, Immunities(0));
        safety.holds(stage.random())
    };
    let around = stage.world().attackers(whom).count() as i32;
    if !circles || !is_safe(stage, Skill::Circle, 2 + around) {
        let world = stage.world();
        let is_awake = world.is_awake(whom);
        let knows = world.skill_of(me, Skill::Backstab).unwrap_or(0) > 0;
        let lands = knows && (!is_awake || !is_safe(stage, Skill::Backstab, helps));
        let (tires, blow) = match lands {
            true => (10, Blow::Backstab),
            false => (5, Blow::Plain),
        };
        stage.world_mut().pay_movement(me, tires);
        let _ = stage.strikes(me, whom, blow);
    }
    if stage.world().opponent(me) == Some(whom) {
        is_noticed(stage, me, whom);
    }
    stage.world_mut().holds_back(me, ROUND);
}

/// The fewer attack whoever was stabbed, the likelier they turn on this one. They forget it in no case.
fn is_noticed(stage: &mut impl Magic, me: CharacterId, whom: CharacterId) {
    let world = stage.world();
    let around = world.attackers(whom).count().max(1) as i32;
    if world.captor(whom).is_none() && stage.random().number(1, 99) <= 100 / around {
        let act = |text| Act::new(text, me).towards(whom);
        let mine = act("$N is infuriated by your attack and turns to face you!");
        stage.act(&mine, To::Actor);
        let others = act("$N is infuriated and turns to face $n!");
        stage.act(&others.hidden(), To::Room);
        let text = "You are infuriated by $N's attack and turn to face them!";
        stage.act(&Act::new(text, whom).towards(me), To::Actor);
        if stage.world().opponent(whom).is_some() {
            fight::stop(stage, whom);
        }
        stage.faces(whom, me);
    }
    feelings::begin(stage, Feeling::Hate, whom, me);
}

// ---- Getting away ----

/// Somebody types that they want to get away: `do_flee`.
pub fn flee(scene: &mut (impl movement::Scene + learning::Scene), who: CharacterId) {
    runs(scene, who, true);
}

/// Somebody runs away without a command, out of fear or because they are badly hurt. Whether they are
/// still in the game: on the way they can run into anything.
pub fn flees(
    scene: &mut (impl movement::Scene + learning::Scene),
    who: CharacterId,
) -> Result<Here, Gone> {
    runs(scene, who, false);
    scene.world().still_there(who)
}

/// So often somebody looks for a way out, in a fight and else.
const TRIES: [u32; 2] = [3, 6];
/// Up to this level, whoever runs away loses nothing by it.
const LAST_TO_LOSE_NOTHING: u8 = 3;

const NO_ESCAPE: &[u8] = b"$CRPANIC!$Cw You couldn't escape!$CN\n\r";

fn runs(scene: &mut (impl movement::Scene + learning::Scene), who: CharacterId, is_typed: bool) {
    if !can_run(scene, who, is_typed) {
        return;
    }
    if scene.random().number(1, 9) < 3 {
        return scene.tell(who, Line::Colored(NO_ESCAPE));
    }
    let [in_a_fight, alone] = TRIES;
    let tries = match scene.world().opponent(who) {
        Some(_) => in_a_fight,
        None => alone,
    };
    for _ in 0..tries {
        let way = scene.random().number(0, 5);
        let way = Direction::from_number(way.into());
        let from = scene.world().room_of(who);
        if let Some((from, way)) = from.zip(way)
            && is_safe(scene.world(), from, way)
        {
            return goes(scene, who, from, way);
        }
    }
    scene.tell(who, Line::Colored(NO_ESCAPE));
}

/// What keeps somebody from running, before they look for a way out.
fn can_run(
    scene: &mut (impl movement::Scene + learning::Scene),
    who: CharacterId,
    is_typed: bool,
) -> bool {
    let world = scene.world();
    let (Some(is), Some(has)) = (world.character(who), world.flags_of(who)) else {
        return false;
    };
    // Fear lifts nobody from their wounds.
    if is.life().hit_points() < 1 {
        return false;
    }
    let is_up = is.life().position().number() >= Position::Fighting as i8;
    let is_webbed = is.causes().effects().any_of(Skill::Web as i16);
    if has.affected.has(AffectFlags::BERSERK) {
        if is_typed {
            scene.tell(who, Line::Colored(b"$CYFlee ???$CR NEVER !$CN\n\r"));
        }
        return false;
    }
    if has.affected.has(AffectFlags::PARALYSIS) {
        return false;
    }
    if world.captor(who).is_some() {
        let text = b"$CYYou struggle to flee but can't!$CN\n\r";
        scene.tell(who, Line::Colored(text));
        return false;
    }
    let sees = |scene: &mut _, text: &'static str, to| {
        Telling::act(scene, &Act::new(text, who).hidden(), to);
    };
    if is_webbed {
        let is_free = saves(scene, who, Saving::Paralysis, 0);
        let (mine, others): (&[u8], _) = match is_free {
            true => (
                b"$CGYou pull free from the sticky webbing!$CN\n\r",
                "$CG$n manages to pull free from the sticky webbing!$CN",
            ),
            false => (
                b"$CrYou are ensared in webs, you cannot move!$CN\n\r",
                "$Cg$n struggles against the webs that hold $m$CN",
            ),
        };
        if !is_free {
            scene.world_mut().holds_back(who, 10 * ROUND);
        }
        scene.tell(who, Line::Colored(mine));
        sees(scene, others, To::Room);
        if !is_free {
            return false;
        }
    }
    if !is_up {
        sees(scene, "$CG$n scrambles madly to $s feet!$CN", To::Room);
        let mine = "$CGPanic-stricken, you scramble to your feet!$CN";
        sees(scene, mine, To::Actor);
        let world = scene.world_mut();
        world.take_position(who, Position::Standing);
        world.holds_back(who, 4 * ROUND);
        return false;
    }
    if is_typed && scene.world().opponent(who).is_none() {
        sees(scene, "$CY$n looks around nervously.$CN", To::Room);
        let mine = "$CYYou coward!  From whom are you fleeing?$CN";
        sees(scene, mine, To::Actor);
        return false;
    }
    true
}

/// Whether nothing is in the way there, and nobody dies of it to be there: `CAN_GO`.
fn is_safe(world: &World, from: RoomId, way: Direction) -> bool {
    let exit = world.room(from).and_then(|room| room.exits[way].as_ref());
    exit.is_some_and(|exit| {
        let to = world.find_room(exit.to).and_then(|room| world.room(room));
        !exit.flags.has(DoorFlags::CLOSED) && to.is_some_and(|to| !to.flags.has(RoomFlags::DEATH))
    })
}

/// They go this way, on whoever they ride, and whom they fought has seen the last of them. A player
/// loses experience by it, the more the better they are.
fn goes(
    scene: &mut (impl movement::Scene + learning::Scene),
    who: CharacterId,
    from: RoomId,
    way: Direction,
) {
    let act = |text| Act::new(text, who).hidden();
    scene.act(&act("$CY$n panics, and attempts to flee.$CN"), To::Room);
    let feet = scene.world().rider(who).unwrap_or(who);
    if !movement::step(scene, feet, way) {
        return scene.act(
            &act("$CR$n tries to flee, but is too exhausted!$CN"),
            To::Room,
        );
    }
    if let Some(whom) = scene.world().opponent(who) {
        fears(scene, who, whom);
    }
    let text = b"$CYYou flee head over heels.$CN\n\r";
    scene.tell(who, Line::Colored(text));
    let left: Vec<_> = scene.world().people(from).collect();
    for one in left {
        if scene.world().opponent(one) == Some(who) {
            fight::stop(scene, one);
        }
    }
    fight::stop(scene, who);
}

/// A monster is afraid from now on of whom it runs away from, or is hunted by them, if it attacks
/// people by itself.
fn fears(
    scene: &mut (impl movement::Scene + learning::Scene),
    who: CharacterId,
    whom: CharacterId,
) {
    let world = scene.world();
    let Some(is) = world.character(who) else {
        return;
    };
    if !is.is_player() {
        return match is.traits().flags.has(MonsterFlags::AGGRESSIVE) {
            false => feelings::begin(scene, Feeling::Fear, who, whom),
            true => hunt::begin(scene, whom, who),
        };
    }
    let theirs = world.character(whom).map(|whom| whom.life().levels());
    let loss = loss(is.life().levels(), theirs.unwrap_or_default());
    if loss > 0 {
        learning::lose(scene, who, loss);
    }
}

/// What a player loses who runs away from somebody: the more the better they are, and nothing if they are
/// no better than the other one.
fn loss(own: Levels, theirs: Levels) -> i32 {
    let (own, theirs) = (best(own), best(theirs));
    if own[0] <= LAST_TO_LOSE_NOTHING {
        return 0;
    }
    ((weight(own) - weight(theirs)) * i32::from(own[0])).max(0)
}

/// The four best of their levels, the best one first.
fn best(levels: Levels) -> [u8; 4] {
    let mut best = [0; 4];
    for mut level in levels.0 {
        for place in &mut best {
            if level > *place {
                std::mem::swap(&mut level, place);
            }
        }
    }
    best
}

/// The best level counts whole, the third best half, and the fourth best a third. The second best does not
/// count: `GetSecMaxLev` and `GetThirdMaxLev` of the server are each one place off.
fn weight([first, _, third, fourth]: [u8; 4]) -> i32 {
    i32::from(first) + i32::from(third) / 2 + i32::from(fourth) / 3
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn the_best_levels_are_in_order() {
        let levels = Levels(kani::any());
        let best = best(levels);
        assert!(best[0] >= best[1] && best[1] >= best[2] && best[2] >= best[3]);
        let one: usize = kani::any_where(|one| *one < levels.0.len());
        assert!(levels.0[one] <= best[0]);
        // Whatever is not among the four is no better than any of them.
        let better = levels.0.iter().filter(|level| **level > best[3]).count();
        assert!(better <= 3);
        kani::cover!(best[3] > 0, "somebody is of four classes");
    }

    #[kani::proof]
    fn nobody_gains_by_running_away() {
        let (own, theirs) = (Levels(kani::any()), Levels(kani::any()));
        let loss_here = loss(own, theirs);
        assert!(loss_here >= 0);
        // Of two who run away from each other, one at most loses something.
        assert!(loss_here == 0 || loss(theirs, own) == 0);
        assert!(best(own)[0] > LAST_TO_LOSE_NOTHING || loss_here == 0);
        kani::cover!(loss_here > 0, "it costs something");
    }
}
