-------------------------------- MODULE Body --------------------------------
(* What becomes of a character's body in the game when its player loses the *)
(* link, says nothing for hours, comes back, is taken over, rents, quits or *)
(* dies, and where the character starts the next time.                      *)
(*                                                                          *)
(* The other half of login/Login.tla. That one says who gets to a character *)
(* and how: here a connection is there with the right password at once, or  *)
(* not at all, and does nothing at the menu but start or leave. This one    *)
(* says what they find. What a save has in it, and what is lost when a save *)
(* goes wrong, is in character.spock and save.spock. That it works for any  *)
(* number of connections and characters is in session.spock.                *)
(*                                                                          *)
(* Source, in the server as patched: nanny() and enter_game() in            *)
(* interpreter.c, close_socket(), check_idling() and stop_writing() in      *)
(* comm.c, do_quit() in act.other.c, recep_rent() in recept.c,              *)
(* extract_char() in handler.c, and the turn of a line in main.c.           *)
(*                                                                          *)
(* Writers of each variable:                                                *)
(*   body     every way in and out; Hour, any line, WalksOut and ComesBack  *)
(*   by       every way in and out; LosesLink                               *)
(*   menu     Arrives, LeavesMenu, TakesOverMenu; every way in and out      *)
(*   late     TakesOver and TakesOverMenu add; LateEnd takes away           *)
(*   idle     Hour counts; any line, coming into the game, and coming back  *)
(*            or taking over clear it                                       *)
(*   kept     Starts, Quits, Rents, Dies                                    *)
(*   reads    whoever comes to the menu                                     *)
(*   unsaved  Types sets it; whatever saves clears it                       *)
(*   the rest are notes for the rules, and the server has no such thing     *)
(*                                                                          *)
(* Walks of both servers are compared with this chart, and one of them      *)
(* found a mistake in it: here the idle hours went on for whoever came back *)
(* or took over, until the first line. nanny() sets them to 0. Whoever was  *)
(* in the void already is not pulled into it again before their first line. *)
(*                                                                          *)
(* Left out: gods, whom check_idling() leaves where they are, and what they *)
(* do to others (purge, and `load player`); link loss in another shape; and *)
(* new characters whose first death does not take them out of the game.     *)
EXTENDS Naturals

CONSTANTS
  Conns,      \* connections
  None,
  Patience,   \* hours of the game without a line until the void: 9

  \* Mistakes. The server makes none of them: all are FALSE in Body.cfg.
  LateEndCounts,   \* the end of a connection takes the link of its successor
  LateLineCounts,  \* a line of a connection that was taken over is carried out
  IdleBodyLeaves,  \* a body without a player goes when its patience is over
  BackInTheVoid,   \* whoever comes back stays in the void
  InnIsKept,       \* the save has the inn until the character rents again
  QuitForgets      \* quitting does not save

VARIABLES
  body,       \* "out", "room", "void": it will come back from there, or
              \* "limbo": the same place, but nobody remembers from where
  by,         \* the connection that controls it
  menu,       \* the connection at the menu with this character
  late,       \* connections that the server has closed, whose client is there
  idle,       \* hours without a line, up to Patience
  kept,       \* where the save says to start: "home" or "inn"
  reads,      \* the same, as whoever is at the menu has read it
  unsaved,    \* something was done that is in no save
  start,      \* where the body came into the game: "home", "inn" or "city"
  left,       \* why it was out of the game the last time
  player,     \* whoever took control last, with the password
  ended,      \* whose end took the link away the last time
  did,        \* whose line was carried out last, since the player took control
  back        \* the player has come back to the body and typed nothing yet

seen == <<body, by, menu, late, idle, kept, reads, unsaved, start>>
notes == <<left, player, ended, did, back>>
vars == <<seen, notes>>

Someone == Conns \cup {None}

TypeOK ==
  /\ body \in {"out", "room", "void", "limbo"}
  /\ {by, menu, player, ended, did} \subseteq Someone
  /\ late \subseteq Conns
  /\ idle \in 0..Patience
  /\ {kept, reads} \subseteq {"home", "inn"}
  /\ start \in {"home", "inn", "city"}
  /\ left \in {"new", "quit", "rented", "died", "crash", "idle"}
  /\ {unsaved, back} \subseteq BOOLEAN

\* A character that has been made, and has never played.
Init ==
  /\ body = "out"
  /\ by = None /\ menu = None /\ late = {}
  /\ idle = 0
  /\ kept = "home" /\ reads = "home" /\ start = "home"
  /\ unsaved = FALSE
  /\ left = "new"
  /\ player = None /\ ended = None /\ did = None
  /\ back = FALSE

In == body # "out"
Free(c) == c # by /\ c # menu /\ c \notin late

------------------------------------------------------------------------------
\* Coming, as far as the menu or a body

\* Nobody has the character.
Arrives(c) ==
  /\ Free(c) /\ ~In /\ menu = None
  /\ menu' = c /\ reads' = kept
  /\ unsaved' = FALSE
  /\ UNCHANGED <<body, by, late, idle, kept, start, notes>>

\* Somebody else is at the menu with it, and is closed.
TakesOverMenu(c) ==
  /\ Free(c) /\ menu # None
  /\ menu' = c /\ reads' = kept
  /\ late' = late \cup {menu}
  /\ UNCHANGED <<body, by, idle, kept, unsaved, start, notes>>

\* c controls the body. It is put back to the room that it was pulled from, and
\* its hours without a line begin again. If they were over, they stay over: it
\* is not pulled away again before the first line.
Controls(c) ==
  /\ by' = c /\ player' = c /\ did' = None /\ back' = TRUE
  /\ idle' = IF idle < Patience THEN 0 ELSE idle
  /\ body' = IF body = "void" /\ ~BackInTheVoid THEN "room" ELSE body

\* The body is in the game without a link.
ComesBack(c) ==
  /\ Free(c) /\ In /\ by = None
  /\ Controls(c)
  /\ UNCHANGED <<menu, late, kept, reads, unsaved, start, left, ended>>

\* Somebody else plays it. close_socket() saves, and then it is as above.
TakesOver(c) ==
  /\ Free(c) /\ In /\ by # None
  /\ Controls(c)
  /\ late' = late \cup {by}
  /\ unsaved' = FALSE
  /\ UNCHANGED <<menu, kept, reads, start, left, ended>>

------------------------------------------------------------------------------
\* The menu

\* enter_game() saves at once, as somebody who has not rented.
Starts(c, where) ==
  /\ menu = c /\ menu' = None
  /\ body' = "room" /\ by' = c /\ start' = where
  /\ idle' = 0
  /\ kept' = IF InnIsKept THEN kept ELSE "home"
  /\ player' = c /\ did' = None /\ back' = FALSE
  /\ UNCHANGED <<late, reads, unsaved, left, ended>>

\* 1.
StartsAgain(c) == menu = c /\ Starts(c, reads)

\* 6, which is refused to whoever would start at an inn.
StartsInACity(c) == reads = "home" /\ Starts(c, "city")

NoCity(c) == menu = c /\ reads = "inn" /\ UNCHANGED vars

\* 0, or the link is lost: there is nothing to save.
LeavesMenu(c) ==
  /\ menu = c
  /\ menu' = None
  /\ UNCHANGED <<body, by, late, idle, kept, reads, unsaved, start, notes>>

------------------------------------------------------------------------------
\* The game

\* Any line ends the hours without one, and the way back out of the void.
Line(c) ==
  /\ by = c
  /\ idle' = 0 /\ back' = FALSE
  /\ body' = IF body = "void" THEN "limbo" ELSE body
  /\ UNCHANGED <<by, menu, late, kept, reads, start, left, player, ended>>

\* A command that changes something.
Types(c) == by = c /\ Line(c) /\ did' = c /\ unsaved' = TRUE

\* The command `save`.
Saves(c) == by = c /\ Line(c) /\ unsaved' = FALSE /\ UNCHANGED did

\* There is a way up.
WalksOut(c) ==
  /\ by = c /\ body = "limbo"
  /\ idle' = 0 /\ back' = FALSE
  /\ body' = "room"
  /\ UNCHANGED <<by, menu, late, kept, reads, unsaved, start, left, player, ended, did>>

\* An hour of the game, 75 seconds. Whoever is idle for too long is saved and
\* pulled into the void, once. The code that ended the game for them is
\* commented out.
Hour ==
  /\ In
  /\ idle' = IF idle < Patience THEN idle + 1 ELSE idle
  /\ IF idle' < Patience \/ idle = Patience
       THEN UNCHANGED <<body, by, unsaved, left, back>>
       ELSE /\ unsaved' = FALSE /\ back' = FALSE
            /\ IF IdleBodyLeaves /\ by = None
                 THEN body' = "out" /\ left' = "idle"
                 ELSE body' = (IF body = "room" THEN "void" ELSE body)
                      /\ UNCHANGED left
            /\ UNCHANGED by
  /\ UNCHANGED <<menu, late, kept, reads, start, player, ended, did>>

\* The way out of the game. The player is at the menu, which has not read the
\* save again: the character is in no room, so it starts at home.
Out(why, place) ==
  /\ In
  /\ body' = "out" /\ by' = None /\ menu' = by
  /\ kept' = place /\ reads' = "home"
  /\ left' = why
  /\ back' = FALSE
  /\ UNCHANGED <<late, idle, start, player, ended, did>>

Quits(c) == by = c /\ Out("quit", "home")
              /\ unsaved' = (QuitForgets /\ unsaved)

\* At an inn.
Rents(c) == by = c /\ body = "room" /\ Out("rented", "inn") /\ unsaved' = FALSE

\* With or without a player.
Dies == Out("died", "home") /\ unsaved' = FALSE

------------------------------------------------------------------------------
\* The ends

\* The body stays, and is saved.
LosesLink(c) ==
  /\ by = c
  /\ by' = None /\ ended' = c
  /\ unsaved' = FALSE
  /\ UNCHANGED <<body, menu, late, idle, kept, reads, start, left, player, did, back>>

\* The client of a connection that the server has closed hangs up.
LateEnd(c) ==
  /\ c \in late
  /\ late' = late \ {c}
  /\ IF LateEndCounts /\ by # None
       THEN by' = None /\ ended' = c
       ELSE UNCHANGED <<by, ended>>
  /\ UNCHANGED <<body, menu, idle, kept, reads, unsaved, start, left, player, did, back>>

\* It sends a line first.
LateLine(c) ==
  /\ c \in late
  /\ IF LateLineCounts /\ In
       THEN did' = c /\ unsaved' = TRUE
       ELSE UNCHANGED <<did, unsaved>>
  /\ UNCHANGED <<body, by, menu, late, idle, kept, reads, start, left, player, ended, back>>

\* The server crashes and is started again. What is in no save is lost here:
\* save.spock says what `tw` does about that.
Crashes ==
  /\ by' = None /\ menu' = None /\ late' = {}
  /\ body' = "out"
  /\ left' = IF In THEN "crash" ELSE left
  /\ back' = FALSE
  /\ UNCHANGED <<idle, kept, reads, unsaved, start, player, ended, did>>

Next ==
  \/ \E c \in Conns :
       \/ Arrives(c)
       \/ TakesOverMenu(c)
       \/ ComesBack(c)
       \/ TakesOver(c)
       \/ StartsAgain(c)
       \/ StartsInACity(c)
       \/ NoCity(c)
       \/ LeavesMenu(c)
       \/ Types(c)
       \/ Saves(c)
       \/ WalksOut(c)
       \/ Quits(c)
       \/ Rents(c)
       \/ LosesLink(c)
       \/ LateEnd(c)
       \/ LateLine(c)
  \/ Dies
  \/ Hour
  \/ Crashes

Spec == Init /\ [][Next]_vars

------------------------------------------------------------------------------
\* The rules

\* Whoever has the character plays it or is at the menu, not both.
EitherMenuOrGame == (by # None => In) /\ (menu # None => ~In)

\* A body loses its player only when that player's own connection ends.
OnlyItsOwnEndCounts == In /\ by = None => ended = player

\* What is done with a character is done by whoever took control last.
OnlyThePlayerActs == did \in {None, player}

\* A body stays in the game until its player ends that, or it dies.
BodiesWait == left # "idle"

\* Whoever comes back to a body is where they left it.
BackWhereTheyWere == back => body # "void"

\* Starting at an inn is for whoever rented the last time.
InnsAreForGuests == In /\ start = "inn" => left = "rented"

\* Leaving the game saves, however it is done.
LeavingSaves == ~In /\ left # "crash" => ~unsaved

=============================================================================
