------------------------------- MODULE Custody ------------------------------
(* One handover under the library lock. The initial player and corpse are   *)
(* interchanged for a pickup. Taking the ring can leave a sword behind.    *)
(* The item names here identify instances, independently of prototype.     *)
(* Only the two relevant names are in this chart.                           *)
(*                                                                         *)
(* rules::install::handover::Pair and rules::install::collection. The       *)
(* corpse protocol decides by publishing the RECIPIENT, with a durable      *)
(* private link to that exact inode. The source link pins the other file.   *)
(* In the withdrawal direction the source can be removed or replaced.       *)
(* The recipient link goes last, including on an aborted operation.         *)
(*                                                                         *)
(* Each public file change has a separate directory flush. Interruption at  *)
(* either side represents an error before or after an effect. A process     *)
(* restart sees the names in the filesystem and must flush again before     *)
(* relying on them. This is not a power-loss model. Image encodings, torn   *)
(* private drafts and attempts to bypass the library lock are outside it.   *)
(* This chart tracks the observed hard links, not device numbers. A new   *)
(* player save during refusal requires unchanged ownership. Actual image   *)
(* validation and distinguishing generations belong to the implementation. *)
(* The per-file protocol is checked separately in install.spock.           *)
CONSTANT Fault

VARIABLES
  kind,       \* "death", "taking" or "empty"
  owed,       \* the published player has a receipt for pending cleanup
  refused,    \* attempt count or a retained one-use capability
  candidate,  \* a later save of the same player, still holding the ring
  changed,    \* whether the public file has a later generation
  mode,       \* serving readers, writing or recovering
  source,     \* the public contents of the old owner
  target,     \* the public contents of the recipient
  ticket,     \* private copy of the exact recipient inode
  taking,     \* alias of the receiving image before publication
  pinned,     \* old source inode retained for the cleanup
  staged,     \* durable source replacement or intent to remove
  leaving,    \* alias of the source replacement or tombstone
  sealed,     \* from here only private links may be removed
  published,  \* the recipient now has that exact inode
  removed,    \* the old claim was removed
  flush,      \* which directory change awaits confirmation
  reported    \* the whole pair was reported settled

vars == <<owed, refused, candidate, changed,
          kind, mode, source, target, ticket, taking, pinned, staged,
                 leaving, sealed, published,
          removed, flush, reported>>

Original == IF kind = "taking" THEN {"ring", "sword"} ELSE {"ring"}
Travel == {"ring"}
Remaining == Original \ Travel
Idle == flush = "none"

Init ==
  /\ kind \in {"death", "taking", "empty"}
  /\ mode = "open"
  /\ source = Original
  /\ target = {}
  /\ ticket = FALSE /\ pinned = FALSE /\ staged = FALSE
  /\ taking = FALSE /\ leaving = FALSE /\ sealed = FALSE
  /\ published = FALSE /\ removed = FALSE
  /\ flush = "none"
  /\ reported = FALSE
  /\ owed = FALSE /\ refused = "none" /\ candidate = "none" /\ changed = FALSE

TypeOK ==
  /\ kind \in {"death", "taking", "empty"}
  /\ mode \in {"open", "writing", "recovery"}
  /\ source \subseteq Original
  /\ target \subseteq Original
  /\ ticket \in BOOLEAN /\ pinned \in BOOLEAN /\ staged \in BOOLEAN
  /\ taking \in BOOLEAN /\ leaving \in BOOLEAN /\ sealed \in BOOLEAN
  /\ owed \in BOOLEAN /\ changed \in BOOLEAN
  /\ refused \in {"none", "once", "twice", "held"}
  /\ candidate \in {"none", "draft", "linked", "installed"}
  /\ published \in BOOLEAN /\ removed \in BOOLEAN /\ reported \in BOOLEAN
  /\ flush \in {"none", "target", "source", "receipt", "pin", "draft",
                "taking", "leaving", "successor", "succeeding"}

Begin ==
  /\ mode = "open" /\ ~published
  /\ mode' = "writing"
  /\ UNCHANGED <<owed, refused, candidate, changed,
                 kind, source, target, ticket, taking, pinned, staged,
                 leaving, sealed, published,
                 removed, flush, reported>>

Prepare ==
  /\ mode = "writing" /\ Idle /\ ~ticket /\ ~published
  /\ ticket' = TRUE /\ flush' = "receipt"
  /\ UNCHANGED <<owed, refused, candidate, changed,
                 kind, mode, source, target, taking, pinned, staged, leaving,
                 sealed, published, removed, reported>>

