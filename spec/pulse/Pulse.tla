------------------------------- MODULE Pulse --------------------------------
(* What a pulse is for the players: whose command is carried out, who reads *)
(* what came of it, and what happens to somebody whose client does not take *)
(* what it is sent. There are four pulses in a second.                      *)
(*                                                                          *)
(* Source: game_loop in main.c, and gmcp_busy and gmcp_update in gmcp.c,    *)
(* with the patches of compat/ applied. game/src/pulse.rs has the same      *)
(* order in Rust, and game/src/client.rs the rules for a client.            *)
(*                                                                          *)
(* The configs:                                                             *)
(*   Pulse.cfg       the server as it is; every rule holds                  *)
(*   Chart.cfg       the same with one player, small enough to draw         *)
(*   Recording.cfg   the real patience, for checking recordings             *)
(*   Broken*.cfg     one deliberate mistake for each rule                   *)
(*                                                                          *)
(* Writers of each variable:                                                *)
(*   part     every step but the two of a client: the part that is done     *)
(*   on       Changes, which gives a client up                              *)
(*   reads    StopsReading, ReadsAgain                                      *)
(*   waits    the same two, and Output                                      *)
(*   behind   Changes                                                       *)
(*   turn     Commands                                                      *)
(*   news     Commands and World, which make some; Output, which sends it   *)
(*   lost     Output                                                        *)
(*                                                                          *)
(* Left out: what World consists of. game/src/pulse.rs has the list, the    *)
(* timers in it are in spec/timers.spock, and when an hour begins there,    *)
(* what happens first is in spec/midnight/Midnight.tla. Also those who come *)
(* and go, commands that make a player wait, and a client that changes its  *)
(* mind within a pulse: the server asks it once for each part, and an       *)
(* answer that comes later counts in the next pulse.                        *)
EXTENDS Naturals

CONSTANTS
  Players,
  Patience,          \* 120: pulses until a client is given up

  \* What the server is built with. The comment gives the right value.
  WorldFirst,        \* FALSE: fights and timers come before the prompts
  AllWaitForOne,     \* FALSE: the server stands still until each client has
                     \*        taken its text
  BehindMayAct,      \* FALSE: a client that is behind has a turn as well
  TextIsDropped,     \* FALSE: what a client does not take is thrown away, as
                     \*        write_to_descriptor in comm.c does with text
  NeverGivenUp       \* FALSE: a client may be behind for as long as it likes

VARIABLES
  part,     \* what was done last in this pulse, or "over"
  on,       \* the connection of each player goes on
  reads,    \* the client takes what it is sent
  waits,    \* text was sent, and the client has not taken it yet
  behind,   \* for how many pulses in a row
  turn,     \* the player had a turn in this pulse
  news,     \* the game has text for the player that is not sent yet
  lost      \* some of what was sent will never arrive

vars == <<part, on, reads, waits, behind, turn, news, lost>>

TypeOK ==
  /\ part \in {"over", "commands", "output", "changes", "prompts", "world"}
  /\ on \in [Players -> BOOLEAN]
  /\ reads \in [Players -> BOOLEAN]
  /\ waits \in [Players -> BOOLEAN]
  /\ behind \in [Players -> 0..Patience]
  /\ turn \in [Players -> BOOLEAN]
  /\ news \in [Players -> BOOLEAN]
  /\ lost \in [Players -> BOOLEAN]

Init ==
  /\ part = "over"
  /\ on = [p \in Players |-> TRUE]
  /\ reads = [p \in Players |-> TRUE]
  /\ waits = [p \in Players |-> FALSE]
  /\ behind = [p \in Players |-> 0]
  /\ turn = [p \in Players |-> FALSE]
  /\ news = [p \in Players |-> FALSE]
  /\ lost = [p \in Players |-> FALSE]

------------------------------------------------------------------------------
\* The clients, between two pulses

\* Some of what was sent before may still be on its way.
StopsReading(p) ==
  /\ part = "over"
  /\ on[p] /\ reads[p]
  /\ reads' = [reads EXCEPT ![p] = FALSE]
  /\ \E some \in BOOLEAN : waits' = [waits EXCEPT ![p] = some]
  /\ UNCHANGED <<part, on, behind, turn, news, lost>>

