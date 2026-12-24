import Claims.Read
import Proofs.Around
open Aeneas Aeneas.Std Result WP

/-! All of the reader together. -/

namespace savefile.read

/-- What is read keeps the rules, and if there is nothing to say then it is written as this file. -/
theorem read_spec (file : Slice U8) : read.read file ⦃ x => ∀ save notes, x = .Ok (save, notes) →
    Save.Valid save ∧
    (notes.val = [] → ∃ again, write.write save = ok (.Ok again) ∧ again.val = file.val) ⦄ := by
  unfold read.read read.Reader.new note.At.start read.Reader.damage
  rw [longest]
  work_out
  by_cases long : Slice.len file > 16777216#usize
  · simp only [long, ite_true]
    exact (spec_ok _).mpr (by simp)
  · simp only [long, ite_false]
    have short : file.val.length ≤ 16777216 := by simp at long; scalar_tac
    refine spec_bind (header_safe _ (by simp [read.Reader.Fine, read.Reader.left]; omega)) ?_
    rintro ⟨result, r1⟩ ⟨near, less⟩
    have file1 : r1.file = file := near.1
    have notes1 : r1.notes.val.length ≤ 2 ^ 26 := by
      have := near.2
      simp [read.Reader.left] at this
      omega
    cases result with
    | Err e => work_out; exact (spec_ok _).mpr (by simp)
    | Ok header =>
      have some : 0 < file.val.length := by
        have := less _ rfl
        simp [read.Reader.left] at this
        omega
      obtain ⟨s, default, valid, -⟩ := Save.default
      work_out
      rw [default]
      work_out
      refine spec_bind (parts_safe r1 header s valid (by rw [file1]; exact short) notes1) ?_
      rintro ⟨result, r2, s'⟩ ⟨notes2, ok2⟩
      dsimp only at notes2 ok2
      cases result with
      | Err e => work_out; exact (spec_ok _).mpr (by simp)
      | Ok parts =>
        have valid := ok2 _ rfl
        work_out
        refine spec_bind (in_order_safe parts) ?_
        intro parts' _
        refine spec_bind (not_read_safe parts' _ r2.notes notes2) ?_
        intro notes _
        simp only [alloc.vec.Vec.is_empty]
        work_out
        split
        · rename_i none
          refine spec_bind (unusual_spec file s' parts' notes valid (by simpa using none) some) ?_
          rintro notes' ⟨-, exact'⟩
          refine (spec_ok _).mpr fun save notes is => ?_
          simp only [core.result.Result.Ok.injEq, Prod.mk.injEq] at is
          obtain ⟨rfl, rfl⟩ := is
          exact ⟨valid, exact'⟩
        · rename_i some'
          refine (spec_ok _).mpr fun save notes is => ?_
          simp only [core.result.Result.Ok.injEq, Prod.mk.injEq] at is
          obtain ⟨rfl, rfl⟩ := is
          exact ⟨valid, fun none => absurd (by simp [none]) some'⟩

theorem always_answers : AlwaysAnswers := by
  intro file
  obtain ⟨a, is, -⟩ := answer (read_spec file)
  exact ⟨a, is⟩

theorem gives_a_whole_save : GivesAWholeSave := by
  intro file save notes is
  have h := read_spec file
  rw [is] at h
  exact ((spec_ok _).mp h _ _ rfl).1

theorem exact_is_the_same_file : ExactIsTheSameFile := by
  intro file save notes is none
  have h := read_spec file
  rw [is] at h
  exact ((spec_ok _).mp h _ _ rfl).2 none

end savefile.read
