import Proofs.Copies
import Proofs.Header
import Proofs.New
import Proofs.Tongues
open Aeneas Aeneas.Std Result WP

/-! The code that says of each long text that it has 255 bytes. A name of 256 ends the server, as the
writer looks whether what it is told is so. Without that there would be a file that nobody can read. -/

namespace savefile.write

private theorem a_text (l : List U8) (h : l.length ≤ Usize.max) : (alloc.vec.Vec.from l h).val = l := by simp

/-- There is no result. -/
private def Ends {α : Type} (m : Result α) : Prop := ∀ x, m ≠ ok x

private theorem Ends.first {α β : Type} {m : Result α} {f : α → Result β} (h : Ends m) : Ends (Std.bind m f) := by
  intro y is
  induction m using Result.cases with
  | ret r => exact h r rfl
  | vis e k => simp at is
  | div => simp at is

private theorem ends_next {α β : Type} {m : Result α} {f : α → Result β} {so : α → Prop} (h : m ⦃ so ⦄)
    (h' : ∀ x, so x → Ends (f x)) : Ends (Std.bind m f) := by
  obtain ⟨x, is, hx⟩ := savefile.answer h
  rw [is]
  simpa using h' x hx

/-- Where there is so much room, a part is written. -/
private theorem written {T : Type} {I : pass.Part T} {t : T} {From : T → Prop} {set : T → T} {most : Nat}
    (same : Same I t set From most) (few : most ≤ 1000) (w : Writer) (so_far : Nat) (small : so_far ≤ 100000)
    (short : w.file.val.length ≤ so_far) : I.pass writing t w ⦃ x => x.1 = .Ok () ∧ x.2.1 = t ∧
      x.2.2.file.val.length ≤ so_far + 1000 ⦄ := by
  obtain ⟨bytes, long, writes, -⟩ := same
  refine spec_mono (writes w (by omega)) ?_
  rintro ⟨r, t', w'⟩ ⟨ok', full⟩
  dsimp only at ok' full ⊢
  by_cases h : r = .Ok ()
  · obtain ⟨is, file, -⟩ := ok' h
    exact ⟨h, is, by rw [file, List.length_append]; omega⟩
  · have := full h
    omega

private theorem the_name (t : text.Bounded 4095#usize) (long : t.val.length = 256) (w : Writer)
    (short : w.file.val.length ≤ 3000) : Ends (text.Bounded4095.Insts.SavefilePassPart.pass writing t w) := by
  unfold text.Bounded4095.Insts.SavefilePassPart.pass text.Bounded.as_bytes
  work_out
  refine ends_next (length_byte_spec _) ?_
  intro byte value
  obtain rfl : byte = 255#u8 := UScalar.eq_of_val_eq (by rw [value]; simp [long])
  refine ends_next (written (U8.good.same 255#u8 trivial) (by simp) w 3000 (by simp) short) ?_
  rintro ⟨r1, x1, w1⟩ ⟨rfl, rfl, short1⟩
  dsimp only at short1
  have follows : (255#u8 = pass.LENGTH_FOLLOWS) = True := by simp [pass.LENGTH_FOLLOWS]
  work_out
  simp only [follows, ite_true]
  refine ends_next (written (U16.good.same _ trivial) (by simp) w1 4000 (by simp) short1) ?_
  rintro ⟨r2, x2, w2⟩ ⟨rfl, rfl, short2⟩
  work_out
  obtain ⟨n, h, said⟩ : ∃ n, core.convert.IntoFrom.into core.convert.FromUsizeU16
      (core.convert.num.FromU16U8.from 255#u8) = ok n ∧ n.val = 255 := by
    refine ⟨_, rfl, ?_⟩
    simp
  rw [h]
  work_out
  unfold pass.bounded text.Bounded.as_bytes
  simp only [Writer.Insts.SavefilePassPassTooLongTuple.here, Writer.Insts.SavefilePassPassTooLongTuple.run]
  work_out
  refine ends_next (so := fun old => old.val = t.val) ?_ ?_
  · step as ⟨old, ho⟩
    simpa using (congrArg (fun s : Slice U8 => s.val) ho).symm
  intro old is
  have wrong : ¬ n = alloc.vec.Vec.len old := by
    intro h
    have := congrArg UScalar.val h
    simp [said, is, long] at this
  simp only [wrong, massert, ite_false]
  intro x h
  simp at h

private theorem no_file (save : Save) (long : save.character.names.name.val.length = 256) :
    Ends (write.write save) := by
  unfold write.write Writer.Insts.CoreDefaultDefault.default Header.Insts.CoreDefaultDefault.default
    alloc.vec.Vec.Insts.CoreDefaultDefault.default
  simp only [Save.clone, Writer.offset]
  work_out
  refine ends_next (written (Header.good.same _ trivial) (by simp) _ 0 (by simp) (by simp)) ?_
  rintro ⟨r1, h, w1⟩ ⟨rfl, -, short1⟩
  dsimp only at short1
  work_out
  refine Ends.first ?_
  unfold record.Character.Insts.SavefilePassPart.pass
  simp only [pass.then, Writer.Insts.SavefilePassPassTooLongTuple.next]
  work_out
  refine ends_next (written (Tongues.good.same _ trivial) (by simp) w1 1000 (by simp) short1) ?_
  rintro ⟨r2, x2, w2⟩ ⟨rfl, -, short2⟩
  dsimp only at short2
  work_out
  refine ends_next (written (I32.good.same _ trivial) (by simp) w2 2000 (by simp) short2) ?_
  rintro ⟨r3, x3, w3⟩ ⟨rfl, -, short3⟩
  dsimp only at short3
  work_out
  refine Ends.first ?_
  unfold record.Names.Insts.SavefilePassPart.pass
  simp only [pass.then, Writer.Insts.SavefilePassPassTooLongTuple.next]
  work_out
  exact Ends.first (the_name _ long w3 short3)

theorem a_length_that_is_forgotten_is_noticed : ¬ HasAFile := by
  intro claim
  obtain ⟨new, -, valid, ⟨-, effects⟩, items, -⟩ := Save.default
  let called : text.Bounded 4095#usize := .from (List.replicate 256 97#u8) (by rw [List.length_replicate]; scalar_tac)
  have is : called.val = List.replicate 256 97#u8 := a_text _ _
  let save : Save := { new with character := { new.character with names := { new.character.names with «name» := called } } }
  have fits : Fits 4095 called.val := by
    rw [is]
    exact ⟨by rw [List.length_replicate]; decide, fun b h => by rw [List.eq_of_mem_replicate h]; decide⟩
  obtain ⟨⟨⟨-, others⟩, rest⟩, more⟩ := valid
  obtain ⟨file, h⟩ := claim save ⟨⟨⟨fits, others⟩, rest⟩, more⟩ (by simp [save, items]) (by simp [save, effects])
  exact no_file save (by simp only [save, is, List.length_replicate]) _ h

end savefile.write
