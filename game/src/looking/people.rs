//! How people are shown: at a glance, closely, and all who are in a room.

use super::{Eyes, MOST_KINDS, items, sees_auras};
use crate::class::Class;
use crate::commands::Command;
use crate::effects::change::Flags;
use crate::effects::lasting::Hands;
use crate::random::Random;
use crate::sight::{View, can_see, can_see_item, is_player};
use crate::skills::Skill;
use crate::skills::shifter::PLATED;
use crate::slot::Slot;
use crate::tag::is_it;
use crate::telling::{Act, Attention, Connections, Line, Phrase, Telling, To, name, reported};
use crate::world::code::Coded;
use crate::world::flags::{AffectFlags, MoreAffectFlags, PlayerFlags};
use crate::world::live::{Character, CharacterId, ItemId, Kind, Place, RoomId};
use crate::world::trust::HIGHEST_LEVEL;
use rules::position::Position;

/// `affected_by_spell`
fn is_under(who: &Character, skill: Skill) -> bool {
    who.causes().effects().any_of(skill.number() as i16)
}

/// Everybody in a room whom somebody sees, or whose life they sense, but themselves and whoever is
/// ridden: that one is told with the rider. Players and riders come first: `list_char_in_room`.
pub(crate) fn list(game: &mut impl Eyes, who: CharacterId, room: RoomId) {
    let world = game.world();
    let affected = |who, flag| {
        let flags = world.flags_of(who);
        flags.is_some_and(|flags| flags.affected.has(flag))
    };
    let senses_life = affected(who, AffectFlags::SENSE_LIFE);
    let mut alone = Vec::new();
    let mut kinds: Vec<(CharacterId, usize)> = Vec::new();
    for other in world.people(room) {
        let Some(is) = world.character(other) else {
            continue;
        };
        let sensed = senses_life && affected(other, AffectFlags::HIDE);
        if other == who || world.rider(other).is_some() || !(sensed || can_see(game, who, other)) {
            continue;
        }
        if kinds.len() == MOST_KINDS || is_player(is) || world.mount(other).is_some() {
            alone.push(other);
            continue;
        }
        let same = |(first, _): &&mut (CharacterId, usize)| looks_like(game, *first, other);
        match kinds.iter_mut().find(same) {
            Some((_, count)) => *count += 1,
            None => kinds.push((other, 1)),
        }
    }
    for other in alone {
        at_a_glance(game, who, other);
    }
    for (first, count) in kinds {
        match count {
            1 => at_a_glance(game, who, first),
            _ => several_at_a_glance(game, who, first, count),
        }
    }
}

/// Whether two monsters are shown as two of the same.
fn looks_like(game: &impl Eyes, one: CharacterId, other: CharacterId) -> bool {
    let world = game.world();
    let shown = |who| {
        let is = world.character(who)?;
        let flags = world.flags_of(who)?;
        Some((
            world.monster_kinds().place(is.monster_entry()?),
            reported(game, who)?.position,
            (flags.affected, flags.more),
            world.opponent(who),
            &is.about().short_description,
        ))
    };
    shown(one) == shown(other)
}

/// All that is shown of one of them, for one who looks.
struct Sight<'a> {
    is: &'a Character,
    position: Coded<Position>,
    flags: Flags,
    /// Of the one who looks.
    own: Flags,
    sees_auras: bool,
}

impl Sight<'_> {
    fn has(&self, flag: AffectFlags) -> bool {
        self.flags.affected.has(flag)
    }

    /// `(dark aura)` or `(light aura)`, for who sees such a thing.
    fn aura(&self) -> &'static str {
        if !self.sees_auras {
            return "";
        }
        match self.is.traits().alignment {
            ..=-350 => "(dark aura)",
            350.. => "(light aura)",
            _ => "",
        }
    }

    /// What the room sees when they are just as their long description says.
    fn as_described(&self) -> Option<&[u8]> {
        let line = self.is.about().long_description.as_ref()?;
        (self.position == self.is.traits().default_position).then_some(line.as_bytes())
    }
}

