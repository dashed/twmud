
fn straight_to_the_client(line: &mut impl Line, client: &mut Client) {
    let _ = line.write(b"Ready?"); //~ whole-client-messages
    client.tell(b"Ready?");
    let _ = writes(line, client, &mut Default::default());
}

fn loses_the_count(client: &mut Client, stats: &mut game::gods::stats::Stats) {
    let _ = client.took(1); //~ whole-client-messages
    let _ = client.write_now(|_| Ok::<usize, ()>(1), |_| {}); //~ whole-client-messages
    stats.sent(client.unread().len()); //~ whole-client-messages
    let _ = client.unread();
}

fn skips_the_offer() {
    let _ = Client::new(); //~ whole-client-messages
    let _ = Client::turned_away(); //~ whole-client-messages
    let _ = Client::greeted();
}

fn counts_an_unfinished_message(client: &Client) {
    let _ = client.count_on_return(); //~ whole-client-messages
    let _ = Client::count_on_return(client); //~ whole-client-messages
}
