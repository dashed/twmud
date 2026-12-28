//! The parts of somebody that a blow may tear off as they die: `make_fun_body_pieces` in fight.c.

use super::Killing;
use super::death::{HOURS_OF_A_MONSTER, OF_A_MONSTER};
use crate::decay::Origin;
use crate::moment::WhileDying;
use crate::newcomers;
use crate::random::Random;
use crate::telling::{Act, Telling, To};
use crate::world::code::ItemKind;
use crate::world::flags::WearFlags;
use crate::world::live::{CharacterId, Place, Rent};
use crate::world::making::of_no_kind;
use crate::world::number::ItemNumber;

/// What is written on something that comes of somebody.
#[derive(Clone, Copy, Debug)]
enum Said {
    /// Before and after their name.
    Of(&'static str, &'static str),
    /// Nobody can tell whose it was.
    Plain(&'static str),
}

use Said::{Of, Plain};

impl Said {
    fn of(self, name: &[u8]) -> Vec<u8> {
        match self {
            Of(before, after) => [before.as_bytes(), name, after.as_bytes()].concat(),
            Plain(text) => text.into(),
        }
    }
}

struct Piece {
    name: &'static str,
    /// In a list, and on the ground.
    short: Said,
    long: Said,
    can_be_taken: bool,
    /// What the others read of the blow, and who struck it.
    room: &'static str,
    killer: &'static str,
}

const fn piece(
    name: &'static str,
    short: Said,
    long: Said,
    can_be_taken: bool,
    room: &'static str,
    killer: &'static str,
) -> Piece {
    Piece {
        name,
        short,
        long,
        can_be_taken,
        room,
        killer,
    }
}

/// `parts`
const PIECES: [Piece; 21] = [
    piece(
        "eyeball eye",
        Of("the eye of ", ""),
        Of("$CmThe eyeball of ", " is lying here.$CN"),
        true,
        "$Cm$n's attack knocks an eye out of $N!$CN",
        "$CmYour attack knocks an eye out of $N!$CN",
    ),
    piece(
        "liver",
        Of("the liver of ", ""),
        Of("$Cm", "'s liver is lying here.$CN"),
        true,
        "$Cm$n's cruel attack blows $N's liver out!$CN",
        "$CmYour cruel attack blows $N's liver out!$CN",
    ),
    piece(
        "arm",
        Of("one of ", "'s arms"),
        Of("$Cm", "'arm is lying here on the ground.$CN"),
        true,
        "$Cm$n's removes $N's arm!$CN",
        "$CmYou remove $N's arm!$CN",
    ),
    piece(
        "bowels",
        Of("", "'s bowels"),
        Of("$CmIck. ", "'s bowels are lying here.$CN"),
        true,
        "$Cm$n disembowels $N!$CN",
        "$CmYou disembowel $N!$CN",
    ),
    piece(
        "tush butt rear ass",
        Of("", "'s rear end"),
        Of("$CmSome one cut of ", "'s butt and left it here.$CN"),
        true,
        "$Cm$n laughs as $s attack severs $N's rear end!$CN",
        "$CmYou laugh as you sever $N's rear end!$CN",
    ),
    piece(
        "right leg",
        Of("", "'s right leg"),
        Of("$Cm", "'s right leg is here.$CN"),
        true,
        "$Cm$N gracefully cuts his leg off! $n chortles merrily!$CN",
        "$CmYou watch in awe as $N cuts his leg off!$CN",
    ),
    piece(
        "left leg",
        Of("the left leg of ", ""),
        Of("$CmThe left leg of ", " is lying here.$CN"),
        true,
        "$Cm$n's screams and strikes $N leg off at the hip!$CN",
        "$CmWith a scream of rage, you strike $N's leg off!$CN",
    ),
    piece(
        "head",
        Of("", "'s ugly head"),
        Of("$Cm", "'s head is lying here, staring at you.$CN"),
        true,
        "$Cm$n severs $N's in a move composed of speed and grace!$CN",
        "$CmWith speed and grace, you sever $N's head!$CN",
    ),
    piece(
        "thumb",
        Of("", "'s thumb"),
        Of("$CmOne of ", "'s thumbs is lying here.$CN"),
        true,
        "$Cm$n's attack severs a thumb from $N!$CN",
        "$CmYour attack severs a thumb from $N!$CN",
    ),
    piece(
        "finger",
        Of("", "'s finger"),
        Of("$CmOne of ", " fingers is lying here.$CN"),
        true,
        "$Cm$n's attack severs a finger from $N!$CN",
        "$CmYour attack severs a finger from $N!$CN",
    ),
    piece(
        "stomach",
        Of("", "'s stomach"),
        Of("$Cm", " lost his stomach here.$CN"),
        true,
        "$CmWith animal force, $n tears $N's stomach out!$CN",
        "$CmWith animal force, you tear $N's stomach out!$CN",
    ),
    piece(
        "heart",
        Of("the once beating heart of ", ""),
        Of("$Cm", "'s once beating heart lies here.$CN"),
        true,
        "$Cm$n's uses pure strength to eviscirate $N!$CN",
        "$CmYou depend upon your fierce strength, and eviscerate $N!$CN",
    ),
    piece(
        "spine",
        Of("the spine of ", ""),
        Of("$CmThe spine of ", " is lying here.$CN"),
        true,
        "$Cm$n's attack shatters $N's spine!$CN",
        "$CmYour attack shatters $N's spine!$CN",
    ),
    piece(
        "intestine",
        Plain("An icky pile of intestines"),
        Plain("$CmAn icky pile of intestines is here - colon and all.$CN"),
        false,
        "$Cm$n hits so hard, that $N pukes up his intestines!$CN",
        "$CmYou hit $N so hard that he pukes up his intestines!$CN",
    ),
    piece(
        "puke vomit",
        Plain("chunky vomit"),
        Plain("$CySome one upchucked on the floor here.$CN"),
        false,
        "$Cy$N throws up all over $n!$CN",
        "$Cy$N throws up all over you!$CN",
    ),
    piece(
        "pool blood",
        Plain("A pool of blood"),
        Plain("$CrBlood has formed a pool on the ground.$CN"),
        false,
        "$Cr$N bleeds horrendously!$CN",
        "$Cr$N bleeds horrendously!$CN",
    ),
    piece(
        "riblet",
        Of("a meaty riblet from ", ""),
        Of("$CmA meaty riblet from ", " is lying here.$CN"),
        true,
        "$Cm$n's explodes $N's chest with a barrage of attacks!$CN",
        "$CmYou cause $N's chest to explode from a barrage of attacks!$CN",
    ),
    piece(
        "nose",
        Of("", "'s nose"),
        Of("$Cm", " lost his nose here.$CN"),
        true,
        "$Cm$n cackles gleefuly as $s attack removes $N's nose!$CN",
        "$CmYou cackle as you sever $N's nose!$CN",
    ),
    piece(
        "ear",
        Of("", "'s ear"),
        Of("$Cm", "'s bloody severed ear is here.$CN"),
        true,
        "$Cm$n's grabs $N's ear and rips it off!$CN",
        "$CmYou rip off $N's ear!$CN",
    ),
    piece(
        "brain",
        Of("the jiggly brain of ", ""),
        Of("$CmThe squishy brain of ", " is here.$CN"),
        true,
        "$Cm$n shatters $N's skull, knocking the brain on the ground!$CN",
        "$CmYou shatter $N's skull, knocking the brain on the ground!$CN",
    ),
    piece(
        "lung",
        Of("a bloody lung from ", ""),
        Of("$CmA blood soaked lung from ", " lies here.$CN"),
        true,
        "$Cm$N screams $s last as $n removes a lung!$CN",
        "$Cm$N's screams are cut short as you remove a lung!$CN",
    ),
];

/// One in ten who die loses one of these.
const SELDOM: i32 = 19;

/// Something may fly off as the killer strikes, who may have left by now. It lies where they died, and
/// rots as the corpse of a monster does.
pub(super) fn tear_off(scene: &mut impl Killing, during: &WhileDying<'_>, killer: CharacterId) {
    let who = during.death.who();
    if scene.random().number(1, 20) < SELDOM {
        return;
    }
    let piece = &PIECES[scene.random().number(0, PIECES.len() as i32 - 1) as usize];
    let Some(is) = scene.world().character(who) else {
        return;
    };
    let name = is.about().short_description.as_bytes();
    let mut item = of_no_kind(ItemNumber::NONE);
    item.name = piece.name.into();
    item.short_description = piece.short.of(name).as_slice().into();
    item.description = Some(piece.long.of(name).as_slice().into());
    item.kind = ItemKind::Trash.into();
    item.values[2] = OF_A_MONSTER;
    item.weight = 10.into();
    item.rent = Rent::NONE;
    if piece.can_be_taken {
        item.wear = WearFlags::TAKE;
    }
    // Nobody reads who did it if they are gone.
    let act = |text| Act::new(text, killer).towards(who);
    scene.act(&act(piece.room), To::Room);
    // Explode can have made the speaker their own killer.
    scene.act_during(during, &act(piece.killer), To::Actor);
    let Some(room) = scene.world().room_of(who) else {
        return;
    };
    if let Ok(item) = newcomers::known_item(item, Place::Room(room), &mut scene.parts()) {
        scene.rots(item, Origin::BodyPart, HOURS_OF_A_MONSTER);
    }
}
