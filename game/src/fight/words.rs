//! What is read of a blow: `dam_message` in fight.c.
//!
//! A blow with a weapon, with claws or with teeth has a text of its own for about every fifty hit
//! points that it takes. What spells and skills say is in a file:
//! [`Deeds`](crate::world::template). Whoever wants to know reads the number behind it.

/// A blow, as each of them reads it. `#w` is the word for how somebody strikes, "slash", and `#W`
/// the same of somebody else, "slashes".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Said {
    pub actor: &'static str,
    pub other: &'static str,
    pub room: &'static str,
}

const fn said(actor: &'static str, other: &'static str, room: &'static str) -> Said {
    Said { actor, other, room }
}

/// Up to so many hit points, what is read. The one before says so of fewer.
const HITS: [(i32, Said); 50] = [
    (
        2,
        said(
            "You $CMtickle$CN $N as you #w $M.",
            "$n $CMtickles$CN you as $e #W you.",
            "$n $CMtickles$CN $N with $s #w.",
        ),
    ),
    (
        5,
        said(
            "You $CMnick$CN $N.",
            "$n $CMnicks$CN you.",
            "$n $CMnicks$CN $N.",
        ),
    ),
    (
        7,
        said(
            "You $CMbarely scratch$CN $N as you #w $M.",
            "$n $CMbarely scratches$CN you as $e #W you.",
            "$n $CMbarely scratches$CN $N with $s #w.",
        ),
    ),
    (
        10,
        said("You $CW#w$CN $N.", "$n $CW#W$CN you.", "$n $CW#W$CN $N."),
    ),
    (
        25,
        said(
            "You $CW#w$CN $N hard.",
            "$n $CW#W$CN you hard.",
            "$n $CW#W$CN $N hard.",
        ),
    ),
    (
        50,
        said(
            "You $CW#w$CN $N very hard.",
            "$n $CW#W$CN you very hard.",
            "$n $CW#W$CN $N very hard.",
        ),
    ),
    (
        75,
        said(
            "You $CW#w$CN $N really hard.",
            "$n $CW#W$CN you really hard.",
            "$n $CW#W$CN $N really hard.",
        ),
    ),
    (
        99,
        said(
            "You $CW#w$CN $N extremely hard.",
            "$n $CW#W$CN you extremely hard.",
            "$n $CW#W$CN $N extremely hard.",
        ),
    ),
    (
        150,
        said(
            "You $Cg-massacre-$CN $N with your powerful #w.",
            "$n $Cg-massacres-$CN you with $s powerful #w.",
            "$n $Cg-massacres-$CN $N with $s powerful #w .",
        ),
    ),
    (
        199,
        said(
            "You $Cg-MASSACRE-$CN $N with your powerful #w.",
            "$n $Cg-MASSACRES-$CN you with $s powerful #w.",
            "$n $Cg-MASSACRES-$CN $N with $s powerful #w .",
        ),
    ),
    (
        250,
        said(
            "You $CG=pulverize=$CN $N with your astounding #w.",
            "$n $CG=pulverizes=$CN you with $s astounding #w.",
            "$n $CG=pulverizes=$CN $N with $s astounding #w.",
        ),
    ),
    (
        299,
        said(
            "You $CG=PULVERIZE=$CN $N with your astounding #w.",
            "$n $CG=PULVERIZES=$CN you with $s astounding #w.",
            "$n $CG=PULVERIZES=$CN $N with $s astounding #w.",
        ),
    ),
    (
        350,
        said(
            "You $Cy-=annihilate=-$CN $N with your deadly #w.",
            "$n $Cy-=annihilates=-$CN you with $s deadly #w.",
            "$n $Cy-=annihilates=-$CN $N with $s deadly #w.",
        ),
    ),
    (
        399,
        said(
            "You $Cy-=ANNIHILATE=-$CN $N with your deadly #w.",
            "$n $Cy-=ANNIHILATES=-$CN you with $s deadly #w.",
            "$n $Cy-=ANNIHILATES=-$CN $N with $s deadly #w.",
        ),
    ),
    (
        450,
        said(
            "You $CY==obliterate==$CN $N with your unbelievable #w.",
            "$n $CY==obliterates==$CN you with $s unbelievable #w.",
            "$n $CY==obliterates==$CN $N with $s unbelievable #w.",
        ),
    ),
    (
        499,
        said(
            "You $CY==OBLITERATE==$CN $N with your unbelievable #w.",
            "$n $CY==OBLITERATES==$CN you with $s unbelievable #w.",
            "$n $CY==OBLITERATES==$CN $N with $s unbelievable #w.",
        ),
    ),
    (
        550,
        said(
            "You $Cm*stagger*$CN $N with your amazing #w!",
            "You $Cm*staggers*$CN from $n's amazing #w!",
            "$N $Cm*staggers*$CN under $n's amazing #w!",
        ),
    ),
    (
        599,
        said(
            "You $Cm*STAGGER*$CN $N with your amazing #w!",
            "You $Cm*STAGGERS*$CN from $n's amazing #w!",
            "$N $Cm*STAGGERS*$CN under $n's amazing #w!",
        ),
    ),
    (
        650,
        said(
            "You $Cr-*brutally maul*-$CN $N with your incredible #w!",
            "$n $Cr-*brutally mauls*-$CN you with $s incredible #w!",
            "$n $Cr-*brutally mauls*-$CN $N with $s incredible #w!",
        ),
    ),
    (
        699,
        said(
            "You $Cr-*BRUTALLY MAUL*-$CN $N with your incredible #w!",
            "$n $Cr-*BRUTALLY MAULS*-$CN you with $s incredible #w!",
            "$n $Cr-*BRUTALLY MAULS*-$CN $N with $s incredible #w!",
        ),
    ),
    (
        750,
        said(
            "You $CR=*demolish*=$CN $N with your lethal #w!",
            "$n $CR=*demolishes*=$CN you with $s lethal #w!",
            "$n $CR=*demolishes*=$CN $N with $s lethal #w!",
        ),
    ),
    (
        799,
        said(
            "You $CR=*DEMOLISH*=$CN $N with your lethal #w!",
            "$n $CR=*DEMOLISHES*=$CN you with $s lethal #w!",
            "$n $CR=*DEMOLISHES*=$CN $N with $s lethal #w!",
        ),
    ),
    (
        850,
        said(
            "You $Cc-=*pulpify*=-$CN $N with your fatal #w!",
            "$n $Cc-=*pulpifies*=-$CN you with $s fatal #w!",
            "$n $Cc-=*pulpifies*=-$CN $N with $s fatal #w!",
        ),
    ),
    (
        899,
        said(
            "You $Cc-=*PULPIFY*=-$CN $N with your fatal #w!",
            "$n $Cc-=*PULPIFIES*=-$CN you with $s fatal #w!",
            "$n $Cc-=*PULPIFIES*=-$CN $N with $s fatal #w!",
        ),
    ),
    (
        950,
        said(
            "You $CC==*liquefy*==$CN $N with your baneful #w!",
            "$n $CC==*liquefies*==$CN you with $s baneful #w!",
            "$n $CC==*liquefies*==$CN $N with $s baneful #w!",
        ),
    ),
    (
        999,
        said(
            "You $CC==*LIQUEFY*==$CN $N with your baneful #w!",
            "$n $CC==*LIQUEFIES*==$CN you with $s baneful #w!",
            "$n $CC==*LIQUEFIES*==$CN $N with $s baneful #w!",
        ),
    ),
    (
        1050,
        said(
            "You $Cg**devestate**$CN $N with your virulent #w!",
            "$n $Cg**devestates**$CN you with $s virulent #w!",
            "$n $Cg**devestates**$CN $N with $s virulent #w!",
        ),
    ),
    (
        1099,
        said(
            "You $Cg**DEVESTATE**$CN $N with your virulent #w!",
            "$n $Cg**DEVESTATES**$CN you with $s virulent #w!",
            "$n $Cg**DEVESTATES**$CN $N with $s virulent #w!",
        ),
    ),
    (
        1150,
        said(
            "You $CG-**thrash**-$CN $N with your virulent #w!",
            "$n $CG-**thrashs**-$CN you with $s virulent #w!",
            "$n $CG-**thrashs**-$CN $N with $s virulent #w!",
        ),
    ),
    (
        1199,
        said(
            "You $CG-**THRASH**-$CN $N with your virulent #w!",
            "$n $CG-**THRASHS**-$CN you with $s virulent #w!",
            "$n $CG-**THRASHS**-$CN $N with $s virulent #w!",
        ),
    ),
    (
        1250,
        said(
            "You $Cy=**shatter**=$CN $N with your virulent #w!",
            "$n $Cy=**shatters**=$CN you with $s virulent #w!",
            "$n $Cy=**shatters**=$CN $N with $s virulent #w!",
        ),
    ),
    (
        1299,
        said(
            "You $Cy=**SHATTER**=$CN $N with your virulent #w!",
            "$n $Cy=**SHATTERS**=$CN you with $s virulent #w!",
            "$n $Cy=**SHATTERS**=$CN $N with $s virulent #w!",
        ),
    ),
    (
        1350,
        said(
            "You $CY-=**dismantle**=-$CN $N with your virulent #w!",
            "$n $CY-=**dismantles**=-$CN you with $s virulent #w!",
            "$n $CY-=**dismantles**=-$CN $N with $s virulent #w!",
        ),
    ),
    (
        1399,
        said(
            "You $CY-=**DISMANTLE**=-$CN $N with your virulent #w!",
            "$n $CY-=**DISMANTLES**=-$CN you with $s virulent #w!",
            "$n $CY-=**DISMANTLES**=-$CN $N with $s virulent #w!",
        ),
    ),
    (
        1450,
        said(
            "You $CB==**cripple**==$CN $N with your virulent #w!",
            "$n $CB==**cripples**==$CN you with $s virulent #w!",
            "$n $CB==**cripples**==$CN $N with $s virulent #w!",
        ),
    ),
    (
        1499,
        said(
            "You $CB==**CRIPPLE**==$CN $N with your virulent #w!",
            "$n $CB==**CRIPPLES**==$CN you with $s virulent #w!",
            "$n $CB==**CRIPPLES**==$CN $N with $s virulent #w!",
        ),
    ),
    (
        1550,
        said(
            "You $Cm***level***$CN $N with your virulent #w!",
            "$n $Cm***levels***$CN you with $s virulent #w!",
            "$n $Cm***levels***$CN $N with $s virulent #w!",
        ),
    ),
    (
        1599,
        said(
            "You $Cm***LEVEL***$CN $N with your virulent #w!",
            "$n $Cm***LEVELS***$CN you with $s virulent #w!",
            "$n $Cm***LEVELS***$CN $N with $s virulent #w!",
        ),
    ),
    (
        1650,
        said(
            "You $Cr-***butcher***-$CN $N with your virulent #w!",
            "$n $Cr-***butchers***-$CN you with $s virulent #w!",
            "$n $Cr-***butchers***-$CN $N with $s virulent #w!",
        ),
    ),
    (
        1699,
        said(
            "You $Cr-***BUTCHER***-$CN $N with your virulent #w!",
            "$n $Cr-***BUTCHERS***-$CN you with $s virulent #w!",
            "$n $Cr-***BUTCHERS***-$CN $N with $s virulent #w!",
        ),
    ),
    (
        1750,
        said(
            "You $CR=***cream***=$CN $N with your virulent #w!",
            "$n $CR=***creams***=$CN you with $s virulent #w!",
            "$n $CR=***creams***=$CN $N with $s virulent #w!",
        ),
    ),
    (
        1799,
        said(
            "You $CR=***CREAM***=$CN $N with your virulent #w!",
            "$n $CR=***CREAMS***=$CN you with $s virulent #w!",
            "$n $CR=***CREAMS***=$CN $N with $s virulent #w!",
        ),
    ),
    (
        1850,
        said(
            "You $Cc-=***cremate***=-$CN $N with your virulent #w!",
            "$n $Cc-=***cremates***=-$CN you with $s virulent #w!",
            "$n $Cc-=***cremates***=-$CN $N with $s virulent #w!",
        ),
    ),
    (
        1899,
        said(
            "You $Cc-=***CREMATE***=-$CN $N with your virulent #w!",
            "$n $Cc-=***CREMATES***=-$CN you with $s virulent #w!",
            "$n $Cc-=***CREMATES***=-$CN $N with $s virulent #w!",
        ),
    ),
    (
        1950,
        said(
            "You $CC==***mutilate***==$CN $N with your virulent #w!",
            "$n $CC==***mutilates***==$CN you with $s virulent #w!",
            "$n $CC==***mutilates***==$CN $N with $s virulent #w!",
        ),
    ),
    (
        1999,
        said(
            "You $CC==***MUTILATE***==$CN $N with your virulent #w!",
            "$n $CC==***MUTILATES***==$CN you with $s virulent #w!",
            "$n $CC==***MUTILATES***==$CN $N with $s virulent #w!",
        ),
    ),
    (
        2050,
        said(
            "You $CB****destroy****$CN $N with your virulent #w!",
            "$n $CB****destroys****$CN you with $s virulent #w!",
            "$n $CB****destroys****$CN $N with $s virulent #w!",
        ),
    ),
    (
        2099,
        said(
            "You $CB****DESTROY****$CN $N with your virulent #w!",
            "$n $CB****DESTROYS****$CN you with $s virulent #w!",
            "$n $CB****DESTROYS****$CN $N with $s virulent #w!",
        ),
    ),
    (
        2150,
        said(
            "You $Cb-****destroy****-$CN $N with your virulent #w!",
            "$n $Cb-****destroys****-$CN you with $s virulent #w!",
            "$n $Cb-****destroys****-$CN $N with $s virulent #w!",
        ),
    ),
    (
        2199,
        said(
            "You $Cb-****DESTROY****-$CN $N with your virulent #w!",
            "$n $Cb-****DESTROYS****-$CN you with $s virulent #w!",
            "$n $Cb-****DESTROYS****-$CN $N with $s virulent #w!",
        ),
    ),
];

