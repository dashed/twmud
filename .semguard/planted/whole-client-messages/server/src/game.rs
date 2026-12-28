
fn skips_the_client(line: &mut impl crate::host::Line) {
    let _ = line.write(b"Now"); //~ whole-client-messages
    let _ = crate::host::Line::write(line, b"Now"); //~ whole-client-messages
}
