
fn straight_to_the_client(line: &mut impl Line, client: &mut Client) {
    let _ = line.write(b"Ready?"); //~ whole-client-messages
    client.tell(b"Ready?");
    let _ = writes(line, client, &mut Default::default());
}
