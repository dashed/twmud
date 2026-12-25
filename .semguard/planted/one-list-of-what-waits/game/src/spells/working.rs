fn planted_begins(heart: &mut Heart<Timer>, sound: Sounding) { heart.in_pulses(3, sound.into()); } //~ one-list-of-what-waits
fn planted_waits(world: &mut World, sound: Sounding) { world.waits(3, sound); }
