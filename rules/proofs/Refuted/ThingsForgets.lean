import Proofs.Things
open Aeneas Aeneas.Std Result WP

/-! The code that takes a thing away and forgets what is in it. That is in something then that is no more. -/

namespace rules.things
open rules.handles rules.within
open rules.table (answer)

theorem who_forgets_what_is_inside_is_noticed : ¬ WhatItIsInIsThere Unit := by
  intro claim
  have many : 3 < Usize.max := by scalar_tac
  obtain ⟨s0, new, whole0⟩ := answer (new_is_whole Unit 2#u8)
  -- A thing comes to a floor, and another one into it.
  obtain ⟨⟨r1, s1⟩, did1, h1⟩ := answer (add_spec whole0 (by omega) () (.Other 0#u8 0#u64))
  cases r1 with
  | Err why =>
    obtain ⟨-, no | ⟨-, -, full⟩⟩ := h1
    · cases no with
      | taken one _ => obtain ⟨kind, b, x, y⟩ := one; cases x; simp at y
    · simp [Book.empty, handles.NEVER] at full
  | Ok a =>
    obtain ⟨-, ha, left, whole1, -⟩ := h1
    have here1 : Book.finds ((Book.empty Unit handles.NEVER).step (.insert ())) a = some () := by
      simp [Book.finds, Book.step, left, ha, handles.Life.found]
    obtain ⟨⟨r2, s2⟩, did2, h2⟩ := answer (add_spec whole1 (by omega) () (.Member a))
    cases r2 with
    | Err why =>
      obtain ⟨-, no | ⟨-, -, full⟩⟩ := h2
      · cases no with
        | gone none_ => rw [here1] at none_; cases none_
        | taken one _ => obtain ⟨kind, b, x, y⟩ := one; cases x
      · simp [Book.step, Book.empty, handles.NEVER] at full
    | Ok b =>
      obtain ⟨-, hb, -, whole2, moved⟩ := h2
      have ne : b ≠ a := by
        rintro rfl
        rw [ha] at hb
        simp [Book.step, left] at hb
      obtain ⟨value, hv⟩ := Option.ne_none_iff_exists'.mp
        (whole2.inside b a (by rw [moved.hold]; simp))
      -- The first one goes, alone.
      obtain ⟨⟨s3, gone⟩, did3, hgone, keeps, good, taken⟩ :=
        answer (goes_spec whole2.keeps whole2.good a (alloc.vec.Vec.new _) (by simp; omega) value hv)
      have one : gone.val.length = 1 := by simp [hgone]
      have removed : s2.remove a = ok (gone, s3) := by
        have more : 0#usize < alloc.vec.Vec.len gone := by scalar_tac
        obtain ⟨⟨x, y⟩, hx, -⟩ := answer (alloc.vec.Vec.index_usize_spec gone 0#usize (by scalar_tac))
        obtain ⟨next, hn, hnext⟩ := answer (Usize.add_spec (x := 0#usize) (y := 1#usize) (by scalar_tac))
        have no_more : ¬ next < alloc.vec.Vec.len gone := by scalar_tac
        have first : Things.remove_loop.body s3 gone 0#usize = ok (.cont next) := by
          unfold Things.remove_loop.body
          simp only [more, ite_true, alloc.vec.Vec.index_slice_index, hx, bind_ok, within.first_is good, hn]
          simp
          split <;> rfl
        have last : Things.remove_loop.body s3 gone next = ok (.done s3) := by
          unfold Things.remove_loop.body
          simp only [no_more, ite_false]
        have all : Things.remove_loop s3 gone 0#usize = ok s3 := by
          unfold Things.remove_loop
          rw [loop, first]
          simp only [bind_ok]
          rw [loop, last]
          simp only [bind_ok]
        unfold Things.remove
        simp only [did3, bind_ok]
        simp [all]
      have after : After [.add () (.Other 0#u8 0#u64), .add () (.Member a), .remove a] s3 := by
        simp [After, new, Things.run, Things.step, did1, did2, removed]
      have := claim 2#u8 _ s3 _ _ _ (by simpa using many) after (says_so keeps good) b a (by
        rw [taken.hold, if_neg ne, moved.hold, if_pos rfl])
      refine this.1 ?_
      have none_left : ∀ life : handles.Life Unit, life.removed.found = none := by
        intro life
        cases life <;> rfl
      simp only [Book.finds, Book.step, ite_true]
      exact none_left _

end rules.things
