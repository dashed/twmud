import Proofs.Purses
open Aeneas Aeneas.Std Result WP

/-! The code that does not look whether it fits into the purse. So somebody has more than an `int` of the
C++ server holds, where they would be in debt. -/

namespace rules.gold
open rules.table (answer)

private def much : U32 := 4294967295#u32

/-- Somebody with nothing gets that much from outside. -/
private theorem pays {g : Gold} {most : Nat} (good : Good g most) (room : most + 1 < Usize.max)
    (payer payee : Account) (outside : payer = .Outside 0#u8) (purse : payee.isPurse)
    (has : g.hold payer = some 0) (had : g.hold payee = some 0) :
    g.pay payer payee much ⦃ _ g' => g'.accounts.Ordered ∧ g'.hold payee = some 4294967295 ⦄ := by
  unfold Gold.pay
  apply spec_bind (has_spec good.ordered payer)
  intro found hf
  rw [has] at hf
  cases found with
  | none => simp at hf
  | some n =>
    have hn : n.val = 0 := by simpa using hf
    apply spec_bind (has_spec good.ordered payee)
    intro found' hf'
    rw [had] at hf'
    cases found' with
    | none => simp at hf'
    | some n' =>
      have hn' : n'.val = 0 := by simpa using hf'
      simp only
      step as ⟨paid, hpaid⟩
      have hpaid : paid.val = 4294967295 := by rw [hpaid]; rfl
      step as ⟨i, hi⟩
      step as ⟨i1, hi1⟩
      have : payer.lowest = -2 ^ 62 := by rw [outside]; rfl
      have h : ¬ i < i1 := by scalar_tac
      simp only [h, ite_false]
      step as ⟨k, hk⟩
      step as ⟨k', hk'⟩
      have other : payer ≠ payee := by rintro rfl; simp [outside, Account.isPurse] at purse
      have h : ¬ k = k' := fun same => other (num_injective (by rw [← hk, ← hk', same]))
      simp only [h, ite_false]
      apply spec_bind (written good (by omega) hk i)
      rintro ⟨-, t⟩ ⟨ordered, fits', -, now⟩
      step as ⟨i4, hi4⟩
      apply spec_bind (table.insert_changes_one_key _ ordered k' i4 (by omega))
      rintro ⟨-, t'⟩ ⟨-, ordered', now'⟩
      rw [hk'] at now'
      refine (spec_ok _).mpr ⟨ordered', ?_⟩
      rw [hold_after (g := { accounts := t }) now' payee]
      simp [hi4, hn', hpaid]

theorem a_purse_too_small_is_noticed : ¬ NobodyHasLessThanNothing := by
  intro claim
  let payer := Account.Outside 0#u8
  let payee := Account.Purse 0#u8 0#u64
  obtain ⟨g, new, good⟩ := answer new_is_good
  have before := good.nobody_yet
  obtain ⟨⟨r, g1⟩, opened, good1, what⟩ := answer (open_spec good (by scalar_tac) payee)
  simp only [before, payee, Account.isPurse, ite_true] at what
  have has : g1.hold payer = some 0 := by simp [what.2, before, payer, Account.isPurse]
  have had : g1.hold payee = some 0 := by simp [what.2, payee]
  obtain ⟨⟨r', g2⟩, paid, ordered, hold⟩ :=
    answer (pays good1 (by scalar_tac) payer payee rfl rfl has had)
  have after : After [.open payee, .pay payer payee much] g2 := by
    simp [After, new, Gold.run, Gold.step, opened, paid]
  have := (claim _ g2 _ (by simp [Few]; scalar_tac) after (it_says ordered) payee _ hold).2
  simp [payee, Account.highest] at this

end rules.gold
