import Claims.Handover
open Aeneas Aeneas.Std Result
open rules.install.collection (Owner Unfinished)

/-! `spec/kept.spock` in Lean, and the L6 step-by-step refinement connecting translated
`rules::install::collection::{publish, finish, retry}` (via `rules::install::handover::Pair`)
to the transfer stages of `spec/kept.spock`. -/

namespace model.kept

/-- Transfer stages of `spec/kept.spock` (`Stage`). -/
inductive Stage where
  | Ready
  | Prepared
  | Published
  | Both
  | Retiring
  deriving DecidableEq

/-- State of one transfer round: the `spec/kept.spock` stage plus whether the recipient image has
been confirmed before modifying the giver (`!RemovesFirst`). -/
structure State where
  stage : Stage
  recipient_verified : Bool
  owner : Option Owner
  deriving DecidableEq

end model.kept

namespace rules.install.handover
open model.kept (Stage State)

/-- Each disk operation in a handover round executes a legal transition of `spec/kept.spock`.
In particular, `giverStep` is only permitted from `.Published` after `recipientStep` has succeeded
(excluding `RemovesFirst`), and `clearDecision` is only permitted from `.Retiring` after
`clearOther` (excluding `ForgetTooSoon`). -/
inductive Step : State → Call → State → Prop
  | prepare :
      Step { stage := .Ready, recipient_verified := false, owner := none }
        .prepare { stage := .Prepared, recipient_verified := false, owner := none }
  | decide :
      Step { stage := .Prepared, recipient_verified := false, owner := none }
        .decide { stage := .Published, recipient_verified := false, owner := some .Transferred }
  | readDecision (s : State) :
      Step s .readDecision s
  | readGiver_published :
      Step { stage := .Published, recipient_verified := false, owner := some .Transferred }
        .readGiver { stage := .Published, recipient_verified := false, owner := some .Transferred }
  | readGiver_both :
      Step { stage := .Both, recipient_verified := true, owner := some .Transferred }
        .readGiver { stage := .Both, recipient_verified := true, owner := some .Transferred }
  | recipientStep :
      Step { stage := .Published, recipient_verified := false, owner := some .Transferred }
        .recipientStep { stage := .Published, recipient_verified := true, owner := some .Transferred }
  | giverStep :
      Step { stage := .Published, recipient_verified := true, owner := some .Transferred }
        .giverStep { stage := .Both, recipient_verified := true, owner := some .Transferred }
  | clearOther_both (o : Owner) :
      Step { stage := .Both, recipient_verified := true, owner := some o }
        .clearOther { stage := .Retiring, recipient_verified := true, owner := some o }
  | clearOther_prepared :
      Step { stage := .Prepared, recipient_verified := false, owner := some .Previous }
        .clearOther { stage := .Retiring, recipient_verified := false, owner := some .Previous }
  | clearOther_retiring (v : Bool) (o : Owner) :
      Step { stage := .Retiring, recipient_verified := v, owner := some o }
        .clearOther { stage := .Retiring, recipient_verified := v, owner := some o }
  | clearDecision (v : Bool) (o : Owner) :
      Step { stage := .Retiring, recipient_verified := v, owner := some o }
        .clearDecision { stage := .Ready, recipient_verified := false, owner := some o }

/-- Execute a chronological trace of disk calls (the last call may fail at `stop` without
advancing the durable state, while every prior call must succeed and step `model.kept.State`). -/
inductive Trace (stop : Call) : State → Calls → State → Prop
  | nil (s : State) : Trace stop s [] s
  | failed {s s' : State} {c : Call} :
      c = stop → Step s c s' → Trace stop s [c] s
  | ok {s s1 s2 : State} {c : Call} {rest : Calls} :
      c ≠ stop → Step s c s1 → Trace stop s1 rest s2 → Trace stop s (c :: rest) s2

/-- Starting model state corresponding to the observed on-disk flags `(marked, saved)`. -/
def startFinish (marked saved : Bool) : State :=
  if marked then
    if saved then { stage := .Both, recipient_verified := true, owner := some .Transferred }
    else { stage := .Published, recipient_verified := false, owner := some .Transferred }
  else
    { stage := .Prepared, recipient_verified := false, owner := some .Previous }

/-- Starting model state for a retry after `why`. -/
def startRetry (marked saved : Bool) : Trouble → State
  | .Receipt owner _ => { stage := .Retiring, recipient_verified := true, owner := some owner }
  | _ => startFinish marked saved

/-- L6 refinement: every round of translated `publish`, `finish`, and `retry` executes a
step-by-step `spec/kept.spock` trace; returning `Ok owner` always ends at `.Ready` with that exact
`owner`, and `publish` returning `Ok ()` always ends at `.Published`. -/
def EachStepIsOneOfTheModel : Prop :=
  (∀ stop, ∃ res log s',
    collection.publish (actual false false stop) [] = ok (res, log) ∧
    Trace stop { stage := .Ready, recipient_verified := false, owner := none } log.reverse s' ∧
    (res = .Ok () → s'.stage = .Published)) ∧
  (∀ marked saved installed stop, ∃ res log s',
    collection.finish (actual marked saved stop) [] installed = ok (res, log) ∧
    Trace stop (startFinish marked saved) log.reverse s' ∧
    (∀ owner, res = .Ok owner → s'.stage = .Ready ∧ s'.owner = some owner)) ∧
  (∀ marked saved installed stop why, ∃ res log s',
    collection.retry (actual marked saved stop) [] installed why = ok (res, log) ∧
    Trace stop (startRetry marked saved why) log.reverse s' ∧
    (∀ owner, res = .Ok owner → s'.stage = .Ready ∧ s'.owner = some owner))

end rules.install.handover
