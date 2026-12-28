
fn again<H: Host>(server: &mut Server<H>, now: UnixTime) {
    server.who = Check::opened(); //~ one-who-visit
    server.before_wait(now);
}
