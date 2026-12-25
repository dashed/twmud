/// Nobody makes one by hand:
///
/// ```compile_fail //~ refused-for-a-reason
/// let door = PlantedDoor(3);
/// ```
///
/// ```compile_fail,E061 //~ refused-for-a-reason
/// let door = PlantedDoor(3);
/// ```
///
/// ```no_run,compile_fail //~ refused-for-a-reason
/// let door = PlantedDoor(3);
/// ```
///
/// ```compile_fail,E0423
/// let door = PlantedDoor(3);
/// ```
///
/// An example that says `compile_fail` in its text, and one that has to compile:
///
/// ```
/// let door = game::gods::planted_door();
/// ```
pub struct PlantedDoor(u8);
