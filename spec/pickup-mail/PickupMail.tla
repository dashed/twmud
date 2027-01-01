--------------------------- MODULE PickupMail ------------------------------
(* Composition only. Custody proves the corpse side for one transfer.
   Here "source" is whether the ring is still attributed to the old
   corpse. Any other contents must survive as in Custody. The same
   player image also contains the parcel. The mailbox has one pin.
   An interruption stops the process. A repair can repeat a directory
   flush. New writers, replacements by outsiders and power loss that
   violates the flush contract are outside this chart. *)
CONSTANT Fault
VARIABLES mode, marker, pin, player, source, mail, dirty, answered
vars == <<mode, marker, pin, player, source, mail, dirty, answered>>
Init ==
  /\ mode = "writing" /\ marker = "none"
  /\ pin = FALSE /\ player = FALSE /\ source = TRUE /\ mail = TRUE
  /\ dirty = FALSE /\ answered = FALSE
TypeOK ==
  /\ mode \in {"writing", "recovery", "open"}
  /\ marker \in {"none","pickup","done","receiving"}
  /\ pin \in BOOLEAN /\ player \in BOOLEAN /\ source \in BOOLEAN
  /\ mail \in BOOLEAN /\ dirty \in BOOLEAN /\ answered \in BOOLEAN

Active == mode # "open" /\ ~dirty
Mark(next) ==
  /\ marker' = next /\ dirty' = TRUE
  /\ UNCHANGED <<mode, pin, player, source, mail, answered>>
Prepare ==
  /\ Active /\ mode = "writing" /\ marker = "none" /\ ~player
  /\ Mark("pickup")
Pin ==
  /\ Active /\ mode = "writing" /\ marker = "pickup" /\ ~pin
  /\ pin' = TRUE /\ dirty' = TRUE
  /\ UNCHANGED <<mode, marker, player, source, mail, answered>>
Publish ==
  /\ Active /\ mode = "writing" /\ marker = "pickup" /\ ~player
  /\ (pin \/ Fault = "unbound")
  /\ player' = TRUE /\ dirty' = TRUE
  /\ UNCHANGED <<mode, marker, pin, source, mail, answered>>
Source ==
  /\ Active /\ marker = "pickup" /\ player /\ source
  /\ source' = FALSE /\ dirty' = TRUE
  /\ UNCHANGED <<mode, marker, pin, player, mail, answered>>
Seal ==
  /\ Active /\ marker = "pickup" /\ player
  /\ (~source \/ Fault = "early")
  /\ Mark("done")
Handoff ==
  /\ Active /\ marker = "done"
  /\ Mark(IF Fault = "gap" THEN "none" ELSE "receiving")
Collect ==
  /\ ~(Fault = "stallEventuallyOpen" /\ mode = "recovery")
  /\ Active /\ marker = "receiving" /\ mail /\ pin
  /\ mail' = FALSE /\ dirty' = TRUE
  /\ UNCHANGED <<mode, marker, pin, player, source, answered>>
Unpin ==
  /\ Active /\ pin
  /\ ((mode = "recovery" /\ ~player) \/ ~mail \/ Fault = "unpin")
  /\ pin' = FALSE /\ dirty' = TRUE
  /\ UNCHANGED <<mode, marker, player, source, mail, answered>>
Retire ==
  /\ Active /\ ~pin
  /\ ((mode = "recovery" /\ marker = "pickup" /\ ~player)
      \/ (marker = "receiving" /\ ~mail))
  /\ Mark("none")
Confirm ==
  /\ dirty /\ dirty' = FALSE
  /\ UNCHANGED <<mode, marker, pin, player, source, mail, answered>>
Interrupt ==
  /\ mode = "writing" /\ mode' = "recovery"
  /\ UNCHANGED <<marker, pin, player, source, mail, dirty, answered>>
Admit ==
  /\ Active /\ (marker = "none" \/ (Fault = "release" /\ player))
  /\ (player \/ mode = "recovery")
  /\ mode' = "open" /\ answered' = (player /\ mode = "writing")
  /\ UNCHANGED <<marker, pin, player, source, mail, dirty>>
Finish == Confirm \/ Source \/ Seal \/ Handoff \/ Collect \/ Unpin \/ Retire \/ Admit
Next == Prepare \/ Pin \/ Publish \/ Finish \/ Interrupt
Repair == mode = "recovery" /\ Finish
Spec == Init /\ [][Next]_vars /\ WF_vars(Repair)
EventuallyOpen == [](mode = "recovery" => <>(mode = "open"))
NeverLost == (player \/ source) /\ (player \/ mail)
PinUntilCollected == (player /\ mail) => pin
NoMarkerGap == (player /\ (source \/ mail)) => marker # "none"
SourceFirst == (marker = "done" \/ marker = "receiving") => (player /\ ~source)
Ready == marker = "none" /\ ~dirty /\ ~pin /\ (source = mail) /\ (source # player)
ExactlyOneAtAdmission == mode = "open" => Ready
Acknowledged == answered => (Ready /\ player)
=============================================================================
