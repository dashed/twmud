import Claims.Custody
import Proofs.Handover
open Aeneas Aeneas.Std Result

namespace rules.install.handover

private def agrees (moved : Bool) (result : Result View) : Prop :=
  ∃ w, result = ok w ∧ (w.safe && (!moved || w.files.target)) = true

-- After using the theorem about the Rust calls there is one outer bind.
-- No case is discharged by failure or nontermination of the translation.
private theorem restore (d : Images) (stop : Call) (late : Bool) (h : d.safe = true) :
    agrees d.target (d.restore stop late) := by
  unfold Images.restore
  rw [the_pair_keeps_its_decision.2.2, the_pair_keeps_its_decision.2.1]
  rcases d with ⟨old, new_, held⟩
  cases held <;> cases old <;> cases new_ <;> first
  | have impossible : false = true := h; cases impossible
  | cases stop <;> cases late <;>
      simp [Images.answer, settle, retire, bind_ok, uncurry_apply_pair] <;>
      exact ⟨_, rfl, rfl⟩

private theorem uninterrupted (d : Images) (h : d.safe = true) :
    d.restore .none false = ok (atRest d.target) := by
  unfold Images.restore
  rw [the_pair_keeps_its_decision.2.2, the_pair_keeps_its_decision.2.1]
  rcases d with ⟨old, new_, held⟩
  cases held <;> cases old <;> cases new_ <;> first
  | have impossible : false = true := h; cases impossible
  | simp [Images.answer, settle, retire, bind_ok, uncurry_apply_pair]; rfl

private theorem issue (v : View) (stop : Call) (late : Bool) (h : v.safe = true) :
    agrees v.files.target (v.next (.begin stop late)) := by
  rcases v with ⟨⟨old, new_, held⟩, access⟩
  cases access <;> cases held <;> cases old <;> cases new_ <;> first
  | have impossible : false = true := h; cases impossible
  | exact ⟨_, rfl, rfl⟩
  | cases stop <;> cases late <;>
      simp [View.next, Images.publish, the_pair_keeps_its_decision.1,
        bind_ok, uncurry_apply_pair] <;> exact ⟨_, rfl, rfl⟩

private theorem bothTrue {a b : Bool} (h : (a && b) = true) : a = true ∧ b = true := by
  cases a <;> cases b <;> simp_all

private theorem oneAttempt (v : View) (h : v.safe = true) (call : Request) :
    ∃ w, v.next call = ok w ∧ w.safe = true ∧
      (v.files.target = true → w.files.target = true) := by
  have safe : v.files.safe = true := (bothTrue (a := v.files.safe) h).1
  have a : agrees v.files.target (v.next call) := by
    cases call with
    | begin stop late => exact issue v stop late h
    | interrupt =>
      refine ⟨⟨v.files, .blocked⟩, rfl, ?_⟩
      change ((v.files.safe && true) && (!v.files.target || v.files.target)) = true
      rw [safe]
      cases v.files.target <;> rfl
    | recover stop late => exact restore v.files stop late safe
  obtain ⟨w, step, yes⟩ := a
  have both := bothTrue (a := w.safe) (b := !v.files.target || w.files.target) yes
  refine ⟨w, step, both.1, ?_⟩
  intro moved
  have kept := both.2
  rw [moved] at kept
  exact kept

private theorem held {log v} (h : History log v) : v.safe = true := by
  induction h with
  | first => rfl
  | @later _ before call after _ step ih =>
    obtain ⟨w, e, safe, _⟩ := oneAttempt before ih call
    rw [step] at e
    exact (Result.ok_injective e).symm ▸ safe

theorem every_attempt_keeps_the_owner : EveryAttemptKeepsTheOwner := by
  intro log v path
  have h := held path
  have safe : v.files.safe = true := (bothTrue (a := v.files.safe) h).1
  refine ⟨h, oneAttempt v h, uninterrupted v.files safe, ?_⟩
  have rest : (atRest v.files.target).files.safe = true := by
    cases v.files.target <;> rfl
  exact uninterrupted _ rest

end rules.install.handover
