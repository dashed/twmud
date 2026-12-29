import Claims.Handover
open Aeneas Aeneas.Std Result
open rules.install.collection (Owner)

namespace rules.install.handover

/-! One persisted item moving between one player save and the last corpse.
The Rust calls are those of Pair in the corpse protocol. The surrounding
file implementation, lock, checks of the exact old and new inode and directory
flushes are modelled here. Only the two images under this decision can change.
A successful read reflects the corresponding public name. An uncertain read
is a failure. A refused write may have had its effect before reporting failure.

An operation can stop before or after *each* call. A restart loses the answer,
not the files. A clean restart can read settled files even when the last
retirement reported failure. No claim is made about losing power, serialization,
or a writer that does not take the lock. -/

inductive Ticket where
  | absent
  | active
  | sealed
  deriving DecidableEq, BEq

structure Images where
  source : Bool
  target : Bool
  ticket : Ticket

inductive Access where
  | blocked
  | oldOwner
  | newOwner

structure View where
  files : Images
  access : Access

/-- At every boundary there is at least one copy, and only an active
decision permits two. Only a published transfer can be sealed. The source
change precedes the seal. A cancelled attempt keeps its active receipt. -/
def Images.safe (d : Images) : Bool :=
  (d.source || d.target) && (!(d.source && d.target) || d.ticket == .active) &&
  (!(d.ticket == .sealed) || d.target)

def View.safe (v : View) : Bool :=
  v.files.safe && match v.access with
  | .blocked => true
  | .oldOwner => v.files.ticket == .absent && v.files.source && !v.files.target
  | .newOwner => v.files.ticket == .absent && v.files.target && !v.files.source

def atRest (moved : Bool) : View :=
  ⟨⟨!moved, moved, .absent⟩, if moved then .newOwner else .oldOwner⟩

/-- The receiving inode is the decision, also when the directory operation
returns an error. Each other mutating call has just its own effect. -/
def Images.change (d : Images) : Call → Images
  | .prepare => { d with ticket := .active }
  | .decide => { d with target := true }
  | .giverStep => { d with source := false }
  | .clearOther => if d.target then { d with ticket := .sealed } else d
  | .clearDecision => { d with ticket := .absent }
  | _ => d

/-- Calls are listed latest first. A failed operation may have taken effect.
The active-to-sealed step can also be interrupted before cleaning private
links. From the seal onward only private cleanup is retried. -/
def Images.applyCalls (d : Images) : Calls → Images
  | [] => d
  | c :: earlier => (d.applyCalls earlier).change c

def effectOnError (d : Images) (late : Bool) (log : Calls) : View :=
  ⟨d.applyCalls (if late then log else log.tail), .blocked⟩

/-- Keep the translated outer result intact. An error in the Rust protocol
is an observable outcome, whereas divergence would supply no such result. -/
noncomputable def Images.publish (d : Images) (stop : Call) (late : Bool) : Result View := do
  let (r, log) ← collection.publish (actual false false stop) []
  match r with
  | .Ok _ => ok ⟨d.applyCalls log, .blocked⟩
  | .Err _ => ok (effectOnError d late log)

noncomputable def Images.answer (d : Images) (late : Bool) (a : Answer) : Result View := do
  let (r, log) ← a
  match r with
  | .Ok .Transferred => ok ⟨d.applyCalls log, .newOwner⟩
  | .Ok .Previous => ok ⟨d.applyCalls log, .oldOwner⟩
  | .Err _ => ok (effectOnError d late log)

/-- After a process cut, the launcher first checks for a receipt. Without
one the observer reads the two public names. With an active receipt the
recovery code asks whether the exact receiving image was installed. A seal
is an instruction to retry retirement with the known owner. -/
noncomputable def Images.restore (d : Images) (stop : Call) (late : Bool) : Result View :=
  if stop = .readDecision ∧ d.ticket ≠ .active then
    ok ⟨d, .blocked⟩
  else if d.ticket = .absent then
    ok ⟨d, if d.target then .newOwner else .oldOwner⟩
  else if d.ticket = .sealed then
    d.answer late (collection.retry (actual d.target (!d.source) stop) [] false
      (.Receipt (if d.target then .Transferred else .Previous) ()))
  else
    d.answer late (collection.finish (actual d.target (!d.source) stop) [] false)

inductive Request where
  | begin (stop : Call) (late : Bool)
  | interrupt
  | recover (stop : Call) (late : Bool)

/-- Admission is closed before attempting a transfer. In particular a
different save cannot reuse the same receipt during recovery. -/
noncomputable def View.next (v : View) : Request → Result View
  | .begin stop late =>
    match v.access with
    | .oldOwner => v.files.publish stop late
    | _ => ok v
  | .interrupt => ok ⟨v.files, .blocked⟩
  | .recover stop late => v.files.restore stop late

inductive History : List Request → View → Prop where
  | first : History [] (atRest false)
  | later {previous v call w} : History previous v → v.next call = ok w →
      History (call :: previous) w

/-- At each prefix of any length there is an answer for every next operation,
ownership cannot revert, and any admitted file pair has exactly one owner.
One uninterrupted recovery then suffices, and running recovery again leaves
precisely the same images and access. -/
def EveryAttemptKeepsTheOwner : Prop :=
  ∀ log v, History log v →
    v.safe = true ∧
    (∀ call, ∃ w, v.next call = ok w ∧ w.safe = true ∧
      (v.files.target = true → w.files.target = true)) ∧
    v.next (.recover .none false) = ok (atRest v.files.target) ∧
    (atRest v.files.target).next (.recover .none false) = ok (atRest v.files.target)

end rules.install.handover
