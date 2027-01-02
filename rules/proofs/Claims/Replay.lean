import Rules.Funs
open Aeneas Aeneas.Std Result WP

namespace rules.web

/-- Every cursor either calls for a fresh snapshot or names the exact suffix
of the retained messages that follows it. A snapshot is necessary only if
the cursor is outside the window or the window is inconsistent. -/
def ReplayWindowIsExact : Prop :=
  ∀ (latest retained cursor : U64),
    replay_start latest retained cursor ⦃ r =>
      match r with
      | none => latest.val < retained.val ∨ cursor.val + retained.val < latest.val ∨
                latest.val < cursor.val
      | some start => retained.val ≤ latest.val ∧ start.val ≤ retained.val ∧
                      cursor.val + (retained.val - start.val) = latest.val ⦄

end rules.web
