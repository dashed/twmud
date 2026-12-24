import Proofs.New
import Proofs.Written
open Aeneas Aeneas.Std Result WP

/-! The code that reads the aliases into a copy, and forgets the copy. Nothing panics, and there is nothing
wrong with the file. But whoever has an alias comes back without it. -/

namespace savefile.write

/-- If there is a result, then this is so. -/
private def Only {α : Type} (m : Result α) (so : α → Prop) : Prop := ∀ x, m = ok x → so x

private theorem Only.ok {α : Type} {x : α} {so : α → Prop} (h : so x) : Only (ok x) so := by
  intro y is
  simp only [ok.injEq] at is
  rwa [← is]

private theorem Only.next {α β : Type} {m : Result α} {f : α → Result β} {so : α → Prop} {so' : β → Prop}
    (h : Only m so) (h' : ∀ x, so x → Only (f x) so') : Only (Std.bind m f) so' := by
  intro y is
  induction m using Result.cases with
  | ret r => exact h' r (h r rfl) y (by simpa using is)
  | vis e k => simp at is
  | div => simp at is

private theorem any {α : Type} (m : Result α) : Only m fun _ => True := fun _ _ => trivial

private theorem forgotten (from' : read.Reader) (header : Header) (save : Save) :
    Only (read.parts from' header save) fun x => x.2.2.aliases = save.aliases := by
  unfold read.parts
  refine (any _).next ?_
  rintro ⟨result, r1, c⟩ -
  cases result with
  | Err e => work_out; exact .ok rfl
  | Ok s1 =>
    work_out
    refine (any _).next ?_
    rintro ⟨result, r2, i⟩ -
    cases result with
    | Err e => work_out; exact .ok rfl
    | Ok s2 =>
      work_out
      refine (any _).next ?_
      intro copy _
      refine (any _).next ?_
      rintro ⟨result, r3, a⟩ -
      cases result with
      | Err e => work_out; exact .ok rfl
      | Ok s3 => work_out; exact .ok rfl

private theorem none_comes_back (file : Slice U8) :
    Only (read.read file) fun x => ∀ save notes, x = .Ok (save, notes) → save.aliases.val = [] := by
  obtain ⟨new, default, -, -, -, none⟩ := Save.default
  unfold read.read read.Reader.new note.At.start
  rw [longest]
  work_out
  split
  · exact (any _).next fun _ _ => .ok (by simp)
  · refine (any _).next ?_
    rintro ⟨result, r1⟩ -
    cases result with
    | Err e => work_out; exact .ok (by simp)
    | Ok header =>
      work_out
      rw [default]
      work_out
      refine (forgotten _ _ _).next ?_
      rintro ⟨result, r2, save⟩ is
      dsimp only at is
      cases result with
      | Err e => work_out; exact .ok (by simp)
      | Ok parts =>
        work_out
        refine (any _).next fun parts _ => (any _).next fun notes _ => (any _).next fun empty _ => ?_
        have it (notes : alloc.vec.Vec note.Note) : Only
            (ok (.Ok (save, notes)) : Result (core.result.Result (Save × alloc.vec.Vec note.Note) note.Damage))
            fun x => ∀ save notes, x = .Ok (save, notes) → save.aliases.val = [] := .ok fun s v h => by
          injection h with h
          injection h with h
          rw [← h, is, none]
        split
        · exact (any _).next fun notes _ => it notes
        · exact it notes

theorem a_part_that_is_forgotten_is_noticed : ¬ ComesBackAsItWas := by
  intro claim
  obtain ⟨new, -, valid, ⟨-, effects⟩, items, -⟩ := Save.default
  let one : record.Alias := { word := .from [97#u8] (by scalar_tac), line := .from [98#u8] (by scalar_tac) }
  let save : Save := { new with aliases := .from [one] (by scalar_tac) }
  have valid : Save.Valid save := by
    refine ⟨valid.1, valid.2.1, by simp [save], ?_⟩
    simp [save, one, Alias.Valid, Fits]
  obtain ⟨file, is⟩ := write.has_a_file save valid (by simp [save, items]) (by simp [save, effects])
  obtain ⟨answer, is', back⟩ := claim save valid
  rw [is] at is'
  simp only [ok.injEq] at is'
  have := none_comes_back _ _ (back file is'.symm) _ _ rfl
  simp [save] at this

end savefile.write
