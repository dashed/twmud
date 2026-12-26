impl<P> Play<'_, P> {
    // By the player, whichever body they act in.
    fn planted_client(&self, who: CharacterId) -> Option<Id> {
        let is = self.game.world.character(who)?;
        self.sessions.controller(is.login()?.name()) //~ connection-of-a-body
    }

    fn planted_reads(&self, who: CharacterId) -> bool {
        self.connection(who).is_some()
    }
}
