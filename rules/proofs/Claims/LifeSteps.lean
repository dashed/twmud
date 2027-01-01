import Claims.Life
open Aeneas Aeneas.Std Result

/-! A6. Read the actual Rust getters at every prefix, including between lives.
A dead position alone carries no outstanding death. Only State.Died does.
This is the rules owner. Settlement of the game's Death and temporary positions
shown for saved bodies are outside this claim. -/

namespace rules.life
namespace history

inductive Change where
  | during (s : Step)
  | rise (body : Body)
  | afterDeath (body : Body)

/-- Run the same translated calls as LifeInvariants and both ways back to life. -/
def actual (l : Life) : Change → Result (Life × Nat)
  | .during s => runSteps l [s]
  | .rise b => do
      let now ← Life.risen l b
      ok (now, 0)
  | .afterDeath b => do
      let now ← Life.after_death l b
      ok (now, 0)

/-- How a living character lies or stands after an adjustment. -/
def placed (hp : Std.I32) (was : position.Position) (b : Body) : Life :=
  ⟨hp, .At (rules.position.rule hp.val b.paralysed b.mounted was)⟩

/-- Only a wound at a dead position and an explicit end issue a death. A drain
preserves the position. Healing uses the shared arithmetic of restored. Its
position and outcome are specified independently of Life.healed. -/
def living (hp : Std.I32) (was : position.Position) : Step → Result (Life × Nat)
  | .wounded amount b =>
      let loss := if amount < 0#i32 then 0#i32 else amount
      let left := core.num.I32.saturating_sub hp loss
      match rules.position.rule left.val b.paralysed b.mounted was with
      | .Dead => ok (⟨left, .Died⟩, 1)
      | p => ok (⟨left, .At p⟩, 0)
  | .drained amount =>
      let left := core.num.I32.saturating_sub hp amount
      let now := if amount < 1#i32 then hp else if hp < 2#i32 then hp
                 else if left < 1#i32 then 1#i32 else left
      ok (⟨now, .At was⟩, 0)
  | .healed amount most b => do
      let gain := if amount < 0#i32 then 0#i32 else amount
      let limit := if most < 1#i32 then 1#i32 else most
      let enough ← restored hp (IScalar.hcast .U64 gain) limit
      ok (placed (if enough < hp then hp else enough) was b, 0)
  | .adjusted points b => ok (placed points was b, 0)
  | .ended => ok (⟨hp, .Died⟩, 1)

/-- Rising leaves a living body alone. After death in a shape even a living
original body receives one hit point. Neither operation issues a death. -/
def expected (l : Life) (change : Change) : Result (Life × Nat) :=
  match l.state, change with
  | .Died, .during _ => ok (l, 0)
  | .At was, .during s => living l.hit_points was s
  | .At _, .rise _ => ok (l, 0)
  | .At was, .afterDeath b => ok (placed 1#i32 was b, 0)
  | .Died, .rise b | .Died, .afterDeath b => ok (placed 1#i32 .Stunned b, 0)

def pending (l : Life) : Nat :=
  match l.state with
  | .At _ => 0
  | .Died => 1

def returned (l : Life) : Change → Nat
  | .during _ => 0
  | .rise _ | .afterDeath _ => pending l

def observed (l : Life) : Prop :=
  Life.impl.hit_points l = ok l.hit_points ∧
  Life.position l = ok (match l.state with | .At p => p | .Died => .Dead) ∧
  Life.is_dead l = ok (decide (pending l = 1))

/-- The state handed to the next call is the actual return value. At every
prefix, deaths issued including any initially outstanding death equal returns
from the dead plus the zero or one death still pending on this body. -/
def follows (l : Life) (issued back : Nat) : List Change → Prop
  | [] => observed l ∧ issued = back + pending l
  | change :: rest =>
      observed l ∧ issued = back + pending l ∧
      ∃ now n, actual l change = ok (now, n) ∧ expected l change = ok (now, n) ∧
        follows now (issued + n) (back + returned l change) rest

end history

/-- Every finite history of the translated operations has the specified
position, pending status and death count at each prefix, including the last. -/
def EachLifeStep : Prop :=
  ∀ l steps, history.follows l (history.pending l) 0 steps

end rules.life
