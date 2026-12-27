fn planted_turns() {
    procedures::turn(play, who, kind); //~ monster-turns
    abilities::turn(play, who, table); //~ monster-turns
    abilities::goes_off(play, skill, target); //~ monster-turns
    procedures::of(world, who);
}