fn sight<'a>(game: &'a impl Eyes, who: CharacterId, other: CharacterId) -> Option<Sight<'a>> {
    let world = game.world();
    Some(Sight {
        is: world.character(other)?,
        position: reported(game, other)?.position,
        flags: world.flags_of(other)?,
        own: world.flags_of(who)?,
        sees_auras: sees_auras(world, who),
    })
}

/// `show_char_to_char` with mode 0.
fn at_a_glance(game: &mut impl Eyes, who: CharacterId, other: CharacterId) {
    let (own, rank) = (game.world().rank(who), game.world().rank(other));
    let Some(sight) = sight(game, who, other) else {
        return;
    };
    let trusted = own.trust >= rank.unseen_below;
    if own.trust == 0 && sight.has(AffectFlags::HIDE) && !can_see(game, who, other) {
        if sight.own.affected.has(AffectFlags::SENSE_LIFE) && rank.trust == 0 {
            game.tell(who, "You sense hidden life.\n\r");
        }
        return;
    }
    let about = sight.is.about();
    let is_it = is_it(game.world(), other);
    let glow = glow(&sight.flags);
    if let Some(long) = sight.as_described() {
        let mut line = Vec::new();
        if sight.has(AffectFlags::INVISIBLE) {
            line.extend_from_slice(b"(invisible) ");
        }
        if sight.has(AffectFlags::HIDE) {
            line.extend_from_slice(b"(hidden) ");
        }
        if !sight.aura().is_empty() {
            line.extend_from_slice(sight.aura().as_bytes());
            line.push(b' ');
        }
        line.extend_from_slice(long);
        game.tell(who, Line::Colored(&line));
    } else {
        let attention = game.attention(other);
        let mut line = about.short_description.as_bytes().to_vec();
        let player = sight.is.kind() == Kind::Player;
        if player {
            line.push(b' ');
            line.extend_from_slice(game.world().title_of(other));
        }
        let polymorphed = sight.is.is_shape();
        let level = format!(" (I: {})", rank.unseen_below);
        for (shown, mark) in [
            (sight.has(AffectFlags::INVISIBLE), " (invisible)"),
            (polymorphed, " (polymorphed)"),
            (player && attention == Attention::Away, " (linkdead)"),
            (sight.has(AffectFlags::HIDE), " (hidden)"),
            (sight.has(AffectFlags::CHARM), " (charmed)"),
            (rank.unseen_below > 0 && own.trust != 0, &level),
            (game.world().has_chosen(other, PlayerFlags::AFK), " (AFK)"),
            (attention == Attention::Writes, " (WRITING)"),
        ] {
            if shown {
                line.extend_from_slice(mark.as_bytes());
            }
        }
        line.extend(posture(game, who, other, &sight, true));
        if !sight.aura().is_empty() {
            line.push(b' ');
            line.extend_from_slice(sight.aura().as_bytes());
        }
        line.extend_from_slice(b"\n\r");
        if trusted {
            game.tell(who, Line::Colored(&line));
        }
    }
    if is_it {
        game.act(&Act::new("$n is IT!", other).towards(who), To::Other);
    }
    if let Some(glow) = glow {
        game.act(&Act::new(glow, other).towards(who), To::Other);
    }
}

