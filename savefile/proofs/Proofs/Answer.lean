import Savefile.Funs
open Aeneas Aeneas.Std Result WP

/-! What all proofs use, and what does not depend on what the code does. So the proofs in Refuted/ can
use it too, where the code has a defect. -/

namespace savefile

/-- The reader, as the one that goes through a save. -/
abbrev reading := read.Reader.Insts.SavefilePassPassDamageAt
/-- The writer. -/
abbrev writing := write.Writer.Insts.SavefilePassPassTooLongTuple

/-- Where something holds of the result there is a result. -/
theorem answer {α : Type} {m : Result α} {post : α → Prop} (h : m ⦃ post ⦄) :
    ∃ x, m = ok x ∧ post x := by
  induction m using Result.cases with
  | ret r => exact ⟨r, rfl, (spec_ok r).mp h⟩
  | vis e k => exact ((spec_vis e k).mp h).elim
  | div => exact (spec_div.mp h).elim

/-- Works out what is known already: what a `?` does, and what a pair has. -/
macro "work_out" : tactic => `(tactic| repeat first
  | simp only [lift, bind_ok, bind_tc_ok, uncurry_apply_pair, core.result.Result.Insts.CoreOpsTry.branch,
      core.result.Result.Insts.CoreOpsTry_traitFromResidualResult.from_residual,
      core.convert.FromSame.from]
  | dsimp only)

theorem longest : LONGEST = ok 16777216#usize := by
  unfold LONGEST
  obtain ⟨x, h, is, -⟩ := answer (Usize.ShiftLeft_IScalar_spec 16#usize 20#i32 (by simp)
    (by rcases System.Platform.numBits_eq with h | h <;> simp [h]))
  rw [h]
  congr 1
  apply UScalar.eq_of_val_eq
  rw [is]
  rcases System.Platform.numBits_eq with h | h <;> simp [Usize.size, Usize.numBits, h]

@[simp] theorem deref_val {T : Type} (v : alloc.vec.Vec T) : (alloc.vec.Vec.deref v).val = v.val := by
  simp [alloc.vec.Vec.deref]
@[simp] theorem slice_val {T : Type} (v : alloc.vec.Vec T) : v.slice.val = v.val := rfl

end savefile
