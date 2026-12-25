import Proofs.ThingsPlaces
open Aeneas Aeneas.Std Result WP

/-! The code that begins to count one kind too late: the first of the places that take one thing takes two. -/

namespace rules.things
open rules.handles rules.within
open rules.table (answer)

/-- Whatever is there already, one more comes to the first slot. -/
private theorem comes {s : Things Unit 2#u8} {book : Book Unit} {most : Nat} (keeps : Keeps s.things book most)
    (good : Good s.within most) (room : most < Usize.max) (left : book.next ≠ handles.NEVER) (b : Birth) :
    s.add () (.Other 2#u8 b) ⦃ given s' => ∃ new : Birth, given = .Ok new ∧ new.val = book.next ∧
      Keeps s'.things (book.step (.insert ())) (most + 1) ∧ Good s'.within (most + 1) ∧
      Moved s.within s'.within new (.Other 2#u8 b) ⦄ := by
  unfold Things.add
  have free : s.refuses (.Other 2#u8 b) = ok none := by
    unfold Things.refuses takes_one
    simp only [within.first_is good, bind_ok]
    cases (s.within.list (.Other 2#u8 b)).head? <;> simp
  simp only [free, bind_ok]
  apply spec_bind (handles.insert_does_the_step keeps () room)
  rintro ⟨given, things⟩ ⟨keeps', what⟩
  cases given with
  | Err back => exact absurd what.2.1 left
  | Ok new =>
    simp only [uncurry_apply_pair]
    apply spec_bind (within.put_spec good room new (.Other 2#u8 b))
    rintro ⟨went, w'⟩ put
    cases went with
    | Err e => obtain ⟨⟨c, x, -⟩, -⟩ := put; cases x
    | Ok before =>
      simp only [uncurry_apply_pair, spec_ok, uncurry'_pair]
      exact ⟨new, rfl, what.1, keeps', put.2.2.1, put.2.2.2⟩

theorem two_in_a_slot_are_noticed : ¬ OneInASlot Unit := by
  intro claim
  have many : 2 < Usize.max := by scalar_tac
  obtain ⟨s0, new, whole0⟩ := answer (new_is_whole Unit 2#u8)
  obtain ⟨⟨r1, s1⟩, did1, a, rfl, ha, keeps1, good1, moved1⟩ :=
    answer (comes whole0.keeps whole0.good (by omega) (by simp [Book.empty, handles.NEVER]) 0#u64)
  obtain ⟨⟨r2, s2⟩, did2, b, rfl, hb, keeps2, good2, moved2⟩ :=
    answer (comes keeps1 good1 (by omega) (by simp [Book.step, Book.empty, handles.NEVER]) 0#u64)
  have ne : a ≠ b := by
    rintro rfl
    rw [ha] at hb
    simp [Book.step, Book.empty, handles.NEVER] at hb
  have after : After [.add () (.Other 2#u8 0#u64), .add () (.Other 2#u8 0#u64)] s2 := by
    simp [After, new, Things.run, Things.step, did1, did2]
  have := claim 2#u8 _ s2 _ _ _ (by simpa using many) after (says_so keeps2 good2) (.Other 2#u8 0#u64)
    ⟨_, _, rfl, Nat.le_refl _⟩
  rw [moved_list moved2, if_pos rfl, moved_list moved1, if_pos rfl, List.filter_cons] at this
  simp [ne] at this

end rules.things
