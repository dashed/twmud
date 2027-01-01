import Claims.LifeSteps
import Proofs.Life
open Aeneas Aeneas.Std Result WP

namespace rules.life
open history

private theorem read_life (l : Life) : observed l := by
  rcases l with ⟨hp, st⟩
  cases st <;> exact ⟨rfl, rfl, rfl⟩

private theorem adjusted_at (hp : Std.I32) (was : position.Position) (points : Std.I32) (b : Body) :
    Life.adjusted ⟨hp, .At was⟩ points b = ok (placed points was b) :=
  life_invariants.2 hp was points b

private theorem same_bind {α β : Type} {m : Result α} {f g : α → Result β}
    (h : ∀ x, f x = g x) : Std.bind m f = Std.bind m g := by rw [funext h]

/-- The arithmetic helper is shared. Totality comes from life_invariants below.
Here the continuation has to agree for every possible result of the helper. -/
private theorem healing_step (hp : Std.I32) (was : position.Position) (amount most : Std.I32) (b : Body) :
    runSteps ⟨hp, .At was⟩ [.healed amount most b] = living hp was (.healed amount most b) := by
  by_cases a : amount < 0#i32 <;> by_cases m : most < 1#i32 <;>
    simp only [runSteps, execStep, Life.healed, living, a, m, ite_true, ite_false, lift, bind_ok,
      Std.bind_assoc]
  all_goals
    refine same_bind ?_
    intro enough
    by_cases h : enough < hp <;> simp [h, adjusted_at]

private theorem ordinary_step (hp : Std.I32) (was : position.Position) (s : Step) :
    runSteps ⟨hp, .At was⟩ [s] = living hp was s := by
  cases s with
  | wounded amount b =>
      by_cases h : amount < 0#i32 <;>
        simp only [runSteps, execStep, living, Life.wounded, h, ite_true, ite_false,
          lift, bind_ok, Life.with, adjusted_at, placed]
      · cases rules.position.rule (core.num.I32.saturating_sub hp 0#i32).val
          b.paralysed b.mounted was <;> simp [Life.ended, Life.is_dead]
      · cases rules.position.rule (core.num.I32.saturating_sub hp amount).val
          b.paralysed b.mounted was <;> simp [Life.ended, Life.is_dead]
  | drained amount =>
      simp only [runSteps, execStep, living, Life.drained, Life.is_dead, lift, bind_ok,
        Bool.false_eq_true, ite_false]
      split_ifs <;> simp [bind_ok]
  | healed amount most b => exact healing_step hp was amount most b
  | adjusted points b => simp [runSteps, execStep, living, adjusted_at]
  | ended => simp [runSteps, execStep, living, Life.ended, Life.is_dead]

private theorem rise_from_death (hp : Std.I32) (b : Body) :
    Life.risen ⟨hp, .Died⟩ b = ok (placed 1#i32 .Stunned b) := by
  have one : ¬ (1#i32 < 0#i32) := by scalar_tac
  have pos := rules.position.updated_is_the_rule .Stunned
    { hit_points := 1#i32, paralysed := b.paralysed, mounted := b.mounted }
  simp [Life.risen, Life.is_dead, Life.new, one, life.position, pos, placed]

private theorem new_life (hp : Std.I32) (b : Body) :
    Life.after_death ⟨hp, .Died⟩ b = ok (placed 1#i32 .Stunned b) := by
  simp only [Life.after_death, rise_from_death, bind_ok, Life.given, placed, adjusted_at]
  have one : (1#i32).val = (1 : Int) := by scalar_tac
  rcases b with ⟨p, m⟩
  cases p <;> cases m <;> simp [one, rules.position.rule, rules.position.Position.rank]

private theorem one_step (l : Life) (change : Change) :
    ∃ now n, actual l change = ok (now, n) ∧ expected l change = ok (now, n) ∧
      pending l + n = returned l change + pending now := by
  cases change with
  | during s =>
      obtain ⟨now, n, done, dead, alive⟩ := life_invariants.1 l [s]
      refine ⟨now, n, done, ?_, ?_⟩
      · rcases l with ⟨hp, st⟩
        cases st with
        | Died =>
            rcases dead rfl with ⟨rfl, rfl⟩
            rfl
        | At was => exact (ordinary_step hp was s).symm.trans done
      · cases hs : l.state with
        | Died =>
            rcases dead hs with ⟨rfl, rfl⟩
            simp [returned]
        | At was =>
            obtain ⟨le, when_dead⟩ := alive was hs
            cases ht : now.state with
            | Died => simp [pending, returned, hs, ht, when_dead.mpr ht]
            | At p =>
                have no : n ≠ 1 := by
                  intro yes
                  have impossible := when_dead.mp yes
                  rw [ht] at impossible
                  cases impossible
                have zero : n = 0 := by omega
                simp [pending, returned, hs, ht, zero]
  | rise b =>
      rcases l with ⟨hp, st⟩
      cases st with
      | Died => exact ⟨placed 1#i32 .Stunned b, 0, by simp [actual, rise_from_death], rfl, rfl⟩
      | At was =>
          exact ⟨⟨hp, .At was⟩, 0, by simp [actual, Life.risen, Life.is_dead], rfl, rfl⟩
  | afterDeath b =>
      rcases l with ⟨hp, st⟩
      cases st with
      | Died => exact ⟨placed 1#i32 .Stunned b, 0, by simp [actual, new_life], rfl, rfl⟩
      | At was =>
          refine ⟨placed 1#i32 was b, 0, ?_, rfl, rfl⟩
          simp [actual, Life.after_death, Life.risen, Life.is_dead, Life.given, adjusted_at]

private theorem all_steps (l : Life) (issued back : Nat) (steps : List Change)
    (balance : issued = back + pending l) : follows l issued back steps := by
  induction steps generalizing l issued back with
  | nil => exact ⟨read_life l, balance⟩
  | cons change rest ih =>
      obtain ⟨now, n, done, right, count⟩ := one_step l change
      exact ⟨read_life l, balance, now, n, done, right, ih now _ _ (by omega)⟩

theorem each_life_step : EachLifeStep := by
  intro l steps
  exact all_steps l _ _ steps (Nat.zero_add _).symm

end rules.life
