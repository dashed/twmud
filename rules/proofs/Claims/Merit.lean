import Rules.Funs
open Aeneas Aeneas.Std Result WP

/-! B19: Monster ability merit construction rejects non-positive worth, and `best_count` / `best_at`
count and index the maximal abilities in table order for tables of any length. -/

namespace rules.merit

deriving instance DecidableEq for Merit

/-- Strict lexicographic merit order: higher `worth` first, then higher `level`. -/
def better (a b : Merit) : Prop :=
  b.worth.val < a.worth.val ∨ (a.worth = b.worth ∧ b.level.val < a.level.val)

/-- B19 unbounded invariants on `rules::merit`:
1. `Merit::new` rejects `worth ≤ 0` and accepts `worth > 0` with `1 ≤ worth ≤ 255` and exact `level`.
2. `worth` / `level` accessors return the struct fields verbatim.
3. `is_better` implements the strict lexicographic order `better`; `same_merit` implements equality.
4. `best_count` returns `0` iff `merits` is empty, and otherwise returns the positive count of
   entries equal to the unique global maximum `top ∈ merits`.
5. `best_at merits nth` returns `some idx` iff `nth < best_count merits`, and whenever it returns
   `some idx`, `idx < merits.len` and no entry in `merits` is strictly better than `merits[idx]`. -/
def MeritInvariants : Prop :=
  (∀ (worth : Std.I32) (level : Std.U8),
    Merit.new worth level ⦃ r =>
      match r with
      | none => worth.val ≤ 0
      | some m => 0 < worth.val ∧ 1 ≤ m.worth.val ∧ m.worth.val ≤ 255 ∧ m.level = level ⦄) ∧
  (∀ (m : Merit),
    Merit.impl.worth m = ok m.worth ∧ Merit.impl.level m = ok m.level) ∧
  (∀ (a b : Merit),
    is_better a b ⦃ r => r = true ↔ better a b ⦄) ∧
  (∀ (a b : Merit),
    same_merit a b ⦃ r => r = true ↔ a = b ⦄) ∧
  (∀ (merits : Slice Merit),
    best_count merits ⦃ c =>
      (merits.val = [] → c.val = 0) ∧
      (merits.val ≠ [] →
        ∃ top, top ∈ merits.val ∧ (∀ m ∈ merits.val, ¬ better m top) ∧
          0 < c.val ∧ c.val = (merits.val.filter (fun m => decide (m = top))).length) ⦄) ∧
  (∀ (merits : Slice Merit) (nth : Std.Usize),
    best_at merits nth ⦃ r =>
      match r with
      | none =>
          merits.val = [] ∨
          ∃ top, top ∈ merits.val ∧ (∀ m ∈ merits.val, ¬ better m top) ∧
            (merits.val.filter (fun m => decide (m = top))).length ≤ nth.val
      | some idx =>
          ∃ (h : idx.val < merits.val.length),
            ∀ j (hj : j < merits.val.length), ¬ better merits.val[j] merits.val[idx.val] ⦄)

local instance (a b : Merit) : Decidable (better a b) := by
  unfold better
  infer_instance

/-- All positions for which no entry is better, in table order. Equal entries retain their
distinct positions. This definition uses neither the Rust comparison nor its choice of a top. -/
def maximalIndices (table : List Merit) : List Nat :=
  table.findIdxs fun m => table.all fun other => decide (¬ better other m)

/-- The count is the length of the ordered list. Every zero-based draw gets exactly that
position in the list, with no answer precisely for out-of-range draws. This makes no assumption
about which draws a random number generator produces. -/
def BestAtInOrder : Prop :=
  ∀ (merits : Slice Merit) (nth : Std.Usize),
    best_count merits ⦃ count =>
      count.val = (maximalIndices merits.val).length ∧
      best_at merits nth ⦃ r =>
        r.map (fun i => i.val) = (maximalIndices merits.val)[nth.val]? ∧
        (r = none ↔ count.val ≤ nth.val) ⦄ ⦄

end rules.merit