/// Above all of them.
const MOST: Said = said(
    "You $Cg*$CG*$CyD$CYE$CmS$CrT$CRR$CcO$CCY$CB*$Cb*$CN $N with your virulent #w!",
    "$n $Cg*$CG*$CyD$CYE$CmS$CMT$CRR$CrO$CcY$CCS$CB*$Cb*$CN you with $s virulent #w!",
    "$n *$CB*$Cb*$Cg*$CG*$CyD$CYE$CmS$CMT$CRR$CrO$CcY$CCS$CB*$Cb*$Cg*$CG*$CN* $N with $s virulent #w!",
);

/// One of them is drawn.
pub(super) const MISSES: [Said; 4] = [
    said("You miss $N.", "$n misses you.", "$n misses $N."),
    said(
        "You swing at $N.",
        "$n swings at you.",
        "$n swings in the direction of $N.",
    ),
    said(
        "You aim for $N's head but $E ducks!",
        "$n aims for your head but you duck out of the way!.",
        "$n aims for a head shot but $N ducks!",
    ),
    said(
        "You try to #w $N, but just miss $M.",
        "You feel a slight breeze as $n barely misses you.",
        "$n tries to #w $N, but just misses.",
    ),
];

/// What is read of a blow that takes so many hit points, but none.
pub(super) fn of_a_hit(points: i32) -> Said {
    let row = HITS.iter().find(|(most, _)| points <= *most);
    row.map_or(MOST, |(_, said)| *said)
}
