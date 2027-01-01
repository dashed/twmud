import Claims.ThingsModel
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

theorem who_forgets_what_is_inside_is_not_in_the_model : ¬ EachStepIsOneOfTheModel Unit := by
  intro claim
  have many : 3 < Usize.max := by scalar_tac
  obtain ⟨s0, new, whole0⟩ := answer (new_is_whole Unit 2#u8)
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
      have hne_gone : gone.val.isEmpty = false := by simp [hgone]
      have walk : ∀ {done} {s : Things Unit 2#u8} {m act ans s'}, done.length < 3 → Alongside 2#u8 ∅ done s m →
          s.does act = ok (ans, s') →
          ∃ m', Alongside 2#u8 ∅ (done ++ [(act, ans)]) s' m' ∧ act.Is 2#u8 ∅ ans m m' ∧ Shows ∅ m' s' := by
        intro done s m act ans s' hlen along hdoes
        obtain ⟨ans1, s1, m1, hdoes1, his, hshows⟩ := (claim 2#u8 ∅ done s m (by omega) along).2 act
        rw [hdoes] at hdoes1
        cases Result.ok_injective hdoes1
        exact ⟨m1, .step along hdoes his hshows, his, hshows⟩
      have hdoes1 : s0.does (.add_in () (0#u8, 0#u64)) = ok (some a, s1) := by
        simp [Things.does, Place.holder, did1]
      have hdoes2 : s1.does (.add_inside () a) = ok (some b, s2) := by
        simp [Things.does, did2]
      have hdoes3 : s2.does (.remove a) = ok (some a, s3) := by
        simp [Things.does, removed, hne_gone]
      obtain ⟨m1, a1, _, _⟩ := walk (by simp) (.start new) hdoes1
      obtain ⟨m2, a2, _, sh2⟩ := walk (by simp) a1 hdoes2
      obtain ⟨m3, _, his3, sh3⟩ := walk (by simp) a2 hdoes3
      -- `b` was inside `a` in `m2`, so `(b, a) ∈ m2.counted`, hence `m2.end_ a m3` removes `b` from `m3.there`.
      have hba_cnt : (b, a) ∈ m2.counted := (sh2.counted b a).mpr ⟨ne, s2.within.hold,
        whole2.says.place, .over (by rw [moved.hold]; simp) (.here a)⟩
      rcases his3 with ⟨_, _, rfl⟩
      have hb_not_there : b ∉ ((m2.out a).ended a).there := by
        intro hmem
        simp only [model.places.State.ended, model.places.State.out, model.places.State.part_of,
          Set.mem_setOf_eq] at hmem
        exact hmem.2 (.inr ⟨hba_cnt, fun ⟨_, haa⟩ => ((sh2.counted a a).mp haa).1 rfl⟩)
      obtain ⟨vb, hvb⟩ := Option.ne_none_iff_exists'.mp
        (mt (whole2.both b).mp (by rw [moved.hold]; simp))
      have hne_val : b.val ≠ a.val := fun h => ne (UScalar.eq_of_val_eq h)
      have hb_still : b ∈ ((m2.out a).ended a).there := by
        refine (sh3.there b).mpr ⟨vb, ?_⟩
        have hget := (says_so keeps good).get b
        rw [hget]
        simp only [Book.finds, Book.step, hne_val, ite_false]
        exact congrArg ok hvb
      exact hb_not_there hb_still

end rules.things
