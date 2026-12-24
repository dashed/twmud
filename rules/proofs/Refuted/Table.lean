import Claims.Table
open Aeneas Aeneas.Std Result WP

/-! The code that finds a place in the table and does not look whether the key there is the one that was
asked for. So whoever asks for something that is gone finds what comes after it. -/

namespace rules.table

/-- Something with the key 5, and nothing else. -/
def one : Table Nat := { entries := .from [{ key := 5#u128, value := 7 }] (by scalar_tac) }

private theorem entries : one.entries.deref.val = [{ key := 5#u128, value := 7 }] := rfl

theorem what_comes_after_is_not_found : ¬ GetGivesWhatIsThere Nat := by
  intro claim
  have entry : Slice.index_usize one.entries.deref 0#usize
      ⦃ e => e = { key := 5#u128, value := 7 } ⦄ := by
    apply spec_mono (Slice.index_usize_spec _ _ (by simp [entries]))
    intro e he
    simpa [entries] using he
  -- The search ends at the only entry, whose key is not 3.
  have first : below_loop.body one.entries.deref 3#u128 0#usize 1#usize
      ⦃ next => next = .cont (0#usize, 0#usize) ⦄ := by
    unfold below_loop.body
    simp only [show 0#usize < 1#usize by decide, ite_true]
    step as ⟨i, hi⟩
    step as ⟨half, hhalf⟩
    step as ⟨middle, hmiddle⟩
    have : middle = 0#usize := UScalar.eq_of_val_eq (by simp_all)
    subst this
    apply spec_bind entry
    rintro _ rfl
    simp
  have last : below_loop.body one.entries.deref 3#u128 0#usize 0#usize = ok (.done 0#usize) := by
    simp [below_loop.body]
  have length : Slice.len one.entries.deref = 1#usize := by
    apply UScalar.eq_of_val_eq; simp [entries]
  have search : below one.entries.deref 3#u128 ⦃ place => place = 0#usize ⦄ := by
    simp only [below, below_loop, length]
    unfold loop
    apply spec_bind first
    rintro _ rfl
    simp only
    unfold loop
    simp [last]
  -- So the entry there is given, and the claim says that nothing is.
  have asked := claim one (by simp [one, Table.Ordered, Table.keys]) 3#u128
  have place : one.place 3#u128 ⦃ found => found = some 0#usize ⦄ := by
    unfold Table.place
    apply spec_bind search
    rintro _ rfl
    simp [one]
  have found : one.get 3#u128 ⦃ found => found = some 7 ⦄ := by
    unfold Table.get
    apply spec_bind place
    rintro _ rfl
    step as ⟨e, he⟩
    · simp [one]
    · simp [he, one]
  obtain ⟨x, hx, hy⟩ := spec_exists (spec_and asked found)
  simp [hx, one, Table.has] at hy

end rules.table
