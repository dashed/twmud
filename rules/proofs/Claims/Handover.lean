import Rules.Funs
open Aeneas Aeneas.Std Result
open rules.install.collection (Owner Unfinished)

/-! The decision and two installations, as the translated Rust calls them.

One round starts at publication, completion, or retry. A caller can use the state left by
any prefix of these calls, including a failed one. The two questions to the disk can
give either answer. Each operation can fail, including a read during recovery and either
retirement. What a failed operation changed on disk is deliberately not inferred from its
answer. A later round makes its own observations.

The order tested here is on operations, not wall time. The list records the last call
first. A recipient can be the corpse or the next player. Its operation can
verify an already published transfer. The giver then loses the transferred items,
possibly leaving an empty file to retire. -/

namespace rules.install.handover

inductive Call where
  | none
  | prepare
  | decide
  | readDecision
  | readGiver
  | recipientStep
  | giverStep
  | clearOther
  | clearDecision
  deriving DecidableEq

abbrev Calls := List Call
abbrev Trouble := Unfinished Unit Unit
abbrev Answer := Result (core.result.Result Owner Trouble × Calls)

/-- Log the attempt, even if the answer is an error. -/
def attempt {A : Type} (stop which : Call) (answer : A) (log : Calls) :
    Result (core.result.Result A Unit × Calls) :=
  if stop = which then ok (.Err (), which :: log) else ok (.Ok answer, which :: log)

def observed (marked saved : Bool) (stop : Call) : Files Calls Unit where
  stage := attempt stop .prepare ()
  commit := attempt stop .decide ()
  committed := attempt stop .readDecision marked
  giver_saved := attempt stop .readGiver saved
  recipient := attempt stop .recipientStep ()
  giver := attempt stop .giverStep ()
  forget_recipient := attempt stop .clearOther ()
  forget_decision := attempt stop .clearDecision ()

def actual (marked saved : Bool) (stop : Call) :=
  Pair.Insts.RulesInstallCollectionTransfer (observed marked saved stop)

/-- Retirement retains the owner even when the last marker is already gone. -/
def retire (stop : Call) (owner : Owner) (log : Calls) : Answer :=
  if stop = .clearOther then
    ok (.Err (.Receipt owner ()), .clearOther :: log)
  else if stop = .clearDecision then
    ok (.Err (.Receipt owner ()), .clearDecision :: .clearOther :: log)
  else
    ok (.Ok owner, .clearDecision :: .clearOther :: log)

/-- The only permitted exchanges. In particular there is no publication after a failed
read, no second installation if the giver has already been updated, and no cleanup on a failed write. -/
def settle (marked saved installed : Bool) (stop : Call) : Answer :=
  if stop = .readDecision then ok (.Err (.Checking ()), [.readDecision])
  else if marked then
    if stop = .readGiver then ok (.Err (.Action ()), [.readGiver, .readDecision])
    else if saved then retire stop .Transferred [.readGiver, .readDecision]
    else if stop = .recipientStep then ok (.Err (.Action ()), [.recipientStep, .readGiver, .readDecision])
    else if stop = .giverStep then ok (.Err (.Action ()), [.giverStep, .recipientStep, .readGiver, .readDecision])
    else retire stop .Transferred [.giverStep, .recipientStep, .readGiver, .readDecision]
  else if installed then ok (.Err .MissingReceipt, [.readDecision])
  else retire stop .Previous [.readDecision]

/-- Every round of the pair protocol follows the call order of the model, with the
same result and the same error at the first refusal. A retry of unfinished cleanup
never reinterprets the absence of the decision as evidence for the old owner. -/
def ThePairKeepsItsDecision : Prop :=
  (∀ stop, collection.publish (actual false false stop) [] =
    match stop with
    | .prepare => ok (.Err (), [.prepare])
    | .decide => ok (.Err (), [.decide, .prepare])
    | _ => ok (.Ok (), [.decide, .prepare])) ∧
  (∀ marked saved installed stop,
    collection.finish (actual marked saved stop) [] installed = settle marked saved installed stop) ∧
  (∀ marked saved installed stop why,
    collection.retry (actual marked saved stop) [] installed why =
      match why with
      | .Receipt owner _ => retire stop owner []
      | _ => settle marked saved installed stop)

end rules.install.handover
