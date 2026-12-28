
impl NameReply {
    fn waits_for_it(&self) {
        let _ = self.0.try_recv();
        let _ = self.0.recv(); //~ ready-names
        let _ = std::sync::mpsc::Receiver::recv(&self.0); //~ ready-names
    }
}
