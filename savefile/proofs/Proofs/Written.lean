import Proofs.Aliases
import Proofs.Character
import Proofs.Copies
import Proofs.Header
import Proofs.Items
open Aeneas Aeneas.Std Result WP

/-! What has been read can be written: the writer never panics on it. And what its file has: the header
says where each part begins, and each is there as it is read again. -/

namespace savefile

theorem both {α : Type} {m : Result α} {P Q : α → Prop} (h : m ⦃ P ⦄) (h' : m ⦃ Q ⦄) : m ⦃ x => P x ∧ Q x ⦄ := by
  obtain ⟨x, is, p⟩ := answer h
  rw [is] at h' ⊢
  exact (spec_ok x).mpr ⟨p, (spec_ok x).mp h'⟩

/-- The file of a save. -/
def FileOf (save : Save) (file : List U8) : Prop := ∃ (h c i a : List U8) (first second third : I32),
  file = h ++ (c ++ (i ++ a)) ∧ file.length ≤ 16777216 ∧ h.length = 20 ∧
  first.val = 20 ∧ second.val = 20 + c.length ∧ third.val = 20 + c.length + i.length ∧
  (∀ s, Reads Header.Insts.SavefilePassPart s
    { magic := MAGIC, version := VERSION, character := first, items := second, aliases := third } h) ∧
  (∀ s, Character.From s → Reads record.Character.Insts.SavefilePassPart s save.character c) ∧
  (∀ s : items.Items, s.val = [] → Reads items.Items.Insts.SavefilePassPart s save.items i) ∧
  (∀ s : record.Aliases, s.val = [] → Reads record.Aliases.Insts.SavefilePassPart s save.aliases a)

/-- Where a part begins, as the header has it. -/
theorem offset_is (v : alloc.vec.Vec U8) (short : v.val.length ≤ 16777216) :
    (UScalar.hcast .I32 (alloc.vec.Vec.len v) : I32).val = v.val.length := by
  have := UScalar.hcast_inBounds_spec .I32 (alloc.vec.Vec.len v) (by simp; scalar_tac)
  simpa [lift] using this

theorem set_first {T : Type} (a b c : List T) (same : a.length = b.length) : (a ++ c).setSlice! 0 b = b ++ c := by
  simp [List.setSlice!, same]

theorem write_spec (save : Save) (valid : Save.Valid save) :
    write.write save ⦃ x => (∀ file, x = .Ok file → FileOf save file.val) ∧
      ((∀ file, x ≠ .Ok file) →
        16777216 < 14 * save.character.effects.val.length + 16483 * save.items.val.length + 29152) ⦄ := by
  obtain ⟨c, few_c, writes_c, reads_c⟩ := Character.good.same save.character valid.1
  obtain ⟨i, few_i, writes_i, reads_i⟩ := Items.good.same save.items valid.2.1
  obtain ⟨a, few_a, writes_a, reads_a⟩ := Aliases.good.same save.aliases valid.2.2
  unfold write.write write.Writer.Insts.CoreDefaultDefault.default Header.Insts.CoreDefaultDefault.default
    alloc.vec.Vec.Insts.CoreDefaultDefault.default
  simp only [Save.clone, write.Writer.offset, Header.new]
  work_out
  refine spec_bind (Header.adds _ _ (by simp)) ?_
  rintro ⟨result, h0, w1⟩ ok1
  cases result with
  | Err e => work_out; exact (spec_ok _).mpr ⟨by simp, fun _ => by have := ok1.2 (by simp); simp at this⟩
  | Ok u =>
    obtain ⟨long1, short1⟩ := ok1.1 rfl
    dsimp only at long1 short1
    simp at long1
    work_out
    refine spec_bind (writes_c w1 short1) ?_
    rintro ⟨result, c', w2⟩ ok2
    cases result with
    | Err e => work_out; exact (spec_ok _).mpr ⟨by simp, fun _ => by have := ok2.2 (by simp); omega⟩
    | Ok u =>
      obtain ⟨-, file2, short2⟩ := ok2.1 rfl
      dsimp only at file2 short2
      work_out
      refine spec_bind (writes_i w2 short2) ?_
      rintro ⟨result, i', w3⟩ ok3
      cases result with
      | Err e => work_out; exact (spec_ok _).mpr ⟨by simp, fun _ => by
        have := ok3.2 (by simp)
        try dsimp only at this
        rw [file2, List.length_append] at this
        omega⟩
      | Ok u =>
        obtain ⟨-, file3, short3⟩ := ok3.1 rfl
        dsimp only at file3 short3
        work_out
        refine spec_bind (writes_a w3 short3) ?_
        rintro ⟨result, a', w4⟩ ok4
        cases result with
        | Err e => work_out; exact (spec_ok _).mpr ⟨by simp, fun _ => by
          have := ok4.2 (by simp)
          try dsimp only at this
          rw [file3, file2, List.length_append, List.length_append] at this
          omega⟩
        | Ok u =>
          obtain ⟨-, file4, short4⟩ := ok4.1 rfl
          dsimp only at file4 short4
          work_out
          have is1 := offset_is w1.file short1
          have is2 := offset_is w2.file short2
          have is3 := offset_is w3.file short3
          generalize (UScalar.hcast .I32 (alloc.vec.Vec.len w1.file) : I32) = first at *
          generalize (UScalar.hcast .I32 (alloc.vec.Vec.len w2.file) : I32) = second at *
          generalize (UScalar.hcast .I32 (alloc.vec.Vec.len w3.file) : I32) = third at *
          obtain ⟨h, -, writes_h, reads_h⟩ := Header.good.same
            { magic := MAGIC, version := VERSION, character := first, items := second, aliases := third } trivial
          refine spec_bind (both (Header.adds _ _ (by simp)) (writes_h _ (by simp))) ?_
          rintro ⟨result, h5, w5⟩ ⟨ok5, ok5'⟩
          cases result with
          | Err e => work_out; exact (spec_ok _).mpr ⟨by simp, fun _ => by have := ok5.2 (by simp); simp at this⟩
          | Ok u =>
            obtain ⟨long5, short5⟩ := ok5.1 rfl
            obtain ⟨-, file5, -⟩ := ok5'.1 rfl
            dsimp only at long5 short5 file5
            simp at long5 file5
            have long : h.length = 20 := by rw [← file5]; exact long5
            have long4 : 20 ≤ w4.file.val.length := by rw [file4, file3, file2]; simp; omega
            work_out
            refine spec_bind (alloc.vec.Vec.index_mut_RangeTo_spec w4.file { «end» := alloc.vec.Vec.len w5.file }
              (by simp; omega)) ?_
            rintro ⟨s, back⟩ ⟨-, there, puts⟩
            dsimp only at there puts
            work_out
            refine spec_bind (core.slice.Slice.copy_from_slice.step_spec _ s _ (by simp at there ⊢; omega)) ?_
            rintro s' rfl
            work_out
            refine (spec_ok _).mpr ⟨fun file is => ?_, fun h => absurd rfl (h _)⟩
            injection is with is
            subst is
            have all : (back (alloc.vec.Vec.deref w5.file)).val = h ++ (c ++ (i ++ a)) := by
              rw [puts, deref_val, file4, file3, file2, file5, List.append_assoc, List.append_assoc,
                set_first _ _ _ (long1.trans long.symm)]
            refine ⟨h, c, i, a, first, second, third, all, ?_, long, ?_, ?_, ?_, fun s => reads_h s trivial,
              reads_c, reads_i, reads_a⟩
            · rw [all]
              rw [file4, file3, file2] at short4
              simp at short4 ⊢
              omega
            · rw [is1, long1]; rfl
            · rw [is2, file2]; simp [long1]
            · rw [is3, file3, file2]; simp [long1]; omega

theorem write_answers (save : Save) (valid : Save.Valid save) : write.write save ⦃ _ => True ⦄ :=
  spec_mono (write_spec save valid) fun _ _ => trivial

theorem write.has_a_file : HasAFile := by
  intro save valid items effects
  obtain ⟨answer, is, -, full⟩ := savefile.answer (write_spec save valid)
  cases answer with
  | Ok file => exact ⟨file, is⟩
  | Err e =>
    have := full (by simp)
    omega

end savefile
