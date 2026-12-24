import Claims.Read
import Proofs.Around
open Aeneas Aeneas.Std Result WP

/-! All of it together. -/

namespace savefile.read

theorem always_answers : AlwaysAnswers := by
  intro file
  suffices h : read.read file ⦃ _ => True ⦄ by
    obtain ⟨a, is, -⟩ := answer h
    exact ⟨a, is⟩
  unfold read.read read.Reader.new note.At.start read.Reader.damage
  rw [longest]
  work_out
  by_cases long : Slice.len file > 16777216#usize
  · simp only [long, ite_true]
    exact (spec_ok _).mpr trivial
  · simp only [long, ite_false]
    have short : file.val.length ≤ 16777216 := by simp at long; scalar_tac
    refine spec_bind (header_safe _ (by simp [read.Reader.Fine, read.Reader.left]; omega)) ?_
    rintro ⟨result, r1⟩ near
    have file1 : r1.file = file := near.1
    have notes1 : r1.notes.val.length ≤ 2 ^ 26 := by
      have := near.2
      simp [read.Reader.left] at this
      omega
    cases result with
    | Err e => work_out; exact (spec_ok _).mpr trivial
    | Ok header =>
      obtain ⟨s, default, valid⟩ := Save.default
      work_out
      rw [default]
      work_out
      refine spec_bind (parts_safe r1 header s valid (by rw [file1]; exact short) notes1) ?_
      rintro ⟨result, r2, s'⟩ ⟨notes2, ok2⟩
      dsimp only at notes2 ok2
      cases result with
      | Err e => work_out; exact (spec_ok _).mpr trivial
      | Ok parts =>
        work_out
        refine spec_bind (in_order_safe parts) ?_
        intro parts' _
        refine spec_bind (not_read_safe parts' _ r2.notes notes2) ?_
        intro notes _
        simp only [alloc.vec.Vec.is_empty]
        work_out
        split
        · rename_i none
          refine spec_bind (unusual_safe file s' parts' notes (ok2 _ rfl) (by simpa using none)) ?_
          intro notes' _
          exact (spec_ok _).mpr trivial
        · exact (spec_ok _).mpr trivial

end savefile.read
