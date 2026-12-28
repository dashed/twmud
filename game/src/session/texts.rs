//! What a connection reads that is not in the game.

/// The client shows what is typed again, and begins a line. Before every answer to a line that is
/// not a command.
pub(super) const ECHO_ON: &[u8] = b"\xff\xfc\x01\r\n\0";
/// The client stops showing what is typed, for a password.
pub(super) const ECHO_OFF: &[u8] = b"\xff\xfb\x01\0";

/// After the greeting: the second wipes out the first.
pub(super) const WAIT: &str = "Please wait\x1b[2K\n\r";
pub(super) const WHO: &str = "By what name do you wish to be known? ";
pub(super) const HOURS: &str = concat!(
    "Unfortunately, Drexel has required that we not accept connections\n\r",
    "from mortals during the hours of 8 AM - 6 PM, Mon - Fri.  While these\n\r",
    "restrictions are in place, rent on items that are not limited has\n\r",
    "eliminated.  Please call back after 6.\n\r",
);
pub(super) const ILLEGAL_NAME: &str = "Illegal name, please try another.Name: ";
pub(super) const IN_USE: &str =
    "Already playing, to Csocket current character and reconnect.\n\rEnter Password:";
pub(super) const UNREADABLE: &str =
    "\n\rThis character's file cannot be read.  Please contact an imp.\n\r";
pub(super) const DENIED: &str = "\n\rYou have been denied access.\n\r";
pub(super) const NO_PASSWORD: &str = "Illegal password.  Please contact an imp.\n\r";
pub(super) const NOT_FROM_HERE: &str = "Sorry, new characters are not allowed from your site!\r\n\
    Please mail tw@tw.imaxx.net if you have questions.\n\r";
pub(super) const YES_OR_NO: &str = "Please type Yes or No? ";
pub(super) const NO_HELP: &str = "\n\rSorry there is no help available at the moment\n\r";
pub(super) const REROLL: &str = "\n\rYou decide the shell the gods prepared for you is unworthy \
    for your soul.\n\rYou begin to wait, as they grumblingly begin to forge yet another shell \
    for\n\ryour soul to occupy.....\n\r";
pub(super) const CLASS: &str = "\n\rIf you are not happy with your stats or the classes available \
    type 'R' to reroll.\n\rOtherwise enter the class you would like or type '?' for help.\n\r\
    Class:  ";
pub(super) const PRESS_RETURN: &str = "\n\r\n*** PRESS RETURN: ";
pub(super) const LOCKED: &str = "Sorry, the game is locked because it is full or being reebooted\n\r\
    for repairs.  Please do NOT keep trying to log in.  If you do keep\n\r\
    trying, you will be banned from playing here anymore.\n\r";

pub(super) const MENU: &str = "\n\rWelcome to Thieves World.\n\r\
    0] Exit from Thieves World.\n\r\
    1] Enter the game at Sanctuary.\n\r\
    2] Enter description.\n\r\
    3] Read the background story.\n\r\
    4] Change password.\n\r\
    5] Delete this character.\n\r\
    6] Enter the game at another location.\n\r\n\r   Pick one: ";

/// To a new player who has to wait until a god lets them in.
pub(super) const ATTENTION: &str = "\
    --------------->>>>>>>>>>>>>>>>>>>ATTENTION<<<<<<<<<<<<<<<<<----------------\n\r\n\r\
    New Players must wait! for an Immortal to authorize their entrance into\n\r\
    Thieves World\n\r\n\r\
    By pressing the return key you are paging any available Immortal that you\n\r\
    wish to enter the game. If you get no response then either your name is\n\r\
    inappropiate for Thieves World or no Immortal is currently available.\n\r\
    Please try again because we value you as a player of Thieves World and\n\r\
    look forward to seeing you again!\n\r\n\r\
    PLEASE BE PATIENT AND ALLOW AN IMMORTAL TO REVIEW YOUR CASE AND AUTHORIZE YOU!\n\r\n\r";

/// After a page that is not the last.
pub(super) const MORE: &str = "*** Press return to continue / Any other key to exit ***";

pub(super) const OTHERS_NEED_THE_PEN: &str =
    "Others need the pen: what you have written is on the board.\n\r";
pub(super) const NOTHING_TO_WRITE_ON: &str = "You have nothing left to write on.\n\r";
