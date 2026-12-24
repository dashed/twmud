import Claims.Aims
open Aeneas Aeneas.Std Result WP

namespace rules.aims
open rules.handles (Birth)

/-! Where somebody is on the list of `Aims`. -/

/-- The search ends, and parts the list where somebody is, or at its end. -/
theorem place_spec (a : Aims) (who : Birth) :
    a.place who ⦃ p => ∃ l r, a.list = l ++ r ∧ p.val = l.length ∧ (∀ x ∈ l, x.who ≠ who) ∧
      (r = [] ∨ ∃ x r', r = x :: r' ∧ x.who = who) ⦄ := by
  unfold Aims.place Aims.place_loop
  apply loop.spec_decr_nat (measure := fun p => a.list.length - p.val)
    (inv := fun p => p.val ≤ a.list.length ∧ ∀ x ∈ a.list.take p.val, x.who ≠ who)
  · rintro p ⟨h1, h2⟩
    unfold Aims.place_loop.body
    have at_ : p.val = (a.list.take p.val).length := by rw [List.length_take]; omega
    by_cases h : p < alloc.vec.Vec.len a.all
    · have there : p.val < a.all.val.length := by clear at_ h2; scalar_tac
      have next : a.list.drop p.val = a.all.val[p.val] :: a.list.drop (p.val + 1) :=
        List.drop_eq_getElem_cons there
      simp only [h, ite_true]
      step as ⟨x, hx⟩
      simp only [handles.Birth.number, bind_ok]
      by_cases k : x.who = who
      · simp only [k, bne_self_eq_false, Bool.false_eq_true, ite_false, spec_ok]
        exact ⟨_, _, (List.take_append_drop _ _).symm, at_, h2, .inr ⟨_, _, next, by rw [← hx]; exact k⟩⟩
      · have : (x.who != who) = true := by simpa using k
        simp only [this, ite_true]
        step as ⟨q, hq⟩
        have all : a.list.length = a.all.val.length := rfl
        refine ⟨by omega, ?_, by omega⟩
        intro y hy
        rw [hq, List.take_add_one] at hy
        rcases List.mem_append.mp hy with hy | hy
        · exact h2 y hy
        · rw [Aims.list, List.getElem?_eq_getElem there] at hy
          simp only [Option.toList_some, List.mem_singleton] at hy
          rw [hy, ← hx]; exact k
    · simp only [h, ite_false, spec_ok]
      refine ⟨_, _, (List.take_append_drop _ _).symm, at_, h2, .inl ?_⟩
      apply List.drop_eq_nil_of_le
      clear at_ h2
      unfold Aims.list; scalar_tac
  · have : (0#usize).val = 0 := rfl
    rw [this, List.take_zero]
    exact ⟨Nat.zero_le _, fun _ h => by cases h⟩

end rules.aims
