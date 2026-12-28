mod planted_visit {
    use super::{CharacterId, RoomId, Scene};

    fn at(game: &mut impl Scene, who: CharacterId, there: RoomId) {
        if crate::movement::come_into(game, who, there).is_ok() { //~ return-from-at
            crate::movement::visit(game, who, there, |_| {});
        }
    }

    fn go_to(game: &mut impl Scene, who: CharacterId, there: RoomId) -> bool {
        crate::movement::come_into(game, who, there).is_ok()
    }
}
