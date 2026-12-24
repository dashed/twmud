import Proofs.Seats
open Aeneas Aeneas.Std Result WP

/-! The code that does not look whether somebody goes into themselves, or into who is with them. The first
who tries it is in themselves then. -/

namespace rules.within
open rules.handles (Birth)
open rules.table (answer)

theorem whoever_goes_into_themselves_is_noticed : ¬ OneThingMoves := by
  intro claim
  obtain ⟨w, new, good⟩ := answer new_is_good
  have after : After [] w := by simp [After, new, Within.run]
  -- Here nobody is with anybody, and the claim wants that 0 is not let into 0.
  rcases claim [] w _ _ (by simp; scalar_tac) after good.says 0#u64 (.Member 0#u64) with ⟨-, did⟩ | ⟨free, -⟩
  · have goes : w.put 0#u64 (.Member 0#u64) ⦃ answer _ => ∃ before, answer = .Ok before ⦄ := by
      unfold Within.put
      simp only [bind_ok, Bool.false_eq_true, ite_false]
      apply spec_bind (take_spec good 0#u64)
      rintro ⟨before, w1⟩ ⟨-, good1, taken⟩
      have := good1.fits
      have := good1.as_many
      step as ⟨k, hk⟩
      apply spec_bind (table.insert_changes_one_key _ good1.ordered k (.Member 0#u64) (by scalar_tac))
      rintro ⟨_, t⟩ -
      step as ⟨key, hkey⟩
      apply spec_bind (begin_spec good1.sorted key)
      rintro place ⟨a, b, whole, at_, -⟩
      have : w1.seats.val.length = a.length + b.length := by simp [whole]
      step as ⟨v, hv⟩
      exact ⟨before, rfl⟩
    rw [did] at goes
    obtain ⟨before, x⟩ := (spec_ok _).mp goes
    cases x
  · exact free 0#u64 rfl (.here _)

end rules.within
