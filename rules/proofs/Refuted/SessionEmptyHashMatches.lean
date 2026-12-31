import Claims.Session
open Aeneas Aeneas.Std Result WP

namespace rules.session

/-- If `is_hash` allows empty slices (`bytes.len() >= 0`), then `same_password(&[], &[])` fails or
accepts invalid empty hashes; if `same_password` treats empty slices as matching, `SessionInvariants`
is refuted. -/
theorem empty_hash_matching_is_noticed : ¬ SessionInvariants := by
  intro h
  let empty : Slice Std.U8 := ⟨[], by decide⟩
  have hspec := h.2.2.1 empty empty
  have hbug : same_password empty empty = ok true := by
    simp [same_password, empty, Slice.len]
  rw [hbug] at hspec
  simp only [spec_ok] at hspec
  rcases hspec.mp rfl with ⟨hk, _, _⟩
  have hlen := hk.1
  simp [empty] at hlen

end rules.session
