import Rules.Funs
open Aeneas Aeneas.Std Result WP

/-! `Aims` says who aims at whom, and who has a turn in a round. For any number of people and steps:

- everybody aims at one or at nobody, and never at themselves;
- the list is in the order in which they began;
- in a round nobody has two turns, and nobody has one who began or stopped in it.

What is assumed: fewer than `usize::MAX` aim when somebody begins. The proofs know nothing of memory
running out. -/

namespace rules.aims
open rules.handles (Birth)

deriving instance DecidableEq for Aim, Beginning

/-- All who aim, and at whom. Whoever began first is first. -/
def Aims.list (a : Aims) : List Aim := a.all.val

/-- Those of them who wait for a turn in this round. The last one is next. -/
def Aims.wait (a : Aims) : List Aim := a.list.take a.waiting.val

/-- What always holds: nobody is there twice, nobody aims at themselves, and only those who are there
wait. A new one is so, and every step keeps it. -/
structure Aims.Sound (a : Aims) : Prop where
  once : (a.list.map (·.who)).Nodup
  apart : ∀ x ∈ a.list, x.who ≠ x.at
  waits : a.waiting.val ≤ a.list.length

def NewIsEmpty : Prop := Aims.new ⦃ a => a.Sound ∧ a.list = [] ⦄

/-- `at` says at whom somebody aims, if they do. -/
def AtSaysWhom : Prop := ∀ a : Aims, a.Sound → ∀ who,
  a.at who ⦃ found => ∀ one, found = some one ↔ ⟨who, one⟩ ∈ a.list ⦄

/-- `last_at` says who of those who aim at somebody began last. -/
def LastAtIsTheLast : Prop := ∀ (a : Aims) (one : Birth),
  a.last_at one ⦃ found => found = ((a.list.filter (·.at = one)).getLast?).map (·.who) ⦄

/-- Whoever begins comes to the end, and has no turn in this round. Whoever aims already does not begin,
and nobody aims at themselves: then nothing changes. -/
def WhoeverBeginsIsLast : Prop := ∀ a : Aims, a.Sound → a.list.length < Usize.max → ∀ who one,
  a.begin who one ⦃ (became, a') => a'.Sound ∧ a'.wait = a.wait ∧
    (became = .Themselves ↔ who = one) ∧
    (became = .Busy ↔ who ≠ one ∧ ∃ x ∈ a.list, x.who = who) ∧
    a'.list = if became = .Begun then a.list ++ [⟨who, one⟩] else a.list ⦄

/-- Whoever turns to another one stays where they are, on the list and in the round, and so does
everybody else. -/
def WhoeverTurnsKeepsTheirPlace : Prop := ∀ a : Aims, a.Sound → ∀ who one,
  a.turn_to who one ⦃ (turned, a') => a'.Sound ∧
    (turned = true ↔ who ≠ one ∧ ∃ x ∈ a.list, x.who = who) ∧
    a'.list = (if turned then a.list.map (fun x => if x.who = who then ⟨who, one⟩ else x) else a.list) ∧
    a'.wait = if turned then a.wait.map (fun x => if x.who = who then ⟨who, one⟩ else x) else a.wait ⦄

/-- Whoever stops is gone from the list and from the round, and nobody else is. -/
def WhoeverStopsIsGone : Prop := ∀ a : Aims, a.Sound → ∀ who,
  a.stop who ⦃ (found, a') => a'.Sound ∧ (∀ one, found = some one ↔ ⟨who, one⟩ ∈ a.list) ∧
    a'.list = a.list.filter (·.who ≠ who) ∧ a'.wait = a.wait.filter (·.who ≠ who) ⦄

/-- In a new round all wait. -/
def AllWaitInANewRound : Prop := ∀ a : Aims, a.Sound →
  a.start_round ⦃ a' => a'.Sound ∧ a'.list = a.list ∧ a'.wait = a.list ⦄

/-- The last of those who wait has a turn, and waits no more. If nobody waits, nobody has one. -/
def TheLastWhoWaitsIsNext : Prop := ∀ a : Aims, a.Sound →
  a.next_turn ⦃ (next, a') => a'.Sound ∧ a'.list = a.list ∧
    next = a.wait.getLast? ∧ a'.wait = a.wait.dropLast ⦄

/-! ## A whole round -/

/-- What can happen in a round. -/
inductive Step where
  | begin (who one : Birth)
  | turn_to (who one : Birth)
  | stop (who : Birth)
  | next

/-- One step, and who has a turn by it. -/
def Aims.step (a : Aims) : Step → Result (Option Birth × Aims)
  | .begin who one => do let (_, a') ← a.begin who one; ok (none, a')
  | .turn_to who one => do let (_, a') ← a.turn_to who one; ok (none, a')
  | .stop who => do let (_, a') ← a.stop who; ok (none, a')
  | .next => do let (next, a') ← a.next_turn; ok (next.map (·.who), a')

/-- These steps, and who has a turn by them, one after the other. -/
def Aims.run (a : Aims) : List Step → Result (List Birth × Aims)
  | [] => ok ([], a)
  | s :: rest => do
    let (turn, a') ← a.step s
    let (turns, last) ← a'.run rest
    ok (turn.toList ++ turns, last)

/-- Whatever happens in a round, nobody has two turns in it, and nobody has one who aimed at nobody when
it began. So it has an end, whoever begins on the way. -/
def OneTurnEach : Prop := ∀ a : Aims, a.Sound → ∀ steps : List Step,
  a.list.length + steps.length < Usize.max →
  (do let a' ← a.start_round; a'.run steps) ⦃ (turns, last) => last.Sound ∧ turns.Nodup ∧
    ∀ who ∈ turns, who ∈ a.list.map (·.who) ⦄

/-- Whoever does not wait, because they had their turn, stopped or have just begun, has no turn in this
round any more, whatever happens. -/
def WhoeverDoesNotWaitHasNoTurn : Prop := ∀ a : Aims, a.Sound → ∀ steps : List Step,
  a.list.length + steps.length < Usize.max →
  a.run steps ⦃ (turns, _) => ∀ who, who ∉ a.wait.map (·.who) → who ∉ turns ⦄

end rules.aims
