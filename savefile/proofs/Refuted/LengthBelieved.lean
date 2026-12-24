import Claims.Read
import Proofs.Answer
open Aeneas Aeneas.Std Result WP

/-! The code that does not look whether the file has as many bytes as are wanted. All that is read goes
through the same function, with a length that the program knows or that the file says. The shortest file
to show it is the empty one, which has not even the first 4 bytes. -/

namespace savefile.read

theorem a_length_that_is_believed_is_noticed : ¬ AlwaysAnswers := by
  intro claim
  obtain ⟨answer, is⟩ := claim (.from [] (by simp))
  have taken (r : Reader) (empty : r.file.val = []) (start : r.at.offset = 0#usize) :
      r.take 4#usize = fail .panic := by
    unfold Reader.take end_of
    obtain ⟨four, h, is⟩ := savefile.answer (Usize.add_spec (x := 0#usize) (y := 4#usize) (by simp; scalar_tac))
    have : four.val = 4 := by simpa using is
    simp [start, h, core.slice.index.Slice.index, core.slice.index.SliceIndexRangeUsizeSlice.index, empty, this]
  have : read.read (.from [] (by simp)) = fail .panic := by
    unfold read.read Reader.new note.At.start
    rw [longest]
    work_out
    unfold read.header
    have four (a : Array U8 4#usize) : Slice.len (Array.to_slice a) = 4#usize := UScalar.eq_of_val_eq (by simp)
    simp only [Header.Insts.CoreDefaultDefault.default, Header.Insts.SavefilePassPart.pass, pass.then,
      U32.Insts.SavefilePassPart.pass, Reader.Insts.SavefilePassPassDamageAt.next,
      Reader.Insts.SavefilePassPassDamageAt.bytes, Array.to_slice_mut]
    work_out
    rw [four, taken _ (by simp) rfl]
    simp
  have never : (fail .panic : Result (core.result.Result (Save × alloc.vec.Vec note.Note) note.Damage)) ⦃ _ =>
      True ⦄ := by
    rw [← this, is]
    simp
  simp at never

end savefile.read
