import Proofs.Numbers
open Aeneas Aeneas.Std Result WP

/-! The header has 20 bytes, whatever is in it. So the one that is written last goes in the place of
the one that was there first. -/

namespace savefile

/-- This part makes the file longer by `n`. Only if that would be too long it does not. -/
def Adds {T : Type} (I : pass.Part T) (n : Nat) : Prop := ∀ t (w : write.Writer),
  w.file.val.length ≤ 16777216 → I.pass writing t w ⦃ x => (x.1 = .Ok () →
    x.2.2.file.val.length = w.file.val.length + n ∧ x.2.2.file.val.length ≤ 16777216) ∧
    (x.1 ≠ .Ok () → 16777216 < w.file.val.length + n) ⦄

theorem Adds.number {T : Type} {I : pass.Part T} {n : Usize} {bytesOf : T → Array U8 n} {again : Array U8 n → T}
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
        ok (r1, t, p1)) : Adds I n.val := by
  intro t w short
  rw [is]
  simp only [Array.to_slice_mut]
  work_out
  refine spec_bind (write.Writer.bytes_spec w _ short) ?_
  rintro ⟨result, w', s⟩ ⟨-, h, full⟩
  cases result with
  | Err e => work_out; exact (spec_ok _).mpr ⟨by simp, fun _ => by simpa using full (by simp)⟩
  | Ok u =>
    obtain ⟨file, short'⟩ := h rfl
    dsimp only at file short'
    work_out
    exact (spec_ok _).mpr ⟨fun _ => ⟨by dsimp only; rw [file]; simp, short'⟩, by simp⟩

theorem then_adds {T : Type} {I : pass.Part T} {n : Nat} (h : Adds I n)
    (before : core.result.Result Unit write.TooLong) (called : Str) (t : T) (w : write.Writer) {so_far : Nat}
    (short : before = .Ok () → w.file.val.length = so_far ∧ w.file.val.length ≤ 16777216)
    (full : before ≠ .Ok () → 16777216 < so_far) :
    pass.then I writing before called t w ⦃ x => (x.1 = .Ok () →
      x.2.2.file.val.length = so_far + n ∧ x.2.2.file.val.length ≤ 16777216) ∧
      (x.1 ≠ .Ok () → 16777216 < so_far + n) ⦄ := by
  unfold pass.then
  cases before with
  | Err e => exact (spec_ok _).mpr ⟨by simp, fun _ => by have := full (by simp); omega⟩
  | Ok u =>
    simp only [write.Writer.Insts.SavefilePassPassTooLongTuple.next, bind_ok]
    rw [← (short rfl).1]
    exact h t w (short rfl).2

theorem Header.adds : Adds Header.Insts.SavefilePassPart 20 := by
  have u32 : Adds U32.Insts.SavefilePassPart 4 := .number (n := 4#usize) (fun _ _ _ => rfl)
  have i32 : Adds I32.Insts.SavefilePassPart 4 := .number (n := 4#usize) (fun _ _ _ => rfl)
  intro t w short
  simp only [Header.Insts.SavefilePassPart.pass]
  refine spec_bind (then_adds u32 _ _ t.magic w (fun _ => ⟨rfl, short⟩) (by simp)) ?_
  rintro ⟨r1, x1, w1⟩ ⟨h1, f1⟩
  refine spec_bind (then_adds i32 r1 _ t.version w1 h1 f1) ?_
  rintro ⟨r2, x2, w2⟩ ⟨h2, f2⟩
  refine spec_bind (then_adds i32 r2 _ t.character w2 h2 f2) ?_
  rintro ⟨r3, x3, w3⟩ ⟨h3, f3⟩
  refine spec_bind (then_adds i32 r3 _ t.items w3 h3 f3) ?_
  rintro ⟨r4, x4, w4⟩ ⟨h4, f4⟩
  cases r4 with
  | Err e =>
    work_out
    exact (spec_ok _).mpr ⟨by simp, fun _ => by have := f4 (by simp); omega⟩
  | Ok u =>
    work_out
    unfold PartHeader.pass.rest
    refine spec_bind (then_adds i32 _ _ _ w4 (fun _ => h4 rfl) (by simp)) ?_
    rintro ⟨r5, x5, w5⟩ h5
    exact (spec_ok _).mpr h5

theorem Header.good : Good Header.Insts.SavefilePassPart Any Any fun _ => 20 :=
  .whole (.more (More := ⟨PartHeader.pass.rest⟩) (fun _ _ _ => rfl) U32.good I32.good I32.good I32.good
    (.one (From := Any) (fun _ _ _ => rfl) I32.good))

end savefile
