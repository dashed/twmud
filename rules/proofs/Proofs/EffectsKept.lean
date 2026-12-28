import Claims.EffectsKept
open Aeneas Aeneas.Std Result WP

namespace rules.effects

variable {W : Type}

private theorem saves_one (copy : core.marker.Copy W) (e : lasting.Effect W) :
    e.kept copy = ok e.saved := by
  unfold lasting.Effect.kept lasting.Effect.saved
  cases e.lasts <;> simp [lasting.Lasts.upkeep, lift, signed_word] <;>
    (repeat' split) <;> simp [lift, signed_word]

theorem only_effects_without_upkeep_are_written_in_order :
    OnlyEffectsWithoutUpkeepAreWrittenInOrder W := by
  intro copy e
  unfold Effects.kept Effects.kept_loop
  apply loop.spec_decr_nat (measure := fun (_, i) => e.list.val.length - i.val)
    (inv := fun (v, i) => i.val ≤ e.list.val.length ∧ v.val.length ≤ i.val ∧
      v.val = (e.list.val.take i.val).filterMap (fun x => x.2.saved))
  · rintro ⟨v, i⟩ ⟨low, short, is⟩
    unfold Effects.kept_loop.body
    by_cases h : i < alloc.vec.Vec.len e.list
    · simp only [h, ite_true, alloc.vec.Vec.index_slice_index]
      have there : i.val < e.list.val.length := by scalar_tac
      have next := List.take_succ_eq_append_getElem there
      step as ⟨id, one, hone⟩
      rw [saves_one]
      simp only [bind_ok]
      cases got : one.saved with
      | none =>
        simp only [bind_ok]
        step as ⟨i', hi⟩
        refine ⟨by scalar_tac, by scalar_tac, ?_, by scalar_tac⟩
        rw [is, hi, next]
        simp [← hone, got]
      | some kept =>
        simp only
        step as ⟨v', hv⟩
        step as ⟨i', hi⟩
        refine ⟨by scalar_tac, ?_, ?_, by scalar_tac⟩
        · rw [hv, hi, List.length_append]
          simpa using short
        · rw [hv, is, hi, next]
          simp [← hone, got]
    · simp only [h, ite_false, spec_ok]
      rw [is, List.take_of_length_le (show e.list.val.length ≤ i.val by scalar_tac)]
  · simp

end rules.effects
