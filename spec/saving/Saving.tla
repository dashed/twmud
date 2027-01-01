------------------------------- MODULE Saving ------------------------------
(* One delayed ordinary ToWrite on a synthetic, settled pair of player     *)
(* files. Each label names a complete byte image, including the absence    *)
(* of a corpse. The snapshots before and after each call, and after each  *)
(* locked reopen, must match. Neither an unconfirmed swap nor an ongoing  *)
(* corpse transfer is a refusal here. See install.spock and Custody.tla.   *)
(*                                                                       *)
(* The finite choice is an observed intervening event. A body can change  *)
(* shape without changing the owner. Reordering siblings, making a second *)
(* proposal and another player's publication leave authority intact. A    *)
(* second publication by this player invalidates even the same inventory. *)
(* Same names an intervening publication of exactly the delayed image.    *)
(* An uncertain write retires earlier drafts whether or not its bytes are *)
(* visible. These cases are the two post-swap observations, no journal.   *)
(* The production recording must check that the event actually occurred.  *)
CONSTANT Fault
VARIABLES phase, event, draft, result, failed, ann, ben, corpse

vars == <<phase, event, draft, result, failed, ann, ben, corpse>>
images == <<ann, ben, corpse>>
Valid == {"none", "unrelated", "order", "proposal", "shape"}
Changes == {"transfer", "newer", "partial", "holder", "changed",
            "world", "player", "substitute", "added", "same", "offline",
            "renamed", "deleted", "uncertain", "interrupted"}
Pending == phase \in {"ready", "refused"}
Current == draft = "fresh" \/ event \in Valid

Init ==
  /\ phase = "start" /\ event = "none" /\ draft = "old"
  /\ result = "none" /\ failed = FALSE
  /\ ann = "base" /\ ben = "base" /\ corpse = "base"

Prepare ==
  /\ phase = "start"
  /\ phase' = "ready"
  /\ UNCHANGED <<event, draft, result, failed, ann, ben, corpse>>

\* Transfer stands for both newer ordinary images, read back before Offer.
\* It says nothing about ending play between those two installations.
Intervene ==
  /\ Pending /\ draft = "old" /\ event = "none"
  /\ event' \in (Valid \cup Changes) \ {"none"}
  /\ phase' = "ready" /\ result' = "none"
  /\ ann' = IF event' \in {"transfer", "newer", "interrupted"} THEN "newer"
            ELSE IF event' \in {"renamed", "deleted"} THEN "absent"
            ELSE IF event' = "same" THEN "old" ELSE ann
  /\ ben' = IF event' \in {"transfer", "unrelated"} THEN "newer" ELSE ben
  /\ UNCHANGED <<draft, failed, corpse>>

\* Refusal is a prepublication I/O failure. The returned save can be
\* retried. The same live checks apply after any number of refusals.
Refuse ==
  /\ Pending /\ Current
  /\ phase' = "refused" /\ result' = "refused" /\ failed' = TRUE
  /\ UNCHANGED <<event, draft, ann, ben, corpse>>

Refresh ==
  /\ (Pending \/ (phase = "decided" /\ result = "stale"))
  /\ draft = "old" /\ event \notin {"renamed", "deleted", "uncertain", "interrupted"}
  /\ draft' = "fresh" /\ phase' = "ready" /\ result' = "none"
  /\ UNCHANGED <<event, failed, ann, ben, corpse>>

Allowed ==
  \/ (Current /\ ~(Fault = "global" /\ event = "unrelated"))
  \/ (Fault = "old" /\ event = "transfer")
  \/ (Fault = "same" /\ event = "newer")
  \/ (Fault = "part" /\ event = "partial")
  \/ (Fault = "retry" /\ failed)
  \/ (Fault = "bytes" /\ event = "same")
  \/ (Fault = "unknown" /\ event = "uncertain")

Offer ==
  /\ ~(Fault = "stallFreshCanFinish" /\ draft = "fresh")
  /\ Pending
  /\ phase' = "decided"
  /\ result' = IF Allowed THEN "saved" ELSE "stale"
  /\ ann' = IF Allowed THEN draft ELSE ann
  /\ corpse' = IF Fault = "erase" /\ ~Allowed THEN "changed" ELSE corpse
  /\ UNCHANGED <<event, draft, failed, ben>>

Reopen ==
  /\ phase = "decided"
  /\ phase' = "open"
  /\ UNCHANGED <<event, draft, result, failed, ann, ben, corpse>>

Again ==
  /\ Fault # "stallEventuallyChecked"
  /\ phase = "open"
  /\ phase' = "checked"
  /\ ann' = IF Fault = "undo" /\ result = "saved" THEN "base" ELSE ann
  /\ UNCHANGED <<event, draft, result, failed, ben, corpse>>

Next == Prepare \/ Intervene \/ Refuse \/ Offer \/ Refresh \/ Reopen \/ Again
\* The caller eventually makes a real attempt with a working store and
\* eventually performs both reads. No fairness is required for safety.
Spec == Init /\ [][Next]_vars /\ WF_vars(Prepare) /\ WF_vars(Offer)
             /\ WF_vars(Reopen) /\ WF_vars(Again)
EventuallyChecked == <>(phase = "checked")
FreshCanFinish == [](draft = "fresh" => <>(result = "saved"))

TypeOK ==
  /\ phase \in {"start", "ready", "refused", "decided", "open", "checked"}
  /\ event \in Valid \cup Changes /\ draft \in {"old", "fresh"}
  /\ failed \in BOOLEAN /\ result \in {"none", "saved", "stale", "refused"}
  /\ ann \in {"base", "old", "newer", "fresh", "absent"}
  /\ ben \in {"base", "newer"} /\ corpse \in {"base", "changed"}

CurrentOnly == result = "saved" => Current
CurrentPermitted == result = "stale" => ~Current
OneOwner == event = "transfer" => ~(ann = "old" /\ ben = "newer")
Recipient == IF event \in {"transfer", "unrelated"} THEN "newer" ELSE "base"
Before == IF event \in {"transfer", "newer", "interrupted"} THEN "newer"
          ELSE IF event \in {"renamed", "deleted"} THEN "absent"
          ELSE IF event = "same" THEN "old" ELSE "base"
KeptOnFailure == result # "saved" => images = <<Before, Recipient, "base">>
KeptOnSuccess == result = "saved" => images = <<draft, Recipient, "base">>
=============================================================================