/// `show_mult_char_to_char` with mode 0, for monsters that look the same.
fn several_at_a_glance(game: &mut impl Eyes, who: CharacterId, first: CharacterId, count: usize) {
    let (own, rank) = (game.world().rank(who), game.world().rank(first));
    let Some(sight) = sight(game, who, first) else {
        return;
    };
    let trusted = own.trust >= rank.unseen_below;
    let hidden = sight.has(AffectFlags::HIDE) && !can_see(game, who, first);
    if own.trust == 0 && trusted && hidden {
        if sight.own.affected.has(AffectFlags::SENSE_LIFE) {
            game.tell(who, "You sense hidden forms.\n\r");
        }
        return;
    }
    let about = sight.is.about();
    let aura = sight.aura().as_bytes();
    let count = format!(" [{count}]\n\r");
    let mut line = Vec::new();
    if let Some(long) = sight.as_described() {
        if sight.has(AffectFlags::INVISIBLE) {
            line.extend_from_slice(b"(invisible) ");
        }
        if !aura.is_empty() {
            line.extend_from_slice(aura);
            line.push(b' ');
        }
        line.extend_from_slice(long);
        while let [.., b'\r' | b'\n' | b' '] = line[..] {
            line.pop();
        }
    } else {
        line.extend_from_slice(about.short_description.as_bytes());
        if sight.has(AffectFlags::INVISIBLE) {
            line.extend_from_slice(b" (invisible)");
        }
        if sight.has(AffectFlags::CHARM) {
            line.extend_from_slice(b" (charmed)");
        }
        line.extend(posture(game, who, first, &sight, false));
        if !aura.is_empty() {
            line.push(b' ');
            line.extend_from_slice(aura);
        }
    }
    line.extend_from_slice(count.as_bytes());
    let has = |flag| sight.has(flag);
    let on_fire = is_under(sight.is, Skill::FireShield);
    let glows = [
        (has(AffectFlags::SANCTUARY), "     $n glows white."),
        (on_fire || has(AffectFlags::FIRESHIELD), "     $n blazes."),
        (has(AffectFlags::ILLUSION), "     $n blurs."),
    ];
    game.tell(who, &line);
    for (shown, text) in glows {
        if shown {
            game.act(&Act::new(text, first).towards(who), To::Other);
        }
    }
}

/// What somebody does there. Of a monster on a mount only `alone` says so.
fn posture(
    game: &impl Eyes,
    who: CharacterId,
    other: CharacterId,
    sight: &Sight,
    alone: bool,
) -> Vec<u8> {
    let world = game.world();
    let text = match sight.position.known() {
        Some(Position::Stunned) => " is lying here, stunned.",
        Some(Position::Incapacitated) => " is lying here, incapacitated.",
        Some(Position::MortallyWounded) => " is lying here, mortally wounded.",
        Some(Position::Dead) => " is lying here, dead.",
        Some(Position::Mounted) if alone => match world.mount(other) {
            Some(mount) => {
                let mount = name(game, mount, who);
                return [b" is here, riding ", mount, b"."].concat();
            }
            None => " is standing here.",
        },
        Some(Position::Standing) => " is standing here.",
        Some(Position::Sitting) => " is sitting here.",
        Some(Position::Resting) if sight.has(AffectFlags::MEDITATE) => {
            " is resting here, meditating with nature."
        }
        Some(Position::Resting) => " is resting here.",
        Some(Position::Sleeping) => " is sleeping here.",
        Some(Position::Fighting) => match world.opponent(other) {
            None => " is here struggling with thin air.",
            Some(opponent) if opponent == who => " is here, fighting  YOU!",
            Some(opponent) if world.room_of(opponent) == world.room_of(other) => {
                let opponent = name(game, opponent, who);
                return [b" is here, fighting ", opponent].concat();
            }
            Some(_) => " is here, fighting someone who has already left.",
        },
        _ => " is floating here.",
    };
    text.as_bytes().to_vec()
}

/// All that is around somebody, as one sentence.
fn glow(flags: &Flags) -> Option<Phrase> {
    let one = |flag, text| (flags.affected.has(flag), text);
    let more = |flag, text| (flags.more.has(flag), text);
    let all = [
        one(AffectFlags::FLYING, "$Cbflying$CN"),
        one(AffectFlags::SANCTUARY, "$Cwglowing$CN"),
        one(AffectFlags::FIRESHIELD, "$Crblazing$CN"),
        one(AffectFlags::ILLUSION, "$Ccblurry$CN"),
        more(MoreAffectFlags::ELECSHIELD, "$Cyelectrifying$CN"),
        more(MoreAffectFlags::ACIDSHIELD, "$Cberoding$CN"),
        more(MoreAffectFlags::COLDSHIELD, "$Ccfreezing$CN"),
        more(MoreAffectFlags::POISONSHIELD, "$Cgvenomous$CN"),
        more(MoreAffectFlags::ENERGYSHIELD, "$Crenergizing$CN"),
        more(MoreAffectFlags::MANASHIELD, "$Cwvibrating$CN"),
        more(MoreAffectFlags::MOVESHIELD, "$Cyshimmering$CN"),
        more(MoreAffectFlags::VAMPSHIELD, "$Crdripping$CN"),
        more(MoreAffectFlags::TOLERANCE, "$Cmpulsating$CN"),
    ];
    let there: Vec<_> = all.iter().filter(|(is, _)| *is).collect();
    let mut phrase = Phrase::from("     $n is ");
    for (at, (_, text)) in there.iter().enumerate() {
        phrase = phrase.then(text).then(match there.len() - at {
            1 => ". ",
            2 => " and ",
            _ => ", ",
        });
    }
    (!there.is_empty()).then_some(phrase)
}