LinkTarget ==
  /\ mode = "writing" /\ Idle /\ ticket /\ ~taking /\ ~published
  /\ taking' = TRUE /\ flush' = "taking"
  /\ UNCHANGED <<owed, refused, candidate, changed,
                 kind, mode, source, target, ticket, pinned, staged, leaving,
                 sealed, published, removed, reported>>

Pin ==
  /\ mode = "writing" /\ Idle /\ taking /\ ~pinned
  /\ pinned' = TRUE /\ flush' = "pin"
  /\ UNCHANGED <<owed, refused, candidate, changed,
                 kind, mode, source, target, ticket, taking, staged, leaving,
                 sealed, published, removed, reported>>

Stage ==
  /\ mode = "writing" /\ Idle /\ pinned /\ ~staged /\ ~published
  /\ staged' = TRUE /\ flush' = "draft"
  /\ UNCHANGED <<owed, refused, candidate, changed,
                 kind, mode, source, target, ticket, taking, pinned, leaving,
                 sealed, published, removed, reported>>

LinkSource ==
  /\ mode = "writing" /\ Idle /\ staged /\ ~leaving /\ ~published
  /\ leaving' = TRUE /\ flush' = "leaving"
  /\ UNCHANGED <<owed, refused, candidate, changed,
                 kind, mode, source, target, ticket, taking, pinned, staged,
                 sealed, published, removed, reported>>

Publish ==
  /\ mode = "writing" /\ Idle /\ taking /\ leaving /\ ~published
  /\ target' = Travel /\ taking' = FALSE
  /\ published' = TRUE /\ flush' = "target"
  /\ reported' = (Fault = "reported")
  /\ UNCHANGED <<owed, refused, candidate, changed,
                 kind, mode, source, ticket, pinned, staged, leaving, sealed, removed>>

\* A pickup can still owe cleanup, but only after its recipient is
\* installed and the folder is flushed. A death never takes this path.
Owe ==
  /\ kind # "death" /\ published /\ Idle /\ ticket /\ ~sealed /\ ~owed
  /\ owed' = TRUE /\ flush' = "receipt"
  /\ UNCHANGED <<refused, candidate, changed, kind, mode, source, target,
                 ticket, taking, pinned, staged, leaving, sealed, published, removed, reported>>

HasClaim == refused = "held"

Refusal ==
  /\ ~HasClaim
  /\ mode # "open" /\ owed /\ Idle /\ ~removed /\ candidate = "none"
  /\ refused' = IF refused = "none" THEN "once" ELSE "twice"
  /\ UNCHANGED <<owed, candidate, changed, kind, mode, source, target,
                 ticket, taking, pinned, staged, leaving, sealed, published, removed, flush, reported>>

\* A published receipt on disk is not a live permission to replace it.
\* The recording returns Owed after both attempts to remove the source
\* fail. It may now consume that permission once, for a new image from
\* the same holder or for cleanup alone. Neither is another pickup.
Grant ==
  /\ mode = "writing" /\ owed /\ ~removed /\ candidate = "none"
  /\ ((Idle /\ refused = "twice") \/ (Fault = "unsettled" /\ ~Idle))
  /\ refused' = "held"
  /\ UNCHANGED <<owed, candidate, changed, kind, mode, source, target,
                 ticket, taking, pinned, staged, leaving, sealed, published, removed, flush, reported>>

Release ==
  /\ mode = "writing" /\ HasClaim
  /\ refused' = "none"
  /\ UNCHANGED <<owed, candidate, changed, kind, mode, source, target,
                 ticket, taking, pinned, staged, leaving, sealed, published, removed, flush, reported>>

\* Retry one save under the same reservation. A different actor or a
\* change in possession is not this operation. The caller must enforce
\* that precondition. Only the exact later image may replace the witness.
Propose ==
  /\ mode = "writing" /\ owed /\ Idle /\ ~removed /\ candidate = "none"
  /\ HasClaim
  /\ candidate' = "draft" /\ refused' = "none" /\ flush' = "successor"
  /\ UNCHANGED <<owed, changed, kind, mode, source, target, ticket, taking,
                 pinned, staged, leaving, sealed, published, removed, reported>>

