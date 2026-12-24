import Claims.Position
open Aeneas Aeneas.Std Result

namespace rules.position

/-- The order that Rust derives is that of the ranks. -/
theorem above_stunned (was : Position) :
    core.cmp.PartialOrd.gt.trait_default Position.Insts.CoreCmpPartialOrdPosition was .Stunned =
      ok (decide (was.rank > 3)) := by
  cases was <;>
    simp [core.cmp.PartialOrd.gt.trait_default, core.cmp.PartialOrd.gt.default,
      core.cmp.PartialOrd.gt_body,
      Position.Insts.CoreCmpPartialOrdPosition,
      Position.Insts.CoreCmpPartialOrdPosition.partial_cmp, Position.Insts.CoreCmpOrd.cmp,
      core.cmp.impls.OrdIsize.cmp, Position.rank, Position.read_discriminant] <;>
    decide

/-- Whether something is true of these hit points. -/
local macro "know " n:ident " : " p:term : tactic =>
  `(tactic| first
    | (have $n : ($p) = True := eq_true (by omega))
    | (have $n : ($p) = False := eq_false (by omega)))

theorem updated_is_the_rule : UpdatedIsTheRule := by
  rintro was ⟨hits, paralysed, mounted⟩
  have le (a b : Std.I32) : (a ≤ b) ↔ a.val ≤ b.val := Iff.rfl
  simp only [Position.updated, above_stunned, massert, rule, le, I32.ofInt_val_eq, gt_iff_lt]
  generalize hits.val = h
  have : h ≤ -11 ∨ (-10 ≤ h ∧ h ≤ -6) ∨ (-5 ≤ h ∧ h ≤ -3) ∨ (-2 ≤ h ∧ h ≤ 0) ∨ 1 ≤ h := by omega
  rcases this with _ | _ | _ | _ | _
  all_goals
    know a1 : h ≤ -11
    know a2 : -10 ≤ h
    know a3 : h ≤ -6
    know a4 : -5 ≤ h
    know a5 : h ≤ -3
    know a6 : -2 ≤ h
    know a7 : h ≤ 0
    know a8 : 1 ≤ h
    know b1 : 0 < h
    know b2 : -3 < h
    know b3 : -6 < h
    know b4 : -11 < h
    simp [a1, a2, a3, a4, a5, a6, a7, a8, b1, b2, b3, b4]
  all_goals cases paralysed <;> cases mounted <;> split <;> simp_all

end rules.position
