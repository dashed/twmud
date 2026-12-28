impl<L: Line> Wire<L> {
    fn drops_the_rest_of_a_notice(&mut self, text: &[u8]) {
        let _ = self.line.write(text); //~ whole-client-messages
        self.notice.show(text);
    }
}

impl<L: Line> Switched<L> {
    fn sends_out_of_order(&self, text: &[u8]) {
        if let Some(client) = self.entered[0].borrow_mut().as_mut() {
            let _ = client.line.write(text); //~ whole-client-messages
        }
    }
}

impl<L: Line> Link<L> {
    fn bypasses_the_tail(&self, text: &[u8]) {
        if let Some(client) = self.held.borrow_mut().as_mut() {
            let _ = client.line.write(text); //~ whole-client-messages
        }
    }
}
