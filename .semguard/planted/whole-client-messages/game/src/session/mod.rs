
fn drops_a_reply(terminal: &mut gmcp::Terminal, client: &mut crate::client::Client) {
    let _ = terminal.text(Vec::new(), |_| {}); //~ whole-client-messages
    let _ = client.hears_from_terminal(terminal, Vec::new());
}
