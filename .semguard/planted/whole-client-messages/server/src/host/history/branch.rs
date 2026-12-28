impl<L: Line> Wire<L> {
    fn drops_the_rest_of_a_notice(&mut self, text: &[u8]) {
        let _ = self.line.write(text); //~ whole-client-messages
        self.notice.show(text);
    }
}
