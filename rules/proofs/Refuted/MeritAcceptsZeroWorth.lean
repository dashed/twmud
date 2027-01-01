import Claims.Merit
import Proofs.Table
open Aeneas Aeneas.Std Result WP

namespace rules.merit

/-- If `Merit::new` accepts `worth == 0` instead of returning `None`, a zero-worth ability is
treated as usable, violating `MeritInvariants`. -/
theorem zero_worth_merit_is_noticed : ¬ MeritInvariants := by
  intro h
  have hspec := h.1 0#i32 5#u8
  obtain ⟨r, hr, hp⟩ := rules.table.answer hspec
  have hbug : Merit.new 0#i32 5#u8 = ok (some { worth := IScalar.hcast .U8 0#i32, level := 5#u8 }) := by
    simp [Merit.new, lift]
  rw [hbug] at hr
  cases Result.ok_injective hr
  have hpos := hp.1
  scalar_tac

end rules.merit
