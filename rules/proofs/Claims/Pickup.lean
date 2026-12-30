import Claims.Custody
open Aeneas Aeneas.Std Result
open rules.install.collection (Unfinished)

namespace rules.install.handover

/-! A failed source operation can have changed the public file. Whether
a pickup can keep the handles for one more request is a separate question
from the decision to transfer. The two rechecks have independent answers.
On success they report the exact public names under the same lock as the
retry. The last call flushes the receipt and acquires the handles together.
The list records the last attempt first. -/

inductive Check where
  | clear
  | player
  | source
  | pin
  deriving DecidableEq

abbrev Checks := List Check
abbrev Checked (E H : Type) := Result (core.result.Result (Option H) E × Checks)

def checkAt {E A : Type} (stop which : Check) (err : E) (answer : A) (log : Checks) :
    Result (core.result.Result A E × Checks) :=
  if stop = which then ok (.Err err, which :: log) else ok (.Ok answer, which :: log)

def rechecked {E H : Type} (published released : Bool) (stop : Check) (err : E) (pin : H) :
    Cleanup Checks E H where
  player_is_published := checkAt stop .player err published
  source_is_released := checkAt stop .source err released
  pin_cleanup := checkAt stop .pin err pin

/-- All exits, including the first failed call. No handles are taken on
an absent player, a released source, or a failure to verify either one. -/
def grant {E H : Type} (why : Unfinished E E) (owed published released : Bool)
    (stop : Check) (err : E) (pin : H) : Checked E H :=
  match owed, why with
  | true, .Action _ =>
    if stop = .player then ok (.Err err, [.player])
    else if published then
      if stop = .source then ok (.Err err, [.source, .player])
      else if released then ok (.Ok none, [.source, .player])
      else if stop = .pin then ok (.Err err, [.pin, .source, .player])
      else ok (.Ok (some pin), [.pin, .source, .player])
    else ok (.Ok none, [.player])
  | _, _ => ok (.Ok none, [])

def waitingForCleanup : View := ⟨⟨true, true, .active⟩, .blocked⟩

def stoppedAtSource : Answer :=
  ok (.Err (.Action ()), [.giverStep, .recipientStep, .readGiver, .readDecision])

/-- The Rust operation uses the second failure for any first cause.
It returns the indicated result and error, in order.
Following the translated retry, a grant requires a decision for the receiver
and a failure to complete, never a failure merely to retire the receipt.
Whenever the two reads describe a reachable one-item state, a grant still
excludes ordinary access. An uninterrupted restart admits the new owner.
Two successive refusals of source cleanup give a concrete grant. -/
def OnlyAPendingPickupCanContinue : Prop :=
  (∀ (E H : Type) (first why : Unfinished E E) owed published released stop (err : E) (pin : H),
    retain_pickup (rechecked published released stop err pin) [] ⟨first, why⟩ owed =
      grant why owed published released stop err pin) ∧
  (∀ (H : Type) (pin : Retained H), Retained.handles pin = ok pin) ∧
  (∀ marked saved installed stop first failure calls log v owed cut checks,
    collection.retry (actual marked saved stop) [] installed first = ok (.Err failure, calls) →
    History log v →
    retain_pickup (rechecked v.files.target (!v.files.source) cut () ()) [] ⟨first, failure⟩ owed =
      ok (.Ok (some ()), checks) →
    marked = true ∧ (∀ owner, first ≠ .Receipt owner ()) ∧ failure = .Action () ∧
    owed = true ∧ cut = .clear ∧ checks = [.pin, .source, .player] ∧
    v = waitingForCleanup ∧ v.next (.recover .none false) = ok (atRest true) ∧
    (atRest true).next (.recover .none false) = ok (atRest true)) ∧
  (History [.recover .giverStep false, .recover .giverStep false, .begin .none false]
      waitingForCleanup ∧
    collection.finish (actual true false .giverStep) [] true = stoppedAtSource ∧
    collection.retry (actual true false .giverStep) [] true (.Action ()) = stoppedAtSource ∧
    retain_pickup (rechecked true false .clear () ()) [] ⟨.Action (), .Action ()⟩ true =
      ok (.Ok (some ()), [.pin, .source, .player]))

end rules.install.handover