/// `show_char_to_char` with mode 1.
pub(super) fn closely(game: &mut impl Eyes, who: CharacterId, other: CharacterId) {
    let world = game.world();
    let (Some(looker), Some(is)) = (world.character(who), world.character(other)) else {
        return;
    };
    let own = game.world().rank(who);
    if own.trust < game.world().rank(other).unseen_below {
        return game.tell(who, "You do not see that here.\n\r");
    }
    let level = i32::from(looker.life().level());
    let [wings, gills] = [Skill::Wings, Skill::Gills].map(|skill| is_under(is, skill));
    let Some(shown) = reported(game, other) else {
        return;
    };
    let hit_points = shown.hit_points;
    let description = is.about().description.clone();
    let (mount, rider) = (world.mount(other), world.rider(other));
    let act = |text| Act::new(text, other).towards(who);
    match description {
        Some(text) => game.tell(who, Line::Colored(text.as_bytes())),
        None => game.act(&act("You see nothing special about $m."), To::Other),
    }
    if let Some(mount) = mount {
        let act = Act::new("$n is mounted on $N.", other).towards(mount);
        game.act_for(&act, who);
    }
    if let Some(rider) = rider {
        let act = Act::new("$n is ridden by $N.", other).towards(rider);
        game.act_for(&act, who);
    }
    let health = health(hit_points, game.world().most_hit_points(other, game.now()));
    let line = [name(game, other, who), health.as_bytes()].concat();
    game.tell(who, Line::Colored(&line));
    if wings {
        game.act(
            &act("$e has powerful wings growing from $s back!"),
            To::Other,
        );
    }
    if gills {
        game.act(&act("$e has scaly gills on $s neck!"), To::Other);
    }
    game.act(&act("\n\r"), To::Other);
    equipment(game, who, other);

    let is_god = own.trust != 0;
    let mut found = false;
    if is_god {
        game.tell(who, "Inventory:\n\r");
    } else if game.world().has_class(who, Class::Thief) && who != other {
        game.tell(who, "\n\rYou attempt to peek at the inventory:\n\r");
    } else {
        return;
    }
    let carried: Vec<_> = game.world().items_in(Place::Carried(other)).collect();
    for item in carried {
        let peeks = |random: &mut _| Random::number(random, 0, HIGHEST_LEVEL) < level;
        if is_god || can_see_item(game, who, item) && peeks(game.random()) {
            items::show(game, who, item, items::Words::Name);
            found = true;
        }
    }
    match (found, is_god) {
        (true, _) => {}
        (false, true) => game.tell(who, "Nothing\n\r"),
        (false, false) => game.tell(who, "You can't see anything.\n\r"),
    }
}

fn health(hit_points: i32, most: i32) -> &'static str {
    // Nobody's limit is below 1.
    match i64::from(hit_points) * 100 / i64::from(most.max(1)) {
        100.. => " is in top form.\n\r",
        75.. => " is barely scratched.\n\r",
        50.. => " is weakening.\n\r",
        40.. => " is wounded.\n\r",
        30.. => " looks seriously injured.\n\r",
        25.. => " looks very bad.\n\r",
        0.. => " is in awful condition.\n\r",
        _ => " is about to die!!\n\r",
    }
}

// ---- What they wear ------------------------------------------------------------------------

