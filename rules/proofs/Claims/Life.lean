import Claims.Position
open Aeneas Aeneas.Std Result

/-! A6: Wounds decide who lies and who dies, and nobody dies twice — for any sequence of wounds,
drains, healing, adjustments, and explicit deaths on `rules::life::Life`. -/

namespace rules.life

/-- Any step that can occur during one life (before `risen`). -/
inductive Step where
  | wounded (amount : Std.I32) (body : Body)
  | drained (amount : Std.I32)
  | healed (amount : Std.I32) (most : Std.I32) (body : Body)
  | adjusted (hit_points : Std.I32) (body : Body)
  | ended

/-- Execute one step, returning the updated `Life` and how many `Outcome.Died` events it emitted (0 or 1). -/
def execStep (l : Life) : Step → Result (Life × Nat)
  | .wounded amount body => do
      let (l', out) ← Life.wounded l amount body
      ok (l', match out with | .Died => 1 | .Nothing => 0)
  | .drained amount => do
      let l' ← Life.drained l amount
      ok (l', 0)
  | .healed amount most body => do
      let (l', out) ← Life.healed l amount most body
      ok (l', match out with | .Died => 1 | .Nothing => 0)
  | .adjusted hp body => do
      let l' ← Life.adjusted l hp body
      ok (l', 0)
  | .ended => do
      let (l', out) ← Life.ended l
      ok (l', match out with | .Died => 1 | .Nothing => 0)

/-- Execute an arbitrary sequence of steps, accumulating total deaths emitted. -/
def runSteps (l : Life) : List Step → Result (Life × Nat)
  | [] => ok (l, 0)
  | s :: rest => do
      let (l1, d1) ← execStep l s
      let (l2, d2) ← runSteps l1 rest
      ok (l2, d1 + d2)

/-- A6 invariants over any sequence of wounds, healing, drains, adjustments, and deaths:
1. Once dead (`State.Died`), no sequence of steps emits another death or alters the dead state.
2. Starting alive (`State.At _`), any sequence emits at most one death, and emits 1 iff it ends dead.
3. Adjusting a living character's hit points always updates their position by `rules.position.rule`. -/
def LifeInvariants : Prop :=
  (∀ (l : Life) (steps : List Step),
    ∃ l' deaths,
      runSteps l steps = ok (l', deaths) ∧
      (l.state = .Died → l' = l ∧ deaths = 0) ∧
      (∀ was, l.state = .At was → deaths ≤ 1 ∧ (deaths = 1 ↔ l'.state = .Died))) ∧
  (∀ (hp : Std.I32) (was : position.Position) (new_hp : Std.I32) (body : Body),
    Life.adjusted { hit_points := hp, state := .At was } new_hp body =
      ok { hit_points := new_hp, state := .At (rules.position.rule new_hp.val body.paralysed body.mounted was) })

end rules.life
