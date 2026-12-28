mod planted_visit {
    use super::{CharacterId, RoomId, Scene};

    fn at(game: &mut impl Scene, who: CharacterId, there: RoomId) {
        let _ = crate::movement::come_into(game, who, there); //~ return-from-at
        crate::movement::visit(game, who, there, |_| {});
    }

    fn go_to(game: &mut impl Scene, who: CharacterId, there: RoomId) {
        let _ = crate::movement::come_into(game, who, there);
    }
}