LinkNext ==
  /\ mode = "writing" /\ Idle /\ candidate = "draft"
  /\ candidate' = "linked" /\ flush' = "succeeding"
  /\ UNCHANGED <<owed, refused, changed, kind, mode, source, target, ticket,
                 taking, pinned, staged, leaving, sealed, published, removed, reported>>

Replace ==
  /\ mode = "writing" /\ Idle /\ candidate = "linked"
  /\ candidate' = "installed" /\ changed' = TRUE /\ flush' = "target"
  /\ UNCHANGED <<owed, refused, kind, mode, source, target, ticket, taking,
                 pinned, staged, leaving, sealed, published, removed, reported>>

Adopt ==
  /\ Idle /\ candidate = "installed"
  /\ candidate' = "none" /\ flush' = "receipt"
  /\ UNCHANGED <<owed, refused, changed, kind, mode, source, target, ticket,
                 taking, pinned, staged, leaving, sealed, published, removed, reported>>

DropNext ==
  /\ mode = "recovery" /\ Idle /\ candidate = "linked"
  /\ candidate' = "draft" /\ flush' = "succeeding"
  /\ UNCHANGED <<owed, refused, changed, kind, mode, source, target, ticket,
                 taking, pinned, staged, leaving, sealed, published, removed, reported>>

DiscardNext ==
  /\ mode = "recovery" /\ Idle /\ candidate = "draft"
  /\ candidate' = "none" /\ flush' = "successor"
  /\ UNCHANGED <<owed, refused, changed, kind, mode, source, target, ticket,
                 taking, pinned, staged, leaving, sealed, published, removed, reported>>

\* Whether live or after a restart it is the public name of the exact
\* recipient inode that authorizes finishing. Merely staging it never does.
Clean ==
  /\ ~(Fault = "stallEventuallyOpen" /\ mode = "recovery")
  /\ ~HasClaim
  /\ mode # "open" /\ Idle /\ ticket /\ pinned /\ leaving /\ ~removed
  /\ ((published /\ (kind = "death" \/ owed)) \/ Fault = "early")
  /\ (candidate = "none" \/ Fault = "stale")
  /\ source' = IF Fault = "wrong" /\ kind = "taking" THEN {"ring"} ELSE Remaining
  /\ leaving' = (kind = "empty")
  /\ removed' = TRUE /\ flush' = "source"
  /\ UNCHANGED <<owed, refused, candidate, changed,
                 kind, mode, target, ticket, taking, pinned, staged, sealed,
                 published, reported>>

Settled == (published /\ removed) \/ (~published /\ mode = "recovery")

\* Only a published transfer ever renames its receipt. A restart can
\* check the new public files even after the old private links have gone.
Seal ==
  /\ Idle /\ ticket /\ ~sealed /\ Settled
  /\ (published \/ Fault = "seal")
  /\ sealed' = TRUE /\ owed' = FALSE /\ flush' = "receipt"
  /\ UNCHANGED <<refused, candidate, changed,
                 kind, mode, source, target, ticket, taking, pinned, staged,
                 leaving, published, removed, reported>>

\* While undoing a preparation, keep the old owner's public image
\* and the active receipt throughout. At no point can this be read
\* as confirmation that a new public image was installed.
Cancelling == mode = "recovery" /\ ~published /\ ticket /\ ~sealed
Clearing == sealed \/ Cancelling

Unpin ==
  /\ Idle /\ Clearing /\ pinned
  /\ pinned' = FALSE /\ flush' = "pin"
  /\ UNCHANGED <<owed, refused, candidate, changed,
                 kind, mode, source, target, ticket, taking, staged,
                 leaving, sealed, published, removed, reported>>

DropSource ==
  /\ Idle /\ Clearing /\ ~pinned /\ leaving
  /\ leaving' = FALSE /\ flush' = "leaving"
  /\ UNCHANGED <<owed, refused, candidate, changed,
                 kind, mode, source, target, ticket, taking, pinned, staged,
                 sealed, published, removed, reported>>

Discard ==
  /\ Idle /\ Clearing /\ ~pinned /\ ~leaving /\ staged
  /\ staged' = FALSE /\ flush' = "draft"
  /\ UNCHANGED <<owed, refused, candidate, changed,
                 kind, mode, source, target, ticket, taking, pinned,
                 leaving, sealed, published, removed, reported>>

