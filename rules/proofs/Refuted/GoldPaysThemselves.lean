import Proofs.Purses
open Aeneas Aeneas.Std Result WP

/-! The code that does not ask whether both are the same. It takes from somebody, and then gives them what
they had before and the amount as well. So whoever pays themselves makes gold. -/

namespace rules.gold
open rules.table (answer)

/-- Whoever has 0 pays 5 to themselves, and has 5. -/
private theorem pays {g : Gold} (good : Good g 0) (room : 1 < Usize.max) (me : Account)
    (outside : me = .Outside 0#u8) (nothing : g.hold me = some 0) :
    g.pay me me 5#u32 ⦃ _ g' => g'.accounts.Ordered ∧
      g'.hold = fun a => if a = me then some 5 else g.hold a ⦄ := by
  unfold Gold.pay
  apply spec_bind (has_spec good.ordered me)
  intro found hf
  rw [nothing] at hf
  cases found with
  | none => simp at hf
  | some n =>
    have hn : n.val = 0 := by simpa using hf
    apply spec_bind (has_spec good.ordered me)
    intro found' hf'
    rw [nothing] at hf'
    cases found' with
    | none => simp at hf'
    | some n' =>
      have hn' : n'.val = 0 := by simpa using hf'
      simp only
      step as ⟨paid, hpaid⟩
      have hpaid : paid.val = 5 := by rw [hpaid]; rfl
      step as ⟨i, hi⟩
      step as ⟨i1, hi1⟩
      have : me.lowest = -2 ^ 62 := by rw [outside]; rfl
      have : me.highest = 2 ^ 62 := by rw [outside]; rfl
      have h : ¬ i < i1 := by scalar_tac
      simp only [h, ite_false]
      step as ⟨i4, hi4⟩
      step as ⟨i5, hi5⟩
      have h : ¬ i4 > i5 := by scalar_tac
      simp only [h, ite_false]
      step as ⟨k, hk⟩
      have fits := good.fits
      apply spec_bind (written good (by omega) hk i)
      rintro ⟨-, t⟩ ⟨ordered, fits', -, now⟩
      step as ⟨k', hk'⟩
      apply spec_bind (table.insert_changes_one_key _ ordered k' i4 (by omega))
      rintro ⟨-, t'⟩ ⟨-, ordered', now'⟩
      rw [hk'] at now'
      refine (spec_ok _).mpr ⟨ordered', funext fun a => ?_⟩
      rw [hold_after (g := { accounts := t }) now' a, now a]
      by_cases x : a = me <;> simp [x, hi4, hn', hpaid]

theorem whoever_pays_themselves_is_noticed : ¬ TheSumIsNothing := by
  intro claim
  let me := Account.Outside 0#u8
  obtain ⟨g, new, good⟩ := answer new_is_good
  have before := good.nobody_yet
  obtain ⟨⟨r, g'⟩, paid, ordered, hold⟩ := answer (pays good (by scalar_tac) me rfl (before me))
  have after : After [.pay me me 5#u32] g' := by simp [After, new, Gold.run, Gold.step, paid]
  have sum := claim _ g' _ (by simp [Few]; scalar_tac) after (it_says ordered) [me] (by simp) (by
    intro a n h other
    simp only [hold, before] at h
    by_cases x : a = me
    · simp [x]
    · cases a <;> simp [x, Account.isPurse] at h
      exact absurd h.symm other)
  simp [hold] at sum

end rules.gold
