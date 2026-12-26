import Proofs.ThingsListed
open Aeneas Aeneas.Std Result WP

/-! The code that lists what is in some places: what waits to be listed. -/

namespace rules.things
open rules.handles rules.within

variable {T : Type} {ONES : U8} {s : Things T ONES} {book : Book T} {most : Nat}

/-- What is in a place waits from now on, before all others. What waits next is last in the code. -/
theorem wait_spec (good : Good s.within most) (h : Holder) (place : At) (left : alloc.vec.Vec Listed)
    (room : left.val.length + (s.within.list h).length ≤ Usize.max) :
    s.wait h place left ⦃ left' => left'.val.reverse = there s.within h place ++ left.val.reverse ⦄ := by
  unfold Things.wait
  obtain ⟨members, said, list⟩ := good.says.members h
  simp only [said, bind_ok]
  unfold Things.wait_loop
  have len : members.val.length = (s.within.list h).length := by rw [← list]; simp
  have len_ : (Slice.len members).val = members.val.length := by simp
  apply loop.spec_decr_nat
    (measure := fun (x : alloc.vec.Vec Listed × Usize) => x.2.val)
    (inv := fun (x : alloc.vec.Vec Listed × Usize) => x.2.val ≤ members.val.length ∧
      x.1.val.length + x.2.val = left.val.length + members.val.length ∧
      x.1.val.reverse = ((s.within.list h).drop x.2.val).map (fun b => ⟨b, place⟩) ++ left.val.reverse)
  · rintro ⟨now, next⟩ ⟨low, many, is⟩
    dsimp only at low many is
    unfold Things.wait_loop.body
    by_cases more : next > 0#usize
    · simp only [more, ite_true]
      step as ⟨next1, hnext1⟩
      step as ⟨e, he⟩
      simp only [table.Entry.impl.value, bind_ok]
      step as ⟨now1, hnow1⟩
      have lt : next1.val < (s.within.list h).length := by scalar_tac
      have value : e.value = (s.within.list h)[next1.val] := by
        rw [he]; simp [← list]
      refine ⟨by scalar_tac, by rw [hnow1]; simp; scalar_tac, ?_, by scalar_tac⟩
      rw [hnow1, List.drop_eq_getElem_cons lt, show next1.val + 1 = next.val from by scalar_tac]
      simp [is, value]
    · have : next.val = 0 := by scalar_tac
      rw [this] at is
      simp only [more, ite_false, spec_ok]
      simpa [there] using is
  · refine ⟨by rw [len_], by rw [len_], ?_⟩
    rw [len_, len, List.drop_length]
    simp

/-- All that is in the places waits, in their order. -/
theorem first_spec (whole : Whole s book most) (room : most < Usize.max) (places : Slice Holder)
    (once : places.val.Nodup) :
    s.listed_loop0 places (alloc.vec.Vec.new Listed) (Slice.len places)
      ⦃ left => left.val.reverse = begins s.within places.val ⦄ := by
  unfold Things.listed_loop0
  have few : ∀ n, (begins s.within (places.val.drop n)).length ≤ most := by
    intro n
    have := whole.good.no_more (begins_once whole.good (once.sublist (List.drop_sublist n _))) fun b hb => by
      rw [names_begins] at hb
      obtain ⟨h, -, hb⟩ := List.mem_flatMap.mp hb
      rw [(whole.good.on_list b h).mp hb]; simp
    simpa [names] using this
  have len_ : (Slice.len places).val = places.val.length := by simp
  apply loop.spec_decr_nat
    (measure := fun (x : alloc.vec.Vec Listed × Usize) => x.2.val)
    (inv := fun (x : alloc.vec.Vec Listed × Usize) => x.2.val ≤ places.val.length ∧
      x.1.val.reverse = begins s.within (places.val.drop x.2.val))
  · rintro ⟨left, next⟩ ⟨low, is⟩
    dsimp only at low is
    unfold Things.listed_loop0.body
    by_cases more : next > 0#usize
    · simp only [more, ite_true]
      step as ⟨next1, hnext1⟩
      step as ⟨h, hh⟩
      have lt : next1.val < places.val.length := by scalar_tac
      have next_ : begins s.within (places.val.drop next1.val) =
          there s.within h (.Place h) ++ begins s.within (places.val.drop next.val) := by
        rw [List.drop_eq_getElem_cons lt, show next1.val + 1 = next.val from by scalar_tac, ← hh]
        simp [begins]
      have fits := few next1.val
      rw [next_] at fits
      have same : left.val.length = (begins s.within (places.val.drop next.val)).length := by
        rw [← is]; simp
      have there_ : (there s.within h (.Place h)).length = (s.within.list h).length := by simp [there]
      rw [List.length_append] at fits
      apply spec_bind (wait_spec whole.good h (.Place h) left (by omega))
      intro left1 hleft1
      simp only [spec_ok]
      exact ⟨by scalar_tac, by rw [hleft1, is, next_], by scalar_tac⟩
    · have : next.val = 0 := by scalar_tac
      rw [this] at is
      simp only [more, ite_false, spec_ok]
      simpa using is
  · refine ⟨by rw [len_], ?_⟩
    rw [len_, List.drop_length]
    simp [begins]

end rules.things
