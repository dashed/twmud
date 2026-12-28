
impl Resolver {
    fn waits_for_room(&self, request: Request) {
        if let Some(queue) = &self.0 {
            let _ = queue.send(request); //~ ready-names
        }
    }

    fn looks_up_here(&self, address: Ipv4Addr) {
        let _ = name_of(address); //~ ready-names
    }
}
