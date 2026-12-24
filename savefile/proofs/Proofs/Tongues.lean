import Proofs.Numbers
open Aeneas Aeneas.Std Result WP

/-! The tongues: the file says how many there are, and has one more than the 20 that anybody can know. -/

namespace savefile

theorem Tongues.in_file : record.Tongues.IN_FILE = ok 21#usize := by
  simp only [record.Tongues.IN_FILE, record.Tongues.ALL]
  obtain ⟨x, h, is⟩ := answer (Usize.add_spec (x := 20#usize) (y := 1#usize) (by simp; scalar_tac))
  rw [h]
  congr 1
  exact UScalar.eq_of_val_eq (by simp [is])

/-- The first of them, as a slice, and with others in their place. -/
theorem Tongues.first (t : record.Tongues) (known : Usize) (small : known.val ≤ 20) :
    core.array.Array.index_mut (core.ops.index.IndexMutSlice
      (core.slice.index.SliceIndexRangeToUsizeSlice Std.U8)) t { «end» := known } ⦃ x =>
      x.1.val = t.val.take known.val ∧ x.1.val.length = known.val ∧
      ∀ s', (x.2 s').val = t.val.setSlice! 0 s'.val ⦄ := by
  refine spec_mono (Array.index_mut_SliceIndexRangeToUsizeSlice t { «end» := known } (by scalar_tac)) ?_
  rintro ⟨s, back⟩ ⟨its, long, h⟩
  exact ⟨by simpa [List.slice] using its, by simpa using long, h⟩

theorem Tongues.known (count : Usize) :
    (if count < record.Tongues.ALL then ok count else ok record.Tongues.ALL) ⦃ k =>
      k.val = min count.val 20 ⦄ := by
  simp only [record.Tongues.ALL]
  split
  · exact (spec_ok _).mpr (by scalar_tac)
  · refine (spec_ok _).mpr ?_
    have : (20#usize).val = 20 := by simp
    scalar_tac

theorem Tongues.safe : Safe record.Tongues.Insts.SavefilePassPart Any := by
  intro t r _ fine
  simp only [record.Tongues.Insts.SavefilePassPart.pass, read.Reader.Insts.SavefilePassPassDamageAt.here,
    Tongues.in_file]
  work_out
  refine spec_bind (I32.reads _ r) ?_
  rintro ⟨result, count, r'⟩ (⟨there, after, h⟩ | ⟨-, h, d, h'⟩)
  · dsimp only at h there after ⊢
    subst h
    have left := after.left_eq there
    work_out
    by_cases below : count < 0#i32
    · simp only [below, ite_true, read.Reader.Insts.SavefilePassPassDamageAt.below_none]
      work_out
      exact (spec_ok _).mpr ⟨after.to, by simp⟩
    · simp only [below, ite_false]
      generalize IScalar.hcast .Usize count = count
      refine spec_bind (Tongues.known count) ?_
      intro known hk
      refine spec_bind (Tongues.first t known (by omega)) ?_
      rintro ⟨s, back⟩ ⟨-, long, -⟩
      dsimp only at long ⊢
      refine spec_bind (read.Reader.bytes_spec r' s) ?_
      rintro ⟨result, r2, s'⟩ (⟨-, after2, h, -⟩ | ⟨-, h, d, h'⟩)
      · dsimp only at after2 h ⊢
        subst h
        have to2 := after2.to
        work_out
        simp only [record.Tongues.ALL]
        step as ⟨one, h1⟩
        have h1 : one.val = 1 := by simpa using h1
        refine spec_bind (alloc.vec.from_elem_global_spec _ _ _ rfl) ?_
        rintro others -
        step as ⟨more, hm⟩
        refine spec_bind (read.Reader.run_spec r2 more others) ?_
        rintro ⟨result, r3, others'⟩ (⟨there3, after3, h, its⟩ | ⟨-, h, d, h'⟩)
        · dsimp only at there3 after3 h its ⊢
          subst h
          have to3 := after3.to
          have l2 := to2.2
          have l3 := to3.2
          have room : r3.left < 2 ^ 31 := by
            have : r.left ≤ 2 ^ 31 := fine
            simp at left
            omega
          have file : r3.file = r.file := to3.1.trans (to2.1.trans after.to.1)
          work_out
          by_cases other : count = 21#usize
          · subst other
            have : more.val = 1 := by simp at hk hm; omega
            have long' : others'.val.length = 1 := by
              rw [its, List.length_take, List.length_drop]
              omega
            simp only [bne_self_eq_false, Bool.false_eq_true, ite_false]
            refine spec_bind (alloc.vec.Vec.index_usize_spec others' 0#usize (by simp [long'])) ?_
            rintro last -
            split
            · refine spec_bind (read.Reader.change_spec r3 r2.at note.Change.NoTongue room) ?_
              rintro r4 ⟨file4, left4⟩
              exact (spec_ok _).mpr ⟨⟨file4.trans file, by simp at left; dsimp only; omega⟩,
                fun _ => by simp at left; dsimp only; omega⟩
            · exact (spec_ok _).mpr ⟨⟨file, by simp at left; dsimp only; omega⟩,
                fun _ => by simp at left; dsimp only; omega⟩
          · simp only [bne_iff_ne, ne_eq, other, not_false_eq_true, ite_true]
            refine spec_bind (read.Reader.change_spec r3 r.at (note.Change.Tongues count) room) ?_
            rintro r4 ⟨file4, left4⟩
            exact (spec_ok _).mpr ⟨⟨file4.trans file, by simp at left; dsimp only; omega⟩,
              fun _ => by simp at left; dsimp only; omega⟩
        · dsimp only at h h' ⊢
          subst h h'
          work_out
          exact (spec_ok _).mpr ⟨after.to.trans to2, by simp⟩
      · dsimp only at h h' ⊢
        subst h h'
        work_out
        exact (spec_ok _).mpr ⟨after.to, by simp⟩
  · dsimp only at h h' ⊢
    subst h h'
    work_out
    simp [read.Reader.To.refl]