ReadsAgain(p) ==
  /\ part = "over"
  /\ on[p] /\ ~reads[p]
  /\ reads' = [reads EXCEPT ![p] = TRUE]
  /\ waits' = [waits EXCEPT ![p] = FALSE]
  /\ UNCHANGED <<part, on, behind, turn, news, lost>>

------------------------------------------------------------------------------
\* The parts of a pulse, each for all players

\* Who may have one command carried out, and all who are there read of it.
\* game_loop asks gmcp_busy before get_from_q, and Client::turn does.
Commands ==
  /\ part = "over"
  /\ part' = "commands"
  /\ turn' = [p \in Players |->
       /\ on[p]
       /\ ~waits[p] \/ BehindMayAct
       /\ AllWaitForOne => \A q \in Players : on[q] => ~waits[q]]
  /\ news' = [p \in Players |->
       on[p] /\ (news[p] \/ \E q \in Players : turn'[q])]
  /\ UNCHANGED <<on, reads, waits, behind, lost>>

\* The text for each player goes out. For somebody who is behind, it stays
\* with the game: gmcp_busy again, and Client::send.
Output ==
  /\ part = "commands"
  /\ part' = "output"
  /\ LET sent(q) == on[q] /\ news[q] /\ ~waits[q]
     IN /\ news' = [p \in Players |-> news[p] /\ ~sent(p)]
        /\ waits' = [p \in Players |->
             waits[p] \/ (sent(p) /\ ~reads[p] /\ ~TextIsDropped)]
        /\ lost' = [p \in Players |->
             lost[p] \/ (sent(p) /\ ~reads[p] /\ TextIsDropped)]
  /\ UNCHANGED <<on, reads, behind, turn>>

\* The map and the health of who has GMCP. Here the server counts who is
\* behind: gmcp_update and GMCP_STUCK_PULSES, Client::standing and PATIENCE.
Changes ==
  /\ part = "output"
  /\ part' = "changes"
  /\ behind' = [p \in Players |->
       IF ~on[p] THEN behind[p]
       ELSE IF ~waits[p] THEN 0
       ELSE IF behind[p] < Patience THEN behind[p] + 1
       ELSE behind[p]]
  /\ on' = [p \in Players |->
       on[p] /\ (behind'[p] < Patience \/ NeverGivenUp)]
  /\ UNCHANGED <<reads, waits, turn, news, lost>>

\* Hit points as they are now, for who is not behind.
Prompts ==
  /\ part = IF WorldFirst THEN "world" ELSE "changes"
  /\ part' = IF WorldFirst THEN "over" ELSE "prompts"
  /\ UNCHANGED <<on, reads, waits, behind, turn, news, lost>>

\* The pulse is counted, and whatever is due happens: an hour, timers,
\* monsters, fights. Some players are told of it, in the next pulse.
World ==
  /\ part = IF WorldFirst THEN "changes" ELSE "prompts"
  /\ part' = IF WorldFirst THEN "world" ELSE "over"
  /\ \E some \in SUBSET Players :
       news' = [p \in Players |-> on[p] /\ (news[p] \/ p \in some)]
  /\ UNCHANGED <<on, reads, waits, behind, turn, lost>>

Next ==
  \/ \E p \in Players : StopsReading(p)
  \/ \E p \in Players : ReadsAgain(p)
  \/ Commands
  \/ Output
  \/ Changes
  \/ Prompts
  \/ World

Spec == Init /\ [][Next]_vars

------------------------------------------------------------------------------
\* The rules

\* Whoever has read what they were sent has a turn in each pulse, whatever
\* the clients of the others do.
NobodyWaitsForAnother ==
  part = "commands" => \A p \in Players : on[p] /\ ~waits[p] => turn[p]

\* Nobody acts before they have seen what came of the last thing they did.
NobodyActsBlind ==
  part = "commands" => \A p \in Players : turn[p] => ~waits[p]

\* Text arrives, or the connection ends. None is missing in between.
TextIsWhole == \A p \in Players : on[p] => ~lost[p]

\* The hit points in a prompt are not ahead of the text: whoever gets a
\* prompt has been told of all that has happened to them.
PromptsAreTrue ==
  LET shown == IF WorldFirst THEN "world" ELSE "changes"
  IN part = shown =>
       \A p \in Players : on[p] /\ ~waits[p] => ~news[p]

\* A client is given up when it has been behind for as long as that, not
\* before, and not later.
GivenUpInTime == \A p \in Players : on[p] <=> behind[p] < Patience

=============================================================================
