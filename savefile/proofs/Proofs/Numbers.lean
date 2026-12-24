import Proofs.Fields
open Aeneas Aeneas.Std Result WP

/-! Numbers. -/

namespace savefile

namespace read.Reader

theorem Has.is {r : read.Reader} {bytes : List U8} (h : r.Has bytes) :
    r.at.offset.val + bytes.length ≤ r.file.val.length ∧
      (r.file.val.drop r.at.offset.val).take bytes.length = bytes := by
  obtain ⟨before, behind, is, long⟩ := h
  constructor
  · simp [is, ← long]
  · rw [is, ← long, List.append_assoc, List.drop_left, List.take_left]

theorem After.less {r r' : read.Reader} {n : Nat} (h : r.After n r')
    (there : r.at.offset.val + n ≤ r.file.val.length) (some : 0 < n) : r'.left < r.left := by
  obtain ⟨file, notes, at'⟩ := h
  simp only [read.Reader.left, file, notes, at']
  omega

theorem After.to {r r' : read.Reader} {n : Nat} (h : r.After n r') : r.To r' := by
  obtain ⟨file, notes, at'⟩ := h
  refine ⟨file, ?_⟩
  simp only [read.Reader.left, file, notes, at']
  omega

end read.Reader

/-! Only the kinds of numbers differ, and not what is done with them. -/
section
variable {T : Type} {I : pass.Part T} {n : Usize} {bytesOf : T → Array U8 n} {again : Array U8 n → T}
  (is : ∀ {P Stop Mark : Type} (M : pass.Pass P Stop Mark) (t : T) (p : P), I.pass M t p = do
    let bytes ← lift (bytesOf t)
    let (s, back) ← lift (Array.to_slice_mut bytes)
    let (r, p1, s1) ← M.bytes p s
    let cf ← core.result.Result.Insts.CoreOpsTry.branch r
    match cf with
    | .Continue _ =>
      let bytes1 := back s1
      let t1 ← lift (again bytes1)
      ok (.Ok (), t1, p1)
    | .Break residual =>
      let r1 ← core.result.Result.Insts.CoreOpsTry_traitFromResidualResult.from_residual
        Unit (core.convert.FromSame Stop) residual
      ok (r1, t, p1))
include is

/-- It is read, or the file ends before. -/
theorem reads_number (t : T) (r : read.Reader) : I.pass reading t r ⦃ x =>
    (r.at.offset.val + n.val ≤ r.file.val.length ∧ r.After n.val x.2.2 ∧ x.1 = .Ok ()) ∨
    (x.2.1 = t ∧ x.2.2 = r ∧ ∃ d, x.1 = .Err d) ⦄ := by
  rw [is]
  simp only [Array.to_slice_mut]
  work_out
  refine spec_bind (read.Reader.bytes_spec r _) ?_
  rintro ⟨result, r', s⟩ (⟨there, after, h, -⟩ | ⟨-, h, d, h'⟩)
  · dsimp only at h after there ⊢
    subst h
    work_out
    exact (spec_ok _).mpr (.inl ⟨by simpa using there, by simpa using after, rfl⟩)
  · dsimp only at h h' ⊢
    subst h h'
    work_out
    exact (spec_ok _).mpr (.inr ⟨rfl, rfl, d, rfl⟩)

omit is in
/-- Two notes for each byte. -/
theorem read.Reader.After.left_eq {r r' : read.Reader} {n : Nat} (h : r.After n r')
    (there : r.at.offset.val + n ≤ r.file.val.length) : r'.left + 2 * n = r.left := by
  obtain ⟨file, notes, at'⟩ := h
  simp only [read.Reader.left, file, notes, at']
  omega

theorem Safe.number (some : 0 < n.val) : Safe I Any := by
  intro t r _ fine
  refine spec_mono (reads_number is t r) ?_
  rintro x (⟨there, after, -⟩ | ⟨-, h, d, h'⟩)
  · exact ⟨after.to, fun _ => ⟨trivial, after.less there some⟩⟩
  · rw [h, h']
    simp [read.Reader.To.refl]

/-- These bytes are written, and they are read as the number again. -/
theorem number_same (back : ∀ t, again (bytesOf t) = t) (t : T) :
    Writes I t (bytesOf t).val ∧ ∀ s, Any s → Reads I s t (bytesOf t).val := by
  have put (a b : Array U8 n) (s : Slice U8) (h : s.val = b.val) : a.from_slice s = b := by
    rw [Array.eq_iff, Array.from_slice_val _ _ (by rw [h]; exact b.property), h]
  constructor
  · intro w short
    rw [is]
    simp only [Array.to_slice_mut, write.Writer.Insts.SavefilePassPassTooLongTuple.bytes]
    work_out
    obtain ⟨⟨result, w'⟩, h, ok', full⟩ := answer (write.Writer.add_spec w (Array.to_slice (bytesOf t)) short)
    rw [h]
    work_out
    cases result with
    | Err e =>
      work_out
      exact (spec_ok _).mpr ⟨by simp, fun _ => by simpa using full (by simp)⟩
    | Ok u =>
      obtain ⟨file, short'⟩ := ok' rfl
      work_out
      refine (spec_ok _).mpr ⟨fun _ => ⟨?_, by simpa using file, short'⟩, by simp⟩
      rw [put _ (bytesOf t) _ (by simp), back]
  · intro s _ r has
    obtain ⟨there, bytes⟩ := has.is
    have long : (Array.to_slice (bytesOf s)).val.length = (bytesOf t).val.length := by simp
    rw [is]
    simp only [Array.to_slice_mut]
    work_out
    refine spec_bind (read.Reader.bytes_spec r _) ?_
    rw [long]
    rintro ⟨result, r', s'⟩ (⟨-, after, h, file⟩ | ⟨far, -⟩)
    · dsimp only at h after file ⊢
      subst h
      work_out
      refine (spec_ok _).mpr ⟨rfl, ?_, after⟩
      rw [put _ (bytesOf t) _ (by rw [file, bytes]), back]
    · omega

theorem Same.number (back : ∀ t, again (bytesOf t) = t) (t : T) : Same I t (fun _ => t) Any n.val :=
  ⟨_, by simp, number_same is back t⟩

theorem Good.number (some : 0 < n.val) (back : ∀ t, again (bytesOf t) = t) : Good I Any Any fun _ => n.val :=
  ⟨.number is some, fun t _ => .number is back t⟩
end

/-- The bytes of a number make it again. -/
theorem bytes_again {w : Nat} (h : w % 8 = 0) (b : BitVec w) {l : List Byte} (is : l = b.toLEBytes)
    (long : 8 * l.length = w) : (BitVec.fromLEBytes l).cast long = b := by
  subst is
  rw [BitVec.fromLEBytes_toLEBytes h b]
  simp

theorem U8.again (t : U8) : core.num.U8.from_le_bytes (core.num.U8.to_le_bytes t) = t := by
  have h := bytes_again (w := 8) (by decide) t.bv (l := (core.num.U8.to_le_bytes t).val.map U8.bv)
    (by simp [core.num.U8.to_le_bytes, Function.comp_def]) (by simp)
  exact congrArg (@UScalar.mk .U8) h

theorem U8.good : Good U8.Insts.SavefilePassPart Any Any fun _ => 1 :=
  .number (n := 1#usize) (fun _ _ _ => rfl) (by simp) U8.again

theorem U16.again (t : U16) : core.num.U16.from_le_bytes (core.num.U16.to_le_bytes t) = t := by
  have h := bytes_again (w := 16) (by decide) t.bv (l := (core.num.U16.to_le_bytes t).val.map U8.bv)
    (by simp [core.num.U16.to_le_bytes, Function.comp_def]) (by simp)
  exact congrArg (@UScalar.mk .U16) h

theorem U16.good : Good U16.Insts.SavefilePassPart Any Any fun _ => 2 :=
  .number (n := 2#usize) (fun _ _ _ => rfl) (by simp) U16.again

theorem U32.again (t : U32) : core.num.U32.from_le_bytes (core.num.U32.to_le_bytes t) = t := by
  have h := bytes_again (w := 32) (by decide) t.bv (l := (core.num.U32.to_le_bytes t).val.map U8.bv)
    (by simp [core.num.U32.to_le_bytes, Function.comp_def]) (by simp)
  exact congrArg (@UScalar.mk .U32) h

theorem U32.good : Good U32.Insts.SavefilePassPart Any Any fun _ => 4 :=
  .number (n := 4#usize) (fun _ _ _ => rfl) (by simp) U32.again

theorem I8.again (t : I8) : core.num.I8.from_le_bytes (core.num.I8.to_le_bytes t) = t := by
  have h := bytes_again (w := 8) (by decide) t.bv (l := (core.num.I8.to_le_bytes t).val.map U8.bv)
    (by simp [core.num.I8.to_le_bytes, Function.comp_def]) (by simp)
  exact congrArg (@IScalar.mk .I8) h

theorem I8.good : Good I8.Insts.SavefilePassPart Any Any fun _ => 1 :=
  .number (n := 1#usize) (fun _ _ _ => rfl) (by simp) I8.again

theorem I16.again (t : I16) : core.num.I16.from_le_bytes (core.num.I16.to_le_bytes t) = t := by
  have h := bytes_again (w := 16) (by decide) t.bv (l := (core.num.I16.to_le_bytes t).val.map U8.bv)
    (by simp [core.num.I16.to_le_bytes, Function.comp_def]) (by simp)
  exact congrArg (@IScalar.mk .I16) h

theorem I16.good : Good I16.Insts.SavefilePassPart Any Any fun _ => 2 :=
  .number (n := 2#usize) (fun _ _ _ => rfl) (by simp) I16.again

theorem I32.again (t : I32) : core.num.I32.from_le_bytes (core.num.I32.to_le_bytes t) = t := by
  have h := bytes_again (w := 32) (by decide) t.bv (l := (core.num.I32.to_le_bytes t).val.map U8.bv)
    (by simp [core.num.I32.to_le_bytes, Function.comp_def]) (by simp)
  exact congrArg (@IScalar.mk .I32) h

theorem I32.good : Good I32.Insts.SavefilePassPart Any Any fun _ => 4 :=
  .number (n := 4#usize) (fun _ _ _ => rfl) (by simp) I32.again

/-! Those that count something: what comes of them is needed as it is. -/

theorem U8.reads (t : U8) (r : read.Reader) : U8.Insts.SavefilePassPart.pass reading t r ⦃ x =>
    (r.at.offset.val + 1 ≤ r.file.val.length ∧ r.After 1 x.2.2 ∧ x.1 = .Ok ()) ∨
    (x.2.1 = t ∧ x.2.2 = r ∧ ∃ d, x.1 = .Err d) ⦄ :=
  reads_number (I := U8.Insts.SavefilePassPart) (n := 1#usize) (fun _ _ _ => rfl) t r

theorem U16.reads (t : U16) (r : read.Reader) : U16.Insts.SavefilePassPart.pass reading t r ⦃ x =>
    (r.at.offset.val + 2 ≤ r.file.val.length ∧ r.After 2 x.2.2 ∧ x.1 = .Ok ()) ∨
    (x.2.1 = t ∧ x.2.2 = r ∧ ∃ d, x.1 = .Err d) ⦄ :=
  reads_number (I := U16.Insts.SavefilePassPart) (n := 2#usize) (fun _ _ _ => rfl) t r

theorem I16.reads (t : I16) (r : read.Reader) : I16.Insts.SavefilePassPart.pass reading t r ⦃ x =>
    (r.at.offset.val + 2 ≤ r.file.val.length ∧ r.After 2 x.2.2 ∧ x.1 = .Ok ()) ∨
    (x.2.1 = t ∧ x.2.2 = r ∧ ∃ d, x.1 = .Err d) ⦄ :=
  reads_number (I := I16.Insts.SavefilePassPart) (n := 2#usize) (fun _ _ _ => rfl) t r

theorem I32.reads (t : I32) (r : read.Reader) : I32.Insts.SavefilePassPart.pass reading t r ⦃ x =>
    (r.at.offset.val + 4 ≤ r.file.val.length ∧ r.After 4 x.2.2 ∧ x.1 = .Ok ()) ∨
    (x.2.1 = t ∧ x.2.2 = r ∧ ∃ d, x.1 = .Err d) ⦄ :=
  reads_number (I := I32.Insts.SavefilePassPart) (n := 4#usize) (fun _ _ _ => rfl) t r

/-- The byte for the length of a text. -/
theorem length_byte_spec (n : Usize) :
    pass.length_byte n ⦃ b => b.val = min n.val 255 ⦄ := by
  unfold pass.length_byte
  simp only [pass.LENGTH_FOLLOWS]
  step as ⟨i, hi⟩
  have : i.val = 255 := by simp [hi]
  by_cases h : n < i
  · simp only [h, ite_true]
    refine (spec_ok _).mpr ?_
    have : n.val < 255 := by scalar_tac
    simp [UScalar.cast_val_eq, UScalarTy.numBits]
    omega
  · simp only [h, ite_false]
    refine (spec_ok _).mpr ?_
    have : 255 ≤ n.val := by scalar_tac
    simp [this]

end savefile
