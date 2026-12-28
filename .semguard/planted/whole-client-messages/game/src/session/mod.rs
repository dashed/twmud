
fn drops_a_reply(terminal: &mut gmcp::Terminal) {
    let _ = terminal.text(Vec::new(), |_| {}); //~ whole-client-messages
    let _ = terminal.enabled();
}
