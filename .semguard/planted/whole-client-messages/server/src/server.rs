
fn straight_to_the_client(line: &mut impl Line, client: &mut Client) {
    let _ = line.write(b"Ready?"); //~ whole-client-messages
    client.tell(b"Ready?");
    let _ = writes(line, client, &mut Default::default());
}

fn loses_the_count(client: &mut Client, stats: &mut game::gods::stats::Stats) {
    let _ = client.took(1); //~ whole-client-messages
    stats.sent(client.unread().len()); //~ whole-client-messages
    let _ = client.unread();
}
