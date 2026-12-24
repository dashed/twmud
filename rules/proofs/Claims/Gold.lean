import Rules.Funs
open Aeneas Aeneas.Std Result WP

/-! `Gold` is all the gold there is. For any steps, in any order, with any number of accounts:

- a payment takes from one what it gives to the other, or it is refused and nothing changes;
- no purse has less than nothing, or more than fits;
- all accounts together have 0, so what is in the purses came from outside and has not gone back.

What is assumed: fewer than half of `usize::MAX` steps (`Few`). The proofs know nothing of memory running
out. -/

namespace rules.gold
open rules.handles (Birth)

deriving instance DecidableEq for Account

/-- What can be done to it. -/
inductive Step where
  | open (purse : Account)
  | close (purse : Account)
  | pay (payer payee : Account) (amount : U32)

def Gold.step (g : Gold) : Step → Result Gold
  | .open purse => do let (_, g') ← g.open purse; ok g'
  | .close purse => do let (_, g') ← g.close purse; ok g'
  | .pay payer payee amount => do let (_, g') ← g.pay payer payee amount; ok g'

def Gold.run (g : Gold) : List Step → Result Gold
  | [] => ok g
  | s :: rest => do let g' ← g.step s; g'.run rest

/-- `g` is what there is after these steps, when there was nothing before. -/
def After (steps : List Step) (g : Gold) : Prop := (do let g ← Gold.new; g.run steps) = ok g

/-- A step makes two accounts at most, so there is a place for each, also after one step more. -/
def Few (steps : List Step) : Prop := 2 * (steps.length + 1) < Usize.max

/-- What the code says when it is asked what is in an account. -/
def Says (g : Gold) (holds : Account → Option Int) : Prop :=
  ∀ a, ∃ n, g.has a = ok n ∧ n.map (·.val) = holds a

def Account.isPurse : Account → Bool
  | .Purse _ _ => true
  | .Outside _ => false

/-- A purse is never in debt. The world outside is, when more came from it than went back. -/
def Account.lowest : Account → Int
  | .Purse _ _ => 0
  | .Outside _ => -2 ^ 62

/-- A purse has at most what fits into an `int`. -/
def Account.highest : Account → Int
  | .Purse _ _ => 2 ^ 31 - 1
  | .Outside _ => 2 ^ 62

/-- Whatever is done, it is done: every function comes back and none panics. Whoever is asked answers. -/
def EveryStepIsDone : Prop :=
  ∀ steps, Few steps → ∃ g holds, After steps g ∧ Says g holds

/-- A payment moves the amount from one to the other, and nobody else has more or less. It is refused, and
then nothing changes at all, only when an account is not there, when whoever pays has less than that, or
when it does not fit where it should go. Whoever pays themselves has to have it, and has as much after. -/
def APaymentMovesOrNothing : Prop :=
  ∀ steps g holds, Few steps → After steps g → Says g holds →
    ∀ payer payee amount, ∃ answer g', g.pay payer payee amount = ok (answer, g') ∧
      match holds payer, holds payee with
      | some has, some had =>
        if has - amount.val < payer.lowest then answer = .Err .TooLittle ∧ g' = g
        else if payer = payee then answer = .Ok () ∧ g' = g
        else if had + amount.val > payee.highest then answer = .Err .TooMuch ∧ g' = g
        else answer = .Ok () ∧ Says g' (fun a =>
          if a = payer then some (has - amount.val)
          else if a = payee then some (had + amount.val)
          else holds a)
      | _, _ => answer = .Err .NoPurse ∧ g' = g

/-- What is in an account is never below its lowest, and never above its highest. -/
def NobodyHasLessThanNothing : Prop :=
  ∀ steps g holds, Few steps → After steps g → Says g holds →
    ∀ a n, holds a = some n → a.lowest ≤ n ∧ n ≤ a.highest

/-- Whoever goes through all accounts with something in them, each once, and adds up, gets 0. -/
def TheSumIsNothing : Prop :=
  ∀ steps g holds, Few steps → After steps g → Says g holds →
    ∀ all : List Account, all.Nodup → (∀ a n, holds a = some n → n ≠ 0 → a ∈ all) →
      (all.map fun a => (holds a).getD 0).sum = 0

/-- `open` makes an empty purse, and changes nothing if it is there already. The world outside always is. -/
def ANewPurseIsEmpty : Prop :=
  ∀ steps g holds, Few steps → After steps g → Says g holds →
    (∀ reason, holds (.Outside reason) ≠ none) ∧
    ∀ purse, ∃ answer g', g.open purse = ok (answer, g') ∧
      match holds purse with
      | some _ => answer = false ∧ g' = g
      | none => answer = true ∧ Says g' (fun a => if a = purse then some 0 else holds a)

/-- `close` takes away an empty purse, and only that. If there is something in it, nothing changes. -/
def OnlyAnEmptyPurseGoes : Prop :=
  ∀ steps g holds, Few steps → After steps g → Says g holds →
    ∀ a, ∃ answer g', g.close a = ok (answer, g') ∧
      match holds a with
      | none => answer = .Err .NoPurse ∧ g' = g
      | some n =>
        if n = 0 then answer = .Ok () ∧
          Says g' (fun x => if x = a ∧ a.isPurse then none else holds x)
        else answer = .Err .NotEmpty ∧ g' = g

/-- `purses` counts the purses that are there. -/
def PursesAreCounted : Prop :=
  ∀ steps g holds, Few steps → After steps g → Says g holds →
    ∃ n, g.purses = ok n ∧ ∃ all : List Account, all.Nodup ∧ n.val = all.length ∧
      ∀ a, a ∈ all ↔ a.isPurse ∧ holds a ≠ none

end rules.gold
