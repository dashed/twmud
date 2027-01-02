------------------------------ MODULE Lease ---------------------------------
(* The clock of one admitted game in runner/src/web/lease.rs. The writer
   may be replaced before its response closes, or after a disconnect.
   Sweep represents 30 seconds. Race is a refresh exactly at 60 seconds,
   before the second sweep runs. Ticks are elapsed time since detaching,
   independent of the remaining grace. Repeated closes cannot buy time.
   spec/stream.spock checks command order and turnover at a fixed instant. *)
EXTENDS Naturals
CONSTANT Fault
VARIABLES last, writer, ticks, left, ended
vars == <<last, writer, ticks, left, ended>>
Waiting == writer = 0 /\ ~ended

Init ==
  /\ last = 1 /\ writer = 1
  /\ ticks = 0 /\ left = 0 /\ ended = FALSE

Attach(turn) ==
  IF ended \/ turn <= last THEN UNCHANGED vars ELSE
    /\ last' = turn /\ writer' = turn
    /\ ticks' = 0 /\ left' = 0 /\ UNCHANGED ended

Detach(turn) ==
  IF writer = turn THEN
    /\ writer' = 0 /\ ticks' = 0 /\ left' = 2
    /\ UNCHANGED <<last, ended>>
  ELSE
    /\ left' = IF Fault = "extend" /\ Waiting THEN 2 ELSE left
    /\ UNCHANGED <<last, writer, ticks, ended>>

Sweep ==
  /\ Waiting /\ Fault # "stallGraceSettles"
  /\ ticks' = ticks + 1 /\ left' = left - 1
  /\ ended' = (left = 1)
  /\ UNCHANGED <<last, writer>>

Race(turn) ==
  /\ Waiting /\ ticks = 1 /\ turn > last
  /\ ticks' = 2 /\ left' = 0
  /\ ended' = (Fault # "late")
  /\ writer' = IF ended' THEN 0 ELSE turn
  /\ last' = IF ended' THEN last ELSE turn

Finish ==
  /\ ended' = TRUE /\ writer' = 0 /\ left' = 0
  /\ UNCHANGED <<last, ticks>>

Next ==
  \/ \E turn \in 1..3 : Attach(turn) \/ Detach(turn) \/ Race(turn)
  \/ Sweep \/ Finish

Spec == Init /\ [][Next]_vars /\ WF_vars(Sweep)
TypeOK ==
  /\ last \in 1..3 /\ writer \in {0, last}
  /\ ticks \in 0..2 /\ left \in 0..2 /\ ended \in BOOLEAN
NoExtension == Waiting => ticks + left = 2
DeadlineWins == ticks = 2 => ended
NoWriterAfterEnd == ended => writer = 0
GraceSettles == [](Waiting => <>(ended \/ writer # 0))
=============================================================================