theorem Tongues.count : (UScalar.hcast .I32 21#usize) = 21#i32 := by
  apply IScalar.eq_of_val_eq
  rw [UScalar.hcast_val_eq]
  decide

/-- These bytes are written, and they are read as the same tongues. -/
theorem Tongues.same (t : record.Tongues) {count : List U8} (writes : Writes I32.Insts.SavefilePassPart 21#i32 count)
    (reads : ∀ s, Any s → Reads I32.Insts.SavefilePassPart s 21#i32 count) :
    Writes record.Tongues.Insts.SavefilePassPart t (count ++ t.val ++ [0#u8]) ∧
      ∀ s, Any s → Reads record.Tongues.Insts.SavefilePassPart s t (count ++ t.val ++ [0#u8]) := by
  have below : ¬ (21#i32 < 0#i32) := by decide
  have again : IScalar.hcast .Usize 21#i32 = 21#usize := by
    apply UScalar.eq_of_val_eq
    rcases System.Platform.numBits_eq with h | h <;> simp [h]
  have all : t.val.length = 20 := by have := t.property; simpa using this
  refine ⟨fun w short => ?_, fun s _ r has => ?_⟩
  · simp only [record.Tongues.Insts.SavefilePassPart.pass,
      write.Writer.Insts.SavefilePassPassTooLongTuple.here, Tongues.in_file]
    work_out
    rw [Tongues.count]
    refine spec_bind (writes w short) ?_
    rintro ⟨result, count', w1⟩ h
    cases result with
    | Err e => no_room h.2
    | Ok u =>
      obtain ⟨its, file1, short1⟩ := h.1 rfl
      dsimp only at its file1 short1
      subst its
      work_out
      simp only [below, ite_false, again]
      refine spec_bind (Tongues.known 21#usize) ?_
      intro known hk
      have hk : known.val = 20 := by simpa using hk
      refine spec_bind (Tongues.first t known (by omega)) ?_
      rintro ⟨s, back⟩ ⟨its, -, hb⟩
      dsimp only at its hb ⊢
      have its : s.val = t.val := by rw [its, hk]; exact List.take_of_length_le (by omega)
      refine spec_bind (write.Writer.bytes_spec w1 s short1) ?_
      rintro ⟨result, w2, s'⟩ ⟨h, ok2, full2⟩
      dsimp only at h ok2 full2
      subst h
      have whole : back s' = t := by
        rw [Array.eq_iff, hb, its]
        simp [List.setSlice!]
      cases result with
      | Err e => no_room full2 as_in file1, its
      | Ok u =>
        obtain ⟨file2, short2⟩ := ok2 rfl
        work_out
        simp only [record.Tongues.ALL]
        step as ⟨one, h1⟩
        have h1 : one.val = 1 := by simpa using h1
        refine spec_bind (alloc.vec.from_elem_global_spec _ _ _ rfl) ?_
        rintro others ⟨ho, -⟩
        rw [h1] at ho
        step as ⟨more, hm⟩
        have hm : more.val = 1 := by omega
        refine spec_bind (write.Writer.run_spec w2 more others (by rw [ho, hm]; simp) short2) ?_
        rintro ⟨result, w3, others'⟩ ⟨h, ok3, full3⟩
        dsimp only at h ok3 full3
        subst h
        cases result with
        | Err e =>
          have ho' : others'.val.length = 1 := by rw [ho]; simp
          no_room full3 as_in file2, file1, its, ho'
        | Ok u =>
          obtain ⟨file3, short3⟩ := ok3 rfl
          work_out
          simp only [bne_self_eq_false, Bool.false_eq_true, ite_false]
          refine spec_bind (alloc.vec.Vec.index_usize_spec others' 0#usize (by simp [ho])) ?_
          intro last hl
          have hl : last = 0#u8 := by rw [hl]; simp [ho]
          subst hl
          simp only [bne_self_eq_false, Bool.false_eq_true, ite_false]
          refine (spec_ok _).mpr ⟨fun _ => ⟨whole, ?_, short3⟩, by simp⟩
          rw [file3, file2, file1, its, ho]
          simp
  · simp only [record.Tongues.Insts.SavefilePassPart.pass, read.Reader.Insts.SavefilePassPassDamageAt.here,
      Tongues.in_file]
    work_out
    refine spec_bind (reads _ trivial r has.first.first) ?_
    rintro ⟨result, count', r1⟩ ⟨h, h', after1⟩
    dsimp only at h h' after1
    subst h h'
    have has1 : r1.Has (t.val ++ [0#u8]) := by
      rw [List.append_assoc] at has
      exact has.next after1
    work_out
    simp only [below, ite_false, again]
    refine spec_bind (Tongues.known 21#usize) ?_
    intro known hk
    have hk : known.val = 20 := by simpa using hk
    refine spec_bind (Tongues.first s known (by omega)) ?_
    rintro ⟨s1, back⟩ ⟨-, long, hb⟩
    dsimp only at long hb ⊢
    have long : s1.val.length = t.val.length := by omega
    have is1 := has1.first.is
    refine spec_bind (read.Reader.bytes_spec r1 s1) ?_
    rw [long]
    rintro ⟨result, r2, s'⟩ (⟨-, after2, h, file⟩ | ⟨far, -⟩)
    · dsimp only at h after2 file ⊢
      subst h
      rw [is1.2] at file
      have has2 : r2.Has [0#u8] := has1.next after2
      have is2 := has2.is
      have whole : back s' = t := by
        have : s.val.length = 20 := by have := s.property; simpa using this
        rw [Array.eq_iff, hb, file]
        simp [List.setSlice!, all, this]
      work_out
      simp only [record.Tongues.ALL]
      step as ⟨one, h1⟩
      refine spec_bind (alloc.vec.from_elem_global_spec _ _ _ rfl) ?_
      rintro others -
      step as ⟨more, hm⟩
      have hm : more.val = 1 := by omega
      refine spec_bind (read.Reader.run_spec r2 more others) ?_
      rw [hm]
      rintro ⟨result, r3, others'⟩ (⟨-, after3, h, file'⟩ | ⟨far, -⟩)
      · dsimp only at h after3 file' ⊢
        subst h
        have file' : others'.val = [0#u8] := file'.trans is2.2
        work_out
        simp only [bne_self_eq_false, Bool.false_eq_true, ite_false]
        refine spec_bind (alloc.vec.Vec.index_usize_spec others' 0#usize (by simp [file'])) ?_
        intro last hl
        have hl : last = 0#u8 := by rw [hl]; simp [file']
        subst hl
        simp only [bne_self_eq_false, Bool.false_eq_true, ite_false]
        refine (spec_ok _).mpr ⟨rfl, whole, ?_⟩
        have := (after1.trans after2).trans after3
        simpa [List.length_append] using this
      · have := is2.1
        simp at this
        omega
    · have := is1.1
      omega

theorem Tongues.good : Good record.Tongues.Insts.SavefilePassPart Any Any fun _ => 25 :=
  ⟨Tongues.safe, fun t _ => by
    obtain ⟨count, few, writes, reads⟩ := I32.good.same 21#i32 trivial
    have : t.val.length = 20 := by have := t.property; simpa using this
    exact ⟨_, by simp only [List.length_append, List.length_singleton]; omega, Tongues.same t writes reads⟩⟩

end savefile