DropTarget ==
  /\ Idle /\ Clearing /\ ~pinned /\ ~staged /\ taking
  /\ taking' = FALSE /\ flush' = "taking"
  /\ UNCHANGED <<owed, refused, candidate, changed,
                 kind, mode, source, target, ticket, pinned, staged, leaving,
                 sealed, published, removed, reported>>

Abandon ==
  /\ Idle /\ Cancelling /\ ~pinned /\ ~staged /\ ~taking /\ ~leaving
  /\ ticket' = FALSE /\ flush' = "receipt"
  /\ UNCHANGED <<owed, refused, candidate, changed,
                 kind, mode, source, target, taking, pinned, staged,
                 leaving, sealed, published, removed, reported>>

Retire ==
  /\ Idle /\ ticket
  /\ ((sealed /\ ~pinned /\ ~staged /\ ~taking) \/ (Fault = "retire" /\ published))
  /\ ticket' = FALSE /\ sealed' = FALSE /\ flush' = "receipt"
  /\ UNCHANGED <<owed, refused, candidate, changed,
                 kind, mode, source, target, taking, pinned, staged,
                 leaving, published, removed, reported>>

Confirm ==
  /\ ~Idle
  /\ flush' = "none"
  /\ UNCHANGED <<owed, refused, candidate, changed,
                 kind, mode, source, target, ticket, taking, pinned, staged,
                 leaving, sealed, published,
                 removed, reported>>

\* A process cut, a refused operation or an ambiguous return. In recovery
\* the same event can happen again. It cannot grant access to either image.
Interrupt ==
  /\ mode' = "recovery" /\ refused' = "none"
  /\ UNCHANGED <<owed, candidate, changed,
                 kind, source, target, ticket, taking, pinned, staged,
                 leaving, sealed, published,
                 removed, flush, reported>>

Finish ==
  /\ mode # "open" /\ Idle
  /\ ((~ticket /\ Settled)
      \/ (Fault = "open" /\ mode = "recovery" /\ published /\ ~removed))
  /\ mode' = "open"
  /\ reported' = (reported \/ (mode = "writing" /\ published))
  /\ UNCHANGED <<owed, refused, candidate, changed,
                 kind, source, target, ticket, taking, pinned, staged,
                 leaving, sealed, published, removed, flush>>

Next ==
  Begin \/ Prepare \/ LinkTarget \/ Pin \/ Stage \/ LinkSource \/ Publish \/ Confirm \/
  Owe \/ Refusal \/ Grant \/ Release \/ Propose \/ LinkNext \/ Replace \/ Adopt \/ DropNext \/ DiscardNext \/
  Clean \/ Seal \/ Unpin \/ DropSource \/ Discard \/ DropTarget \/ Abandon \/ Retire \/
  Interrupt \/ Finish

\* Safety does not depend on progress. For progress we eventually let an
\* enabled recovery operation finish. New transfers cannot run in recovery.
Repair ==
  /\ mode = "recovery"
  /\ (Confirm \/ Owe \/ Adopt \/ DropNext \/ DiscardNext \/
      Clean \/ Seal \/ Unpin \/ DropSource \/ Discard \/ DropTarget \/ Abandon \/ Retire \/ Finish)
Spec == Init /\ [][Next]_vars /\ WF_vars(Repair)
EventuallyOpen == [](mode = "recovery" => <>(mode = "open"))

SealFollowsBoth == sealed => published /\ removed
EveryItemPresent == source \cup target = Original
DecisionRetained == source \cap target # {} => ticket
CleanupAuthorized == removed => published
SuccessorSettled == removed => candidate = "none"
LiveClaim ==
  HasClaim => (mode = "writing" /\ kind # "death" /\ Idle /\ owed /\ published
                /\ ticket /\ staged /\ pinned /\ leaving /\ ~removed /\ candidate = "none")
OneReservation == (candidate # "none" => owed) /\ (owed => ticket /\ published /\ ~sealed)
RightSource == source = (IF removed THEN Remaining ELSE Original)
RightTarget == target = (IF published THEN Travel ELSE {})
OneOwnerAtAdmission ==
  mode = "open" => (~owed /\ candidate = "none" /\ ~ticket /\ ~pinned /\ ~staged /\ ~taking /\ ~leaving /\ ~sealed /\ Idle /\
                    published = removed /\ source \cap target = {})
SuccessMeansInstalled == reported => (published /\ removed /\ ~ticket /\ Idle)
=============================================================================
