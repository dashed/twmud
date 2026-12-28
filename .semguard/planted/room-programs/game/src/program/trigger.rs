mod planted {
    use super::World;

    fn owner<W: World + ?Sized>(room: W::Room) -> W::Room { //~ room-programs
        room
    }

    fn script_of<W: World + ?Sized>(world: &W, room: W::Room) -> Option<i64> {
        world.room_with_script(room)?;
        Some(world.number_of_room(room)) //~ room-programs
    }

    mod good {
        use super::World;

        fn owner<W: World + ?Sized>(world: &W, room: W::Room) -> Option<W::Room> {
            world.room_with_script(room)?;
            Some(room)
        }

        fn number<W: World + ?Sized>(world: &W, room: W::Room) -> i64 {
            world.number_of_room(room)
        }
    }
}
