use super::{Class, ClassSet, Guards, Refusal};

#[kani::proof]
fn only_members_and_the_right_levels_get_through() {
    let classes = ClassSet(kani::any());
    let level: u8 = kani::any();
    let class: Class = kani::any();
    let refused = Guards::Guild(class).refuses(classes, level);
    let member = classes.0 & ClassSet::of(class).0 != 0;
    assert_eq!(refused.is_none(), member);
    assert!(!matches!(
        refused,
        Some(Refusal::ThrownOut | Refusal::Snarls)
    ));
    assert_eq!(
        Guards::Alkian.refuses(classes, level).is_none(),
        level >= 75
    );
    assert_eq!(Guards::Tower.refuses(classes, level).is_none(), level <= 9);
    assert_eq!(Guards::Abyss.refuses(classes, level), Some(Refusal::Snarls));
    assert_eq!(Guards::Hades.refuses(classes, level), Some(Refusal::Snarls));
    kani::cover!(member && classes.has(Class::Warrior) && class == Class::Bard);
    kani::cover!(refused == Some(Refusal::ByTheArm) && class == Class::Ranger);
    kani::cover!(refused == Some(Refusal::StepsForward));
    kani::cover!(refused == Some(Refusal::InTheWay));
    kani::cover!(level == 9);
    kani::cover!(level == 10);
    kani::cover!(level == 74);
    kani::cover!(level == 75);
}
