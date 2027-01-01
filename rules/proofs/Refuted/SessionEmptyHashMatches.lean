import Claims.Session
open Aeneas Aeneas.Std Result WP

namespace rules.session

/-- If `same_password` treats empty slices as matching, `SessionInvariants` is refuted. -/
theorem empty_hash_matching_is_noticed : ¬ SessionInvariants := by
  intro h
  let empty : Slice Std.U8 := .from [] (by scalar_tac)
  have hspec := h.2.2.1 empty empty
  have hlen : Slice.len empty = 0#usize := UScalar.eq_of_val_eq (by simp [empty])
  have hbug : same_password empty empty = ok true := by
    simp [same_password, hlen]
  rw [hbug] at hspec
  simp only [spec_ok] at hspec
  rcases hspec.mp trivial with ⟨hk, _, _⟩
  have hlen0 := hk.1
  simp [empty] at hlen0

end rules.session
