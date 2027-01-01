import Claims.Gold
import Mathlib.Data.Set.Insert
open Aeneas Aeneas.Std Result

/-! `spec/gold.spock` in Lean, and the L6 step-by-step refinement connecting translated
`rules::gold::Gold` to `model.gold.State` for any number of purses and steps. -/

namespace model.gold

/-- The largest amount a single purse may hold (`MOST` in `spec/gold.spock`). -/
def MOST : Int := 2 ^ 31 - 1

/-- State of all purses and the outside ledger (`struct Gold` in `spec/gold.spock`). -/
structure State (Purse : Type) where
  is_open : Set Purse
  has : Purse → Int
  made : Int
  destroyed : Int
  payer : Option Purse
  payee : Option Purse

namespace State

variable {Purse : Type}

def init : State Purse :=
  { is_open := ∅, has := fun _ => 0, made := 0, destroyed := 0, payer := none, payee := none }

def fits (s : State Purse) (p : Purse) (amount : Int) : Prop :=
  s.has p + amount ≤ MOST

def can_pay (s : State Purse) (p : Purse) (amount : Int) : Prop :=
  amount ≤ s.has p

section
variable [DecidableEq Purse]

def open_ (s : State Purse) (p : Purse) (after : State Purse) : Prop :=
  p ∉ s.is_open ∧ after = { s with
    is_open := insert p s.is_open
    payer := none
    payee := none }

def make (s : State Purse) (p : Purse) (amount : Int) (after : State Purse) : Prop :=
  p ∈ s.is_open ∧ 0 < amount ∧ s.fits p amount ∧ after = { s with
    has := Function.update s.has p (s.has p + amount)
    made := s.made + amount
    payer := none
    payee := some p }

def destroy (s : State Purse) (p : Purse) (amount : Int) (after : State Purse) : Prop :=
  p ∈ s.is_open ∧ 0 < amount ∧ s.can_pay p amount ∧ after = { s with
    has := Function.update s.has p (s.has p - amount)
    destroyed := s.destroyed + amount
    payer := some p
    payee := none }

def pay (s : State Purse) (p q : Purse) (amount : Int) (after : State Purse) : Prop :=
  p ∈ s.is_open ∧ q ∈ s.is_open ∧ 0 < amount ∧ s.can_pay p amount ∧ (p = q ∨ s.fits q amount) ∧
  after = { s with
    has := Function.update (Function.update s.has p (s.has p - amount)) q
      ((Function.update s.has p (s.has p - amount)) q + amount)
    payer := some p
    payee := some q }

def close (s : State Purse) (p : Purse) (after : State Purse) : Prop :=
  p ∈ s.is_open ∧ s.has p = 0 ∧ after = { s with
    is_open := s.is_open \ {p}
    payer := none
    payee := none }

end

end State
end model.gold

namespace rules.gold
open rules.handles (Birth)

abbrev Purse := U8 × Birth

def Purse.account (p : Purse) : Account := .Purse p.1 p.2

/-- The Rust `Gold` table paired with the ghost ledger of amounts made and destroyed. -/
structure Game where
  gold : Gold
  made : Int
  destroyed : Int

def Game.start (gold : Gold) : Game :=
  { gold, made := 0, destroyed := 0 }

/-- Every action of `spec/gold.spock` carried out through `rules::gold::Gold`. -/
inductive Act where
  | open_ (p : Purse)
  | close (p : Purse)
  | make (reason : U8) (p : Purse) (amount : U32)
  | destroy (p : Purse) (reason : U8) (amount : U32)
  | pay (p q : Purse) (amount : U32)

/-- Preconditions assumed of the caller (positive amounts and an outside ledger within `i64` bounds). -/
def Game.May (g : Game) : Act → Prop
  | .open_ _ => True
  | .close _ => True
  | .make reason _ amount =>
      0 < amount.val ∧
      ∃ n, g.gold.has (.Outside reason) = ok (some n) ∧ (Account.Outside reason).lowest ≤ n.val - amount.val
  | .destroy _ reason amount =>
      0 < amount.val ∧
      ∃ n, g.gold.has (.Outside reason) = ok (some n) ∧ n.val + amount.val ≤ (Account.Outside reason).highest
  | .pay _ _ amount => 0 < amount.val