/// `where` in constants.c.
fn place(slot: Slot) -> &'static str {
    match slot {
        Slot::Light => "<used as light>    ",
        Slot::RightFinger | Slot::LeftFinger => "<worn on finger>   ",
        Slot::FirstNeck | Slot::SecondNeck => "<worn around neck> ",
        Slot::Body => "<worn on body>     ",
        Slot::Head => "<worn on head>     ",
        Slot::Legs => "<worn on legs>     ",
        Slot::Feet => "<worn on feet>     ",
        Slot::Hands => "<worn on hands>    ",
        Slot::Arms => "<worn on arms>     ",
        Slot::Shield => "<worn as shield>   ",
        Slot::About => "<worn about body>  ",
        Slot::Waist => "<worn about waist> ",
        Slot::RightWrist | Slot::LeftWrist => "<worn on wrist>    ",
        Slot::Wielded => "<wielded>          ",
        Slot::Held => "<held>             ",
        Slot::Loaded => "<loaded>           ",
    }
}

/// An unseen item is distinct from an empty slot. Formed hands and
/// plating take precedence over whatever is in those slots.
enum Worn {
    Unseen,
    Formed(&'static str),
    Visible(ItemId),
}

fn as_worn(
    view: &impl View,
    who: CharacterId,
    other: CharacterId,
) -> Option<[(Slot, Option<Worn>); Slot::ALL.len()]> {
    let is = view.world().character(other)?;
    let (hands, plated) = (is.causes().hands(), is_under(is, Skill::Plate));
    Some(Slot::ALL.map(|slot| {
        let worn = if slot == Slot::Wielded
            && let Some(hands) = hands
        {
            Worn::Formed(match hands {
                Hands::Lances => "shapeshifter formed lances",
                Hands::Blades => "shapeshifter formed blades",
                Hands::Claws => "shapeshifter formed claws",
                Hands::Hammers => "shapeshifter formed hammers",
            })
        } else if plated && PLATED.contains(&slot) {
            Worn::Formed("shapeshifter formed armor plating")
        } else if let Some(item) = view.world().worn(other, slot) {
            if can_see_item(view, who, item) {
                Worn::Visible(item)
            } else {
                Worn::Unseen
            }
        } else {
            return (slot, None);
        };
        (slot, Some(worn))
    }))
}

/// The equipment report for this body alone. No item identity or
/// description can leave here for a slot shown as "Something".
pub(crate) fn outfit(
    view: &impl Connections,
    who: CharacterId,
) -> Option<impl Iterator<Item = (Slot, Option<&[u8]>)>> {
    let world = view.world();
    world.room_of(who)?;
    let pose = reported(view, who)?.position.known();
    let paralysed = world.flags_of(who)?.affected.has(AffectFlags::PARALYSIS);
    Command::find(b"equipment")?
        .needs()
        .posture(pose, paralysed)
        .ok()?;
    Some(
        as_worn(view, who, who)?
            .into_iter()
            .filter_map(move |(slot, worn)| {
                let name = match worn? {
                    Worn::Unseen => None,
                    Worn::Formed(text) => Some(text.as_bytes()),
                    Worn::Visible(id) => Some(world.item(id)?.short_description.as_bytes()),
                };
                Some((slot, name))
            }),
    )
}

/// `show_equiped`. Of what they do not see on somebody else they read nothing.
pub(super) fn equipment(game: &mut impl Eyes, who: CharacterId, other: CharacterId) {
    let Some(wearing) = as_worn(game, who, other) else {
        return;
    };
    let mut found = false;
    for (slot, worn) in wearing {
        let place = format!("[{:2}] {}", slot.number(), place(slot));
        let place = place.as_bytes();
        let Some(worn) = worn else {
            game.tell(who, &[place, b" Nothing\n\r"].concat());
            continue;
        };
        found = true;
        if matches!(worn, Worn::Unseen) && who != other {
            continue;
        }
        game.tell(who, place);
        match worn {
            Worn::Visible(id) => items::show(game, who, id, items::Words::Name),
            Worn::Formed(name) => game.tell(who, format!("{name}\n\r").as_bytes()),
            Worn::Unseen => game.tell(who, "Something\n\r"),
        }
    }
    if !found {
        game.tell(who, "Nothing\n\r");
    }
}
