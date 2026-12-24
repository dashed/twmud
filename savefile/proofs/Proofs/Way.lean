import Proofs.Answer
open Aeneas Aeneas.Std Result WP

/-! The reader and the writer, and what each does with some bytes. -/

namespace savefile

/-! ## The reader -/

namespace read.Reader

/-- What the reader can still say: two notes for each byte that is left, and those that there are. Every
part of a save makes it smaller, so there is room for all notes, and nothing goes on for ever. -/
def left (r : read.Reader) : Nat := r.notes.val.length + 2 * (r.file.val.length - r.at.offset.val)

/-- There is room for all that it can still say. -/
def Fine (r : read.Reader) : Prop := r.left ≤ 2 ^ 31

/-- It has read on, in the same file. -/
def To (r r' : read.Reader) : Prop := r'.file = r.file ∧ r'.left ≤ r.left

/-- It has read so many bytes, and there was nothing to say. -/
def After (r : read.Reader) (n : Nat) (r' : read.Reader) : Prop :=
  r'.file = r.file ∧ r'.notes = r.notes ∧ r'.at.offset.val = r.at.offset.val + n

/-- These are the next bytes of the file. -/
def Has (r : read.Reader) (bytes : List U8) : Prop :=
  ∃ before behind, r.file.val = before ++ bytes ++ behind ∧ before.length = r.at.offset.val

theorem To.refl (r : read.Reader) : r.To r := ⟨rfl, Nat.le_refl _⟩

theorem To.trans {a b c : read.Reader} (h : a.To b) (h' : b.To c) : a.To c :=
  ⟨h'.1.trans h.1, Nat.le_trans h'.2 h.2⟩

theorem To.fine {a b : read.Reader} (h : a.To b) (fine : a.Fine) : b.Fine := Nat.le_trans h.2 fine

theorem After.trans {a b c : read.Reader} {n m : Nat} (h : a.After n b) (h' : b.After m c) :
    a.After (n + m) c :=
  ⟨h'.1.trans h.1, h'.2.1.trans h.2.1, by rw [h'.2.2, h.2.2, Nat.add_assoc]⟩

theorem Has.first {r : read.Reader} {a b : List U8} (h : r.Has (a ++ b)) : r.Has a := by
  obtain ⟨before, behind, is, at'⟩ := h
  exact ⟨before, b ++ behind, by simp [is], at'⟩

theorem Has.next {r r' : read.Reader} {a b : List U8} (h : r.Has (a ++ b)) (after : r.After a.length r') :
    r'.Has b := by
  obtain ⟨before, behind, is, at'⟩ := h
  exact ⟨before ++ a, behind, by simp [after.1, is], by simp [after.2.2, at']⟩

/-- The next bytes, if there are so many. -/
theorem take_spec (r : read.Reader) (n : Usize) :
    r.take n ⦃ x =>
      (r.at.offset.val + n.val ≤ r.file.val.length ∧ r.After n x.2 ∧
        ∃ s, x.1 = .Ok s ∧ s.val = (r.file.val.drop r.at.offset.val).take n.val) ∨
      (r.file.val.length < r.at.offset.val + n.val ∧ x.2 = r ∧ ∃ d, x.1 = .Err d) ⦄ := by
  have ends : read.end_of r.at.offset n (Slice.len r.file) ⦃ o =>
      (∃ last, o = some last ∧ last.val = r.at.offset.val + n.val ∧ last.val ≤ r.file.val.length) ∨
      (o = none ∧ r.file.val.length < r.at.offset.val + n.val) ⦄ := by
    unfold read.end_of
    by_cases h : r.at.offset ≤ Slice.len r.file
    · simp only [h, ite_true]
      step as ⟨i, hi⟩
      by_cases h' : n ≤ i
      · simp only [h', ite_true]
        step as ⟨last, hl⟩
        exact .inl ⟨last, rfl, hl, by scalar_tac⟩
      · simp only [h', ite_false]
        exact (spec_ok _).mpr (.inr ⟨rfl, by scalar_tac⟩)
    · simp only [h, ite_false]
      exact (spec_ok _).mpr (.inr ⟨rfl, by scalar_tac⟩)
  unfold read.Reader.take read.Reader.damage
  refine spec_bind ends ?_
  rintro o (⟨last, rfl, hl, there⟩ | ⟨rfl, far⟩)
  · simp only
    step as ⟨taken, ht, long⟩
    refine .inl ⟨by omega, ⟨rfl, rfl, hl⟩, ?_⟩
    exact ⟨taken, rfl, by rw [ht, hl]; simp [List.slice]⟩
  · simp only [bind_ok]
    exact (spec_ok _).mpr (.inr ⟨far, rfl, _, rfl⟩)

/-- What it does with a place for so many bytes: they are filled, or the file ends before. -/
theorem bytes_spec (r : read.Reader) (s : Slice U8) :
    reading.bytes r s ⦃ x =>
      (r.at.offset.val + s.val.length ≤ r.file.val.length ∧ r.After s.val.length x.2.1 ∧ x.1 = .Ok () ∧
        x.2.2.val = (r.file.val.drop r.at.offset.val).take s.val.length) ∨
      (r.file.val.length < r.at.offset.val + s.val.length ∧ x.2.1 = r ∧ ∃ d, x.1 = .Err d) ⦄ := by
  simp only [read.Reader.Insts.SavefilePassPassDamageAt.bytes]
  refine spec_bind (take_spec r (Slice.len s)) ?_
  rintro ⟨result, r'⟩ (⟨there, after, taken, rfl, is⟩ | ⟨far, rfl, d, rfl⟩)
  · have long : s.val.length = taken.val.length := by
      rw [is]; simp at there ⊢; omega
    simp only [core.result.Result.Insts.CoreOpsTry.branch]
    step as ⟨s', hs⟩
    subst hs
    exact .inl ⟨by simpa using there, by simpa using after, by simpa using is⟩
  · simpa [core.result.Result.Insts.CoreOpsTry.branch,
      core.result.Result.Insts.CoreOpsTry_traitFromResidualResult.from_residual] using far

/-- And with a text of so many bytes. -/
theorem run_spec (r : read.Reader) (n : Usize) (v : alloc.vec.Vec U8) :
    reading.run r n v ⦃ x =>
      (r.at.offset.val + n.val ≤ r.file.val.length ∧ r.After n.val x.2.1 ∧ x.1 = .Ok () ∧
        x.2.2.val = (r.file.val.drop r.at.offset.val).take n.val) ∨
      (r.file.val.length < r.at.offset.val + n.val ∧ x.2.1 = r ∧ ∃ d, x.1 = .Err d) ⦄ := by
  simp only [read.Reader.Insts.SavefilePassPassDamageAt.run]
  refine spec_bind (take_spec r n) ?_
  rintro ⟨result, r'⟩ (⟨there, after, taken, rfl, is⟩ | ⟨far, rfl, d, rfl⟩)
  · simp only [core.result.Result.Insts.CoreOpsTry.branch]
    step as ⟨v', hv⟩
    exact .inl ⟨there, after, by rw [← is, hv]; rfl⟩
  · simpa [core.result.Result.Insts.CoreOpsTry.branch,
      core.result.Result.Insts.CoreOpsTry_traitFromResidualResult.from_residual] using far

/-- A note, for which a byte has been read. -/
theorem change_spec (r : read.Reader) (mark : note.At) (change : note.Change) (fine : r.left < 2 ^ 31) :
    reading.change r mark change ⦃ r' => r'.file = r.file ∧ r'.left = r.left + 1 ⦄ := by
  simp only [read.Reader.Insts.SavefilePassPassDamageAt.change]
  have : r.notes.val.length < Usize.max := by
    have := Nat.lt_of_le_of_lt (Nat.le_add_right _ _) fine
    scalar_tac
  step as ⟨v, hv⟩
  simp [left, hv]
  omega

end read.Reader

/-! ## The writer -/

namespace write.Writer

/-- These bytes and those that were there, if there is room for them. -/
theorem add_spec (w : write.Writer) (s : Slice U8) (short : w.file.val.length ≤ 16777216) :
    w.add s ⦃ x => (x.1 = .Ok () → x.2.file.val = w.file.val ++ s.val ∧ x.2.file.val.length ≤ 16777216) ∧
      (x.1 ≠ .Ok () → 16777216 < w.file.val.length + s.val.length) ⦄ := by
  unfold write.Writer.add
  rw [longest, bind_ok]
  step as ⟨room, hr⟩
  by_cases h : Slice.len s > room
  · simp only [h, ite_true]
    exact (spec_ok _).mpr ⟨by simp, fun _ => by scalar_tac⟩
  · simp only [h, ite_false]
    have clone : List.clone core.clone.CloneU8.clone s.val ⦃ l => l.val = s.val ⦄ :=
      spec_mono (List.clone_spec (by intros; rfl)) fun _ h => h.1
    have short : (w.file.val ++ s.val).length ≤ 16777216 := by simp; scalar_tac
    unfold alloc.vec.Vec.extend_from_slice
    have fits : w.file.length + s.length ≤ Usize.max := by scalar_tac
    simp only [fits, _root_.dite_true]
    obtain ⟨l, hl, is⟩ := answer clone
    simp only [hl]
    simp [is]
    simpa using short

theorem run_spec (w : write.Writer) (n : Usize) (v : alloc.vec.Vec U8)
    (long : n.val = v.val.length) (short : w.file.val.length ≤ 16777216) :
    writing.run w n v ⦃ x => x.2.2 = v ∧ (x.1 = .Ok () →
      x.2.1.file.val = w.file.val ++ v.val ∧ x.2.1.file.val.length ≤ 16777216) ∧
      (x.1 ≠ .Ok () → 16777216 < w.file.val.length + v.val.length) ⦄ := by
  simp only [write.Writer.Insts.SavefilePassPassTooLongTuple.run]
  have : n = alloc.vec.Vec.len v := UScalar.eq_of_val_eq (by simp [long])
  simp only [this, massert, ite_true]
  work_out
  refine spec_bind (write.Writer.add_spec w _ short) ?_
  rintro ⟨result, w'⟩ h
  exact (spec_ok _).mpr ⟨rfl, by simpa using h⟩

theorem bytes_spec (w : write.Writer) (s : Slice U8) (short : w.file.val.length ≤ 16777216) :
    writing.bytes w s ⦃ x => x.2.2 = s ∧ (x.1 = .Ok () →
      x.2.1.file.val = w.file.val ++ s.val ∧ x.2.1.file.val.length ≤ 16777216) ∧
      (x.1 ≠ .Ok () → 16777216 < w.file.val.length + s.val.length) ⦄ := by
  simp only [write.Writer.Insts.SavefilePassPassTooLongTuple.bytes]
  refine spec_bind (write.Writer.add_spec w _ short) ?_
  rintro ⟨result, w'⟩ h
  exact (spec_ok _).mpr ⟨rfl, by simpa using h⟩

end write.Writer

end savefile