/-- Execute one action via the translated Rust `Gold` functions; returns whether it succeeded. -/
def Game.does (g : Game) : Act → Result (Bool × Game)
  | .open_ p => do
      let (opened, gold) ← g.gold.open p.account
      ok (opened, { g with gold })
  | .close p => do
      let (res, gold) ← g.gold.close p.account
      match res with
      | .Ok _ => ok (true, { g with gold })
      | .Err _ => ok (false, { g with gold })
  | .make reason p amount => do
      let (res, gold) ← g.gold.pay (.Outside reason) p.account amount
      match res with
      | .Ok _ => ok (true, { g with gold, made := g.made + amount.val })
      | .Err _ => ok (false, { g with gold })
  | .destroy p reason amount => do
      let (res, gold) ← g.gold.pay p.account (.Outside reason) amount
      match res with
      | .Ok _ => ok (true, { g with gold, destroyed := g.destroyed + amount.val })
      | .Err _ => ok (false, { g with gold })
  | .pay p q amount => do
      let (res, gold) ← g.gold.pay p.account q.account amount
      match res with
      | .Ok _ => ok (true, { g with gold })
      | .Err _ => ok (false, { g with gold })

/-- The model state agrees with the Rust `Gold` table and ledger. -/
structure Shows (s : model.gold.State Purse) (g : Game) : Prop where
  is_open : ∀ p, p ∈ s.is_open ↔ ∃ n, g.gold.has p.account = ok (some n)
  has : ∀ p n, g.gold.has p.account = ok (some n) → s.has p = n.val
  closed : ∀ p, p ∉ s.is_open → s.has p = 0
  made : s.made = g.made
  destroyed : s.destroyed = g.destroyed

/-- Each accepted step is the exact `spec/gold.spock` transition; each refused step leaves the state
unchanged and is refused only when the model forbids that transition. -/
def Act.Is (act : Act) (accepted : Bool) (s after : model.gold.State Purse) : Prop :=
  match act, accepted with
  | .open_ p, true => s.open_ p after
  | .open_ p, false => after = s ∧ ∀ next, ¬ s.open_ p next
  | .close p, true => s.close p after
  | .close p, false => after = s ∧ ∀ next, ¬ s.close p next
  | .make _ p amount, true => s.make p amount.val after
  | .make _ p amount, false => after = s ∧ ∀ next, ¬ s.make p amount.val next
  | .destroy p _ amount, true => s.destroy p amount.val after
  | .destroy p _ amount, false => after = s ∧ ∀ next, ¬ s.destroy p amount.val next
  | .pay p q amount, true => s.pay p q amount.val after
  | .pay p q amount, false => after = s ∧ ∀ next, ¬ s.pay p q amount.val next

/-- The Rust `Gold` game and `model.gold.State` stepping side by side since start. -/
inductive Alongside : List (Act × Bool) → Game → model.gold.State Purse → Prop
  | start {gold} : Gold.new = ok gold → Alongside [] (Game.start gold) .init
  | step {done g s act accepted g' s'} :
      Alongside done g s → g.May act → g.does act = ok (accepted, g') →
      act.Is accepted s s' → Shows s' g' → Alongside (done ++ [(act, accepted)]) g' s'

/-- L6 refinement: every step of `rules::gold::Gold` is answered and corresponds to an exact step
(or model-forbidden refusal) of `spec/gold.spock`, preserving `Shows`. -/
def EachStepIsOneOfTheModel : Prop :=
  ∀ done g s, 2 * (done.length + 1) < Usize.max → Alongside done g s →
    Shows s g ∧
    ∀ act, g.May act → ∃ accepted g' s',
      g.does act = ok (accepted, g') ∧ act.Is accepted s s' ∧ Shows s' g'

end rules.gold
