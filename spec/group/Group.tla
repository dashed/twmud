------------------------------- MODULE Group -------------------------------
(* How somebody goes from one room to the next with all who follow them,    *)
(* and what becomes of it when a trap or a program moves or ends one of     *)
(* them.                                                                    *)
(*                                                                          *)
(* Source: do_move, MoveGroup, RawMove and DisplayMove in src/act.move.c,   *)
(* with the patches of compat/ applied. game/src/movement.rs is the same in *)
(* Rust. That nobody follows in a circle is proved in spec/company.spock,   *)
(* and that everybody is in one place at a time in spec/places.spock.       *)
(*                                                                          *)
(* The configs:                                                             *)
(*   Group.cfg       the Rust server; every rule holds                      *)
(*   Chart.cfg       the same with one follower, small enough to draw       *)
(*   Recording.cfg   three followers, for checking recordings               *)
(*   Original.cfg    greets each one as they come, as before patch 0107     *)
(*   Broken*.cfg     one deliberate mistake for each rule                   *)
(*                                                                          *)
(* Writers of each variable:                                                *)
(*   at       Come, Die, Trap, Program                                      *)
(*   leader   Die, Trap and Program, when somebody is gone                  *)
(*   step     every step but Program                                        *)
(*   put      Trap and Program set it, and Ask clears it                    *)
(*   paid     Pay                                                           *)
(*   newest   Come, and every step after it                                 *)
(*   greets   Greet, and every step after it                                *)
(*                                                                          *)
(* Left out: mounts, which go where their riders go; the most that a group  *)
(* can be told of, 100; what is asked before somebody goes, which is in the *)
(* proofs of game/src/movement/proofs.rs; and that followers whom nobody    *)
(* follows are not greeted, which is odd and stays. A trap for all who are  *)
(* in the room moves or ends only one of them here.                         *)
EXTENDS Naturals

CONSTANTS
  People,
  You,                  \* the one who walks
  None,

  \* What the server is built with. The comment gives the right value.
  GreetsAtOnce,         \* FALSE: each is greeted before the next one goes
  GoesOnAnyway,         \* FALSE: whoever sets off a trap still arrives
  FollowsFromAfar,      \* FALSE: a follower goes along from another room
  PaysFirst,            \* FALSE: a refused walk costs points, too
  GreetsWhoIsGone       \* FALSE: a program runs for somebody who has ended

VARIABLES
  at,         \* where everybody is
  leader,     \* whom everybody follows, or None
  step,       \* how far the walk of each has come
  put,        \* where a trap or a program put them after their walk began,
              \* or None
  paid,       \* who has lost movement points
  newest,     \* the one who has come just now, or None
  greets      \* the one for whom a program runs just now, or None

vars == <<at, leader, step, put, paid, newest, greets>>

Places == {
  "here",       \* the room that you leave
  "there",      \* the room behind the exit
  "elsewhere",
  "gone" }      \* not in the game any more

Steps == {
  "waits",      \* has not begun
  "asked",      \* a special procedure and the rules say whether they may go
  "pays",       \* has paid, and a trap may be in the way
  "came",
  "refused",
  "held",       \* a trap or their death ended it after they paid
  "greeted" }

TypeOK ==
  /\ at \in [People -> Places]
  /\ leader \in [People -> People \cup {None}]
  /\ step \in [People -> Steps]
  /\ put \in [People -> Places \cup {None}]
  /\ paid \in SUBSET People
  /\ newest \in People \cup {None}
  /\ greets \in People \cup {None}

