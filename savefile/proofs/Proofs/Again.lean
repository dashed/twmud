import Proofs.Read
open Aeneas Aeneas.Std Result WP

/-! What we write is read as it was: the header says where each part is, the parts are in a row, so
nothing is left over, and there is nothing to say of any of them. -/

namespace savefile

/-- The parts of a file are one after the other, with these ends. -/
structure InARow (parts : Array read.Stretch 4#usize) (ends : Nat → Nat) : Prop where
  start : ∀ n, ∀ h : n < 4, (parts.val[n]'(by simpa using h)).start.val = ends n
  last : ∀ n, ∀ h : n < 4, (parts.val[n]'(by simpa using h)).end.val = ends (n + 1)
  on : ∀ n, ends n ≤ ends (n + 1)

theorem in_order_same (parts : Array read.Stretch 4#usize) (ends : Nat → Nat) (row : InARow parts ends) :
    read.in_order parts ⦃ p => p = parts ⦄ := by
  have round : read.in_order_loop0_loop0 parts 0#usize ⦃ p => p = parts ⦄ := by
    unfold read.in_order_loop0_loop0
    apply loop.spec_decr_nat (measure := fun (_, n) => 3 - n.val) (inv := fun (p, _) => p = parts)
    · rintro ⟨p, n⟩ is
      dsimp only at is
      subst is
      dsimp only
      unfold read.in_order_loop0_loop0.body
      by_cases h : n < 3#usize
      · simp only [h, ite_true]
        have h : n.val < 3 := by scalar_tac
        step as ⟨i, hi⟩
        refine spec_bind (Array.index_usize_spec p i (by simp; omega)) ?_
        intro s hs
        refine spec_bind (Array.index_usize_spec p n (by simp; omega)) ?_
        intro s1 hs1
        have : ¬ s.start < s1.start := by
          have a := row.start i.val (by omega)
          have b := row.start n.val (by omega)
          have c := row.on n.val
          simp only [hi] at hs a
          simp_all
          try scalar_tac
        simp only [this, ite_false]
        work_out
        exact (spec_ok _).mpr (by dsimp only; exact ⟨rfl, by omega⟩)
      · simp only [h, ite_false]
        exact (spec_ok _).mpr rfl
    · rfl
  unfold read.in_order read.in_order_loop0
  apply loop.spec_decr_nat (measure := fun (_, n) => (3 - n.val).toNat) (inv := fun (p, _) => p = parts)
  · rintro ⟨p, n⟩ is
    dsimp only at is
    subst is
    dsimp only
    unfold read.in_order_loop0.body
    by_cases h : n < 3#i32
    · simp only [h, ite_true]
      have h : n.val < 3 := by scalar_tac
      refine spec_bind round ?_
      rintro p1 rfl
      step as ⟨i, hi⟩
      omega
    · simp only [h, ite_false]
      exact (spec_ok _).mpr rfl
  · rfl

theorem gap_none (which : note.Section) (last start : Usize) (notes : alloc.vec.Vec note.Note)
    (none : start.val ≤ last.val) : read.gap which last start notes = ok notes := by
  unfold read.gap
  have : ¬ start > last := by scalar_tac
  simp only [this, ite_false]

theorem not_read_none (parts : Array read.Stretch 4#usize) (ends : Nat → Nat) (row : InARow parts ends)
    (first : ends 0 = 0) (size : Usize) (all : ends 4 = size.val) (notes : alloc.vec.Vec note.Note) :
    read.not_read parts size notes ⦃ v => v = notes ⦄ := by
  unfold read.not_read read.not_read_loop
  have to_the_end : loop (fun (notes1, end1, n1) => read.not_read_loop.body parts notes1 end1 n1)
      (notes, 0#usize, 0#usize) ⦃ x => x.1 = notes ∧ x.2.val = ends 4 ⦄ := by
    apply loop.spec_decr_nat (measure := fun (_, _, n) => 4 - n.val)
      (inv := fun (v, last, n) => n.val ≤ 4 ∧ v = notes ∧ last.val = ends n.val)
    · rintro ⟨v, last, n⟩ ⟨small, is, at'⟩
      subst is
      unfold read.not_read_loop.body
      by_cases h : n < 4#usize
      · simp only [h, ite_true]
        have h : n.val < 4 := by scalar_tac
        refine spec_bind (Array.index_usize_spec parts n (by simp; omega)) ?_
        intro part hp
        have a := row.start n.val h
        have b := row.last n.val h
        have c := row.on n.val
        have hp : part = parts.val[n.val]'(by simp; omega) := by
          rw [hp]
        rw [← hp] at a b
        rw [gap_none _ _ _ _ (by omega)]
        work_out
        refine spec_bind (Pₘ := fun l => l.val = ends (n.val + 1)) ?_ ?_
        · split
          · exact (spec_ok _).mpr b
          · exact (spec_ok _).mpr (by scalar_tac)
        · intro last' hl
          step as ⟨n', hn⟩
          exact ⟨by omega, by rw [hn]; exact hl, by omega⟩
      · simp only [h, ite_false]
        have : n.val = 4 := by scalar_tac
        exact (spec_ok _).mpr ⟨rfl, by dsimp only; rw [at', this]⟩
    · exact ⟨by simp, rfl, by simpa using first.symm⟩
  refine spec_bind to_the_end ?_
  rintro ⟨v, last⟩ ⟨is, at'⟩
  dsimp only at is at' ⊢
  subst is
  work_out
  rw [gap_none _ _ _ _ (by omega)]
  exact (spec_ok _).mpr rfl

/-- A part that is where the header says is read as it was. -/
theorem section_reads {T : Type} {I : pass.Part T} {s t : T} {bytes before behind : List U8}
    (reads : Reads I s t bytes) (r : read.Reader) (which : note.Section) (offset : I32)
    (is : r.file.val = before ++ (bytes ++ behind)) (at' : offset.val = before.length) :
    read.Reader.section I r which offset s ⦃ x => x.2.2 = t ∧ x.2.1.file = r.file ∧ x.2.1.notes = r.notes ∧
      ∃ p, x.1 = .Ok p ∧ p.start.val = before.length ∧ p.end.val = before.length + bytes.length ⦄ := by
  have begins : (IScalar.hcast .Usize offset).val = before.length := by
    have small : offset.val < 2 ^ 31 := by scalar_tac
    rcases System.Platform.numBits_eq with h | h <;> simp [IScalar.hcast_val_eq, h, at'] <;> omega
  unfold read.Reader.section note.At.start
  work_out
  generalize IScalar.hcast .Usize offset = offset at *
  refine spec_bind (reads _ ⟨before, behind, by simp [is], by simpa using begins.symm⟩) ?_
  rintro ⟨result, t', r'⟩ ⟨h, h', file, notes, last⟩
  dsimp only at h h' file notes last
  subst h h'
  work_out
  exact (spec_ok _).mpr ⟨rfl, file, notes, _, rfl, begins, by dsimp only; rw [last, begins]⟩

theorem header_reads {h behind : List U8} {first second third : I32} (r : read.Reader)
    (reads : ∀ s, Reads Header.Insts.SavefilePassPart s
      { magic := MAGIC, version := VERSION, character := first, items := second, aliases := third } h)
    (is : r.file.val = h ++ behind) (at' : r.at.offset.val = 0)
    (a : 0 ≤ first.val) (b : 0 ≤ second.val) (c : 0 ≤ third.val) :
    read.header r ⦃ x => x.1 = .Ok
      { magic := MAGIC, version := VERSION, character := first, items := second, aliases := third } ∧
      r.After h.length x.2 ⦄ := by
  have begins (n : Usize) (field : Str) (offset : I32) (h : 0 ≤ offset.val) :
      read.begins n field offset = ok (.Ok ()) := by
    have : ¬ offset < 0#i32 := by scalar_tac
    simp [read.begins, this]
  unfold read.header Header.Insts.CoreDefaultDefault.default
  work_out
  refine spec_bind (reads _ _ ⟨[], behind, by simp [is], by simp [at']⟩) ?_
  rintro ⟨result, x, r'⟩ ⟨h, h', after⟩
  dsimp only at h h' after
  subst h h'
  work_out
  simp [begins, a, b, c, after]

/-- Where the parts of a file begin, and where it ends. -/
def ends (c i a : Nat) : Nat → Nat
  | 0 => 0
  | 1 => 20
  | 2 => 20 + c
  | 3 => 20 + c + i
  | _ => 20 + c + i + a

theorem write.comes_back_as_it_was : ComesBackAsItWas := by
  intro save valid
  obtain ⟨answer, is, of, -⟩ := savefile.answer (write_spec save valid)
  refine ⟨answer, is, ?_⟩
  rintro file rfl
  obtain ⟨h, c, i, a, first, second, third, all, short, long, is1, is2, is3, reads_h, reads_c, reads_i, reads_a⟩ :=
    of file rfl
  have all' : (alloc.vec.Vec.deref file).val = h ++ (c ++ (i ++ a)) := by rw [deref_val, all]
  have size : (alloc.vec.Vec.deref file).val.length = 20 + c.length + i.length + a.length := by
    rw [all']; simp; omega
  have whole : ∃ again, write.write save = ok (.Ok again) ∧ again.val = (alloc.vec.Vec.deref file).val :=
    ⟨file, is, by simp⟩
  generalize alloc.vec.Vec.deref file = file' at *
  suffices read.read file' ⦃ x => x = .Ok (save, alloc.vec.Vec.new note.Note) ⦄ by
    obtain ⟨x, h, rfl⟩ := savefile.answer this
    exact h
  have small : file'.val.length ≤ 16777216 := by rw [all', ← all]; exact short
  unfold read.read read.Reader.new note.At.start
  rw [longest]
  work_out
  have : ¬ Slice.len file' > 16777216#usize := by simp; scalar_tac
  simp only [this, ite_false]
  refine spec_bind (header_reads _ reads_h all' (by simp) (by omega) (by omega) (by omega)) ?_
  rintro ⟨result, r1⟩ ⟨h', file1, notes1, at1⟩
  dsimp only at h' file1 notes1 at1
  subst h'
  obtain ⟨s, default, -, from_c, from_i, from_a⟩ := Save.default
  work_out
  rw [default]
  work_out
  unfold read.parts
  simp only [Std.bind_assoc]
  refine spec_bind (section_reads (before := h) (behind := i ++ a) (reads_c _ from_c) r1 _ _
    (by rw [file1, all']) (by omega)) ?_
  rintro ⟨result, r2, c'⟩ ⟨h', file2, notes2, p1, h'', start1, end1⟩
  dsimp only at h' file2 notes2 h''
  subst h' h''
  work_out
  simp only [Std.bind_assoc]
  refine spec_bind (section_reads (before := h ++ c) (behind := a) (reads_i _ from_i) r2 _ _
    (by rw [file2, file1, all']; simp) (by simp; omega)) ?_
  rintro ⟨result, r3, i'⟩ ⟨h', file3, notes3, p2, h'', start2, end2⟩
  dsimp only at h' file3 notes3 h''
  subst h' h''
  work_out
  simp only [Std.bind_assoc]
  refine spec_bind (section_reads (before := h ++ c ++ i) (behind := []) (reads_a _ from_a) r3 _ _
    (by rw [file3, file2, file1, all']; simp) (by simp; omega)) ?_
  rintro ⟨result, r4, a'⟩ ⟨h', file4, notes4, p3, h'', start3, end3⟩
  dsimp only at h' file4 notes4 h''
  subst h' h''
  work_out
  have row : InARow (Array.make 4#usize [{ «section» := note.Section.Header, start := 0#usize, «end» := r1.at.offset },
      p1, p2, p3])
      (ends c.length i.length a.length) := by
    simp only [List.length_append, long] at start1 end1 start2 end2 start3 end3 at1
    constructor
    · intro n hn
      match n, hn with
      | 0, _ => rfl
      | 1, _ => simpa [ends] using start1
      | 2, _ => simpa [ends] using start2
      | 3, _ => simpa [ends] using start3
    · intro n hn
      match n, hn with
      | 0, _ => simpa [ends] using at1
      | 1, _ => simpa [ends] using end1
      | 2, _ => simpa [ends] using end2
      | 3, _ => simpa [ends] using end3
    · intro n
      match n with
      | 0 | 1 | 2 | 3 | n + 4 => simp [ends]
  refine spec_bind (in_order_same _ _ row) ?_
  rintro parts rfl
  refine spec_bind (not_read_none _ _ row rfl _ (by simp [size, ends]) _) ?_
  rintro notes rfl
  have none : r4.notes = alloc.vec.Vec.new note.Note := by rw [notes4, notes3, notes2, notes1]
  rw [none]
  simp only [alloc.vec.Vec.is_empty]
  work_out
  split
  swap
  · rename_i none
    exact absurd (by simp) none
  have back : ({ character := save.character, items := save.items, aliases := save.aliases } : Save) = save := rfl
  rw [back]
  refine spec_bind (unusual_spec file' save _ (alloc.vec.Vec.new note.Note) valid (by simp) (by omega)) ?_
  rintro notes ⟨usual, -⟩
  rw [usual whole]
  exact (spec_ok _).mpr rfl

end savefile
