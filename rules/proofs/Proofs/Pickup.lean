import Claims.Pickup
import Proofs.Custody
open Aeneas Aeneas.Std Result
open rules.install.collection (Unfinished)

namespace rules.install.handover

-- Reduce the Rust checks only. The previous decision is proved separately
-- by the translation of Pair, and the two public names are checked afresh.
private theorem reads (E H : Type) (first why : Unfinished E E) (owed published released : Bool)
    (stop : Check) (err : E) (pin : H) :
    retain_pickup (rechecked published released stop err pin) [] ⟨first, why⟩ owed =
      grant why owed published released stop err pin := by
  cases why with
  | Action _ =>
    cases owed <;> cases published <;> cases released <;> cases stop <;>
      simp only [retain_pickup, grant, rechecked, checkAt] <;> follow_pair
  | _ =>
    cases owed <;> simp only [retain_pickup, grant, rechecked, checkAt] <;> follow_pair

private theorem authorized {failure : Trouble} {owed published released cut checks}
    (h : grant failure owed published released cut () () = ok (.Ok (some ()), checks)) :
    failure = .Action () ∧ owed = true ∧ published = true ∧ released = false ∧
    cut = .clear ∧ checks = [.pin, .source, .player] := by
  cases failure with
  | Action e =>
    cases e
    cases owed <;> cases published <;> cases released <;> cases cut <;> first
    | exact ⟨rfl, rfl, rfl, rfl, rfl, (congrArg Prod.snd (Result.ok_injective h)).symm⟩
    | have impossible := Result.ok_injective h; cases impossible
  | _ =>
    cases owed <;> have impossible := Result.ok_injective h <;> cases impossible

private theorem decided {marked saved installed stop first calls}
    (h : collection.retry (actual marked saved stop) [] installed first =
      ok (.Err (.Action ()), calls)) :
    marked = true ∧ ∀ owner, first ≠ .Receipt owner () := by
  rw [the_pair_keeps_its_decision.2.2] at h
  have wrong : settle false saved installed stop ≠ ok (.Err (.Action ()), calls) := by
    intro bad
    cases installed <;> cases stop <;>
      have impossible := Result.ok_injective bad <;> cases impossible
  cases first with
  | Receipt owner e =>
    cases stop <;> have impossible := Result.ok_injective h <;> cases impossible
  | _ =>
    refine ⟨?_, by intro owner same; cases same⟩
    cases marked with
    | false => exact False.elim (wrong h)
    | true => rfl

private theorem waiting (v : View) (safe : v.safe = true)
    (target : v.files.target = true) (source : (!v.files.source) = false) :
    v = waitingForCleanup := by
  rcases v with ⟨⟨old, new_, ticket⟩, access⟩
  change new_ = true at target
  change (!old) = false at source
  subst new_
  cases old with
  | false => cases source
  | true =>
    cases ticket <;> cases access <;> first
    | rfl
    | have impossible : false = true := safe; cases impossible

theorem only_a_pending_pickup_can_continue : OnlyAPendingPickupCanContinue := by
  refine ⟨reads, ?_, ?_, ?_⟩
  · intro H pin
    rfl
  · intro marked saved installed stop first failure calls log v owed cut checks again path held
    rw [reads] at held
    obtain ⟨failed, receipt, target, source, clear, order⟩ := authorized held
    rw [failed] at again
    obtain ⟨decision, prior⟩ := decided again
    obtain ⟨safe, _, recover, repeated⟩ := every_attempt_keeps_the_owner log v path
    rw [target] at recover repeated
    exact ⟨decision, prior, failed, receipt, clear, order, waiting v safe target source,
      recover, repeated⟩
  · have beginPickup : (atRest false).next (.begin .none false) = ok waitingForCleanup := by
      simp [View.next, atRest, Images.publish, the_pair_keeps_its_decision.1,
        bind_ok, uncurry_apply_pair, waitingForCleanup]; rfl
    have denied : waitingForCleanup.next (.recover .giverStep false) = ok waitingForCleanup := by
      simp [View.next, waitingForCleanup, Images.restore, Images.answer, settle,
        the_pair_keeps_its_decision.2.1, bind_ok, uncurry_apply_pair]; rfl
    refine ⟨.later (.later (.later .first beginPickup) denied) denied, ?_, ?_, ?_⟩
    · rw [the_pair_keeps_its_decision.2.1]; rfl
    · rw [the_pair_keeps_its_decision.2.2]; rfl
    · rw [reads]; rfl

end rules.install.handover