\* You are here and follow nobody. The others are anywhere, and may follow you
\* or each other.
Init ==
  /\ at \in {a \in [People -> Places \ {"gone"}] : a[You] = "here"}
  /\ leader \in {l \in [People -> People \cup {None}] :
                   l[You] = None /\ \A p \in People : l[p] # p}
  /\ step = [p \in People |-> "waits"]
  /\ put = [p \in People |-> None]
  /\ paid = {}
  /\ newest = None
  /\ greets = None

OnTheWay(p) == step[p] \in {"asked", "pays"}
Busy == \E p \in People : OnTheWay(p)
Greeting == \E p \in People : step[p] = "greeted"

\* Whoever is gone follows nobody, and nobody follows them.
Without(p) == [q \in People |-> IF q = p \/ leader[q] = p THEN None ELSE leader[q]]

------------------------------------------------------------------------------
\* The special procedures of the room, and of whoever and whatever is in it,
\* have had their say. Where they put somebody, the walk begins.
Ask(p) ==
  /\ ~Busy
  /\ Greeting => GreetsAtOnce
  /\ step[p] = "waits"
  /\ \/ at[p] = "here"
     \/ FollowsFromAfar /\ at[p] = "elsewhere"
  /\ p # You => leader[p] # None /\ step[leader[p]] \in {"came", "greeted"}
  /\ step' = [step EXCEPT ![p] = "asked"]
  /\ put' = [put EXCEPT ![p] = None]
  /\ paid' = IF PaysFirst THEN paid \cup {p} ELSE paid
  /\ newest' = None
  /\ greets' = None
  /\ UNCHANGED <<at, leader>>

\* CheckForMoveTrap comes after they have paid.
Pay(p) ==
  /\ step[p] = "asked"
  /\ step' = [step EXCEPT ![p] = "pays"]
  /\ paid' = paid \cup {p}
  /\ UNCHANGED <<at, leader, put, newest, greets>>

\* Something refuses to let them go, or a trap goes off that puts nobody
\* anywhere.
Stop(p) ==
  /\ OnTheWay(p)
  /\ step' = [step EXCEPT ![p] = IF step[p] = "asked" THEN "refused" ELSE "held"]
  /\ UNCHANGED <<at, leader, put, paid, newest, greets>>

Come(p) ==
  /\ step[p] = "pays"
  /\ at' = [at EXCEPT ![p] = "there"]
  /\ step' = [step EXCEPT ![p] = "came"]
  /\ newest' = p
  /\ UNCHANGED <<leader, put, paid, greets>>

\* The room was deadly. It ends them at once, before any program runs.
Die(p) ==
  /\ newest = p
  /\ at' = [at EXCEPT ![p] = "gone"]
  /\ leader' = Without(p)
  /\ step' = [step EXCEPT ![p] = "held"]
  /\ newest' = None
  /\ UNCHANGED <<put, paid, greets>>

\* The entry_prog of who came, and the greet_progs of who is there.
Greet(p) ==
  /\ ~Busy
  /\ step[p] = "came"
  /\ GreetsWhoIsGone \/ at[p] # "gone"
  /\ step' = [step EXCEPT ![p] = "greeted"]
  /\ newest' = None
  /\ greets' = p
  /\ UNCHANGED <<at, leader, put, paid>>

\* Somebody is moved to another place, or ended.
Put(p, place) ==
  /\ at[p] \notin {"gone", place}
  /\ at' = [at EXCEPT ![p] = place]
  /\ leader' = IF place = "gone" THEN Without(p) ELSE leader
  /\ put' = [put EXCEPT ![p] = place]

\* p sets off a trap, and gets no further. What it does may be for another one.
Trap(p, one, place) ==
  /\ step[p] = "pays"
  /\ Put(one, place)
  /\ step' = IF GoesOnAnyway THEN step ELSE [step EXCEPT ![p] = "held"]
  /\ UNCHANGED <<paid, newest, greets>>

\* A program that greets somebody does something to them, or to another one.
Program(p, place) ==
  /\ greets # None
  /\ Put(p, place)
  /\ greets' = None
  /\ UNCHANGED <<step, paid, newest>>

Next ==
  \E p \in People :
    \/ Ask(p)
    \/ Pay(p)
    \/ Stop(p)
    \/ Come(p)
    \/ Die(p)
    \/ Greet(p)
    \/ \E place \in Places :
         \/ Program(p, place)
         \/ \E one \in People : Trap(p, one, place)

Spec == Init /\ [][Next]_vars

------------------------------------------------------------------------------
\* The rules

\* The program that greets one of them finds all of them there.
AllComeFirst == Greeting => ~Busy

\* The walk takes nobody away from where a trap or a program put them, or back
\* into the game.
WhoIsTakenAwayStaysThere == \A p \in People : put[p] # None => at[p] = put[p]

\* Only those go along who were in the same room.
NobodyFollowsFromAfar ==
  \A p \in People : OnTheWay(p) /\ put[p] = None => at[p] = "here"

\* A walk that is refused costs nothing.
NobodyPaysForNothing == \A p \in People : step[p] = "refused" => p \notin paid

NobodyIsGreetedWhoIsGone == greets # None => at[greets] # "gone"

=============================================================================
