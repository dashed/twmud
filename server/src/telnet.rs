//! What a client says to the server and not to the player's character: telnet commands, as
//! `gmcp_filter` in gmcp.c takes them out of what comes.

const SUB_END: u8 = 240;
const SUB: u8 = 250;
const WILL: u8 = 251;
const COMMAND: u8 = 255;

/// Where one connection is in a command. Each can come in parts.
#[derive(Clone, Copy, Debug, Default)]
pub enum Filter {
    #[default]
    Text,
    Command,
    /// The option of `WILL` and the like comes next.
    Option,
    Sub,
    /// A command in a sub-negotiation, most often its end.
    SubCommand,
}

impl Filter {
    /// What is left of these bytes for [`Typing`](game::commands::Typing).
    ///
    /// No option is answered: there is no GMCP yet, and to all others the server says nothing.
    pub fn text(&mut self, bytes: Vec<u8>) -> Vec<u8> {
        let mut text = bytes;
        text.retain(|byte| self.passes(*byte));
        text
    }

    fn passes(&mut self, byte: u8) -> bool {
        let (next, passes) = match (*self, byte) {
            (Filter::Text, COMMAND) => (Filter::Command, false),
            (Filter::Text, _) => (Filter::Text, true),
            // A byte 255, which `Typing` drops.
            (Filter::Command, COMMAND) => (Filter::Text, true),
            (Filter::Command, WILL..) => (Filter::Option, false),
            (Filter::Command, SUB) => (Filter::Sub, false),
            (Filter::Command | Filter::Option, _) => (Filter::Text, false),
            (Filter::Sub, COMMAND) => (Filter::SubCommand, false),
            (Filter::SubCommand, SUB_END) => (Filter::Text, false),
            (Filter::Sub | Filter::SubCommand, _) => (Filter::Sub, false),
        };
        *self = next;
        passes
    }
}
