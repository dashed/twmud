import Claims.EffectListing
open Aeneas Aeneas.Std Result WP

namespace rules.effects

/-- Skipping a repeated change consumes one list cell and leaves the
remaining lines unchanged. Every other change begins a new run. -/
theorem one_line_per_run (W : Type) : OneLinePerRun W := by
  intro copy
  refine ⟨fun _ => rfl, ?_⟩
  rintro ⟨e, start, before⟩ valid
  let l : Listing W := ⟨e, start, before⟩
  change start.val ≤ e.list.val.length at valid
  change l.take copy ⦃ r => l.Reads r.1 r.2 ⦄
  have walk : Listing.take_loop e start before ⦃ r =>
      ∃ answer p prev, r = (answer, e.list, e.came, e.by_hand, e.held_down, p, prev) ∧
        l.Reads answer ⟨e, p, prev⟩ ⦄ := by
    unfold Listing.take_loop
    apply loop.spec_decr_nat (measure := fun i => e.list.val.length - i.val)
      (inv := fun i => start.val ≤ i.val ∧ i.val ≤ e.list.val.length ∧
        l.unread = runHeads before (e.list.val.drop i.val))
    · rintro i ⟨lo, hi, same⟩
      unfold Listing.take_loop.body
      by_cases h : i < alloc.vec.Vec.len e.list
      · have there : i.val < e.list.val.length := by scalar_tac
        simp only [h, ite_true, alloc.vec.Vec.index_slice_index]
        step as ⟨id, one, hone⟩
        step as ⟨j, hj⟩
        rw [List.drop_eq_getElem_cons there, ← hone, runHeads, ← hj] at same
        by_cases k : one.of = before
        · simp only [k, bne_self_eq_false, Bool.false_eq_true, ite_false, spec_ok]
          exact ⟨by omega, by omega, by simpa [k] using same, by omega⟩
        · have distinct : (one.of != before) = true := by simpa using k
          simp only [distinct, ite_true, spec_ok]
          refine ⟨_, _, _, rfl, rfl, ?_, ?_, ?_⟩
          · dsimp [l]
            omega
          · dsimp [l]
            omega
          · simpa [Listing.unread, k] using same
      · have done : i.val = e.list.val.length := by scalar_tac
        simp only [h, ite_false, spec_ok]
        rw [done, List.drop_length, runHeads] at same
        exact ⟨_, _, _, rfl, rfl, hi, done, same, by simp [Listing.unread, done, runHeads]⟩
    · exact ⟨le_rfl, valid, rfl⟩
  unfold Listing.take
  apply spec_bind walk
  rintro _ ⟨answer, p, prev, rfl, checked⟩
  change spec (ok (answer, (⟨e, p, prev⟩ : Listing W))) (fun r => l.Reads r.1 r.2)
  rw [spec_ok]
  exact checked

end rules.effects
