import Claims.Table
open Aeneas Aeneas.Std Result WP

/-! A timer goes off once, in its time, and not for who is gone: for any number of timers that are asked
for, taken back and waited for, in any order. The names are those of `spec/timers.spock`.

What is assumed: there are fewer than `usize::MAX` steps. -/

namespace rules.timers

variable {T : Type}

/-! ## What should happen, written without a look at the code -/

/-- Its pulse or its time has come. -/
def Due.has_come (pulse : U64) (now : I64) : Due → Prop
  | .Pulse due => due.val ≤ pulse.val
  | .Time due => due.val ≤ now.val

/-- Which of two that are due goes off before the other. Those for a pulse come before those for a time,
and then what was due first. Of two that are due together, the one that was asked for last comes first. -/
def Timer.is_before (one other : Timer) : Prop := match one.due, other.due with
  | .Pulse a, .Pulse b => a.val < b.val ∨ a.val = b.val ∧ other.number.val < one.number.val
  | .Pulse _, .Time _ => True
  | .Time _, .Pulse _ => False
  | .Time a, .Time b => a.val < b.val ∨ a.val = b.val ∧ other.number.val < one.number.val

/-- What can happen. -/
inductive Step (T : Type)
  /-- Somebody asks for a timer. -/
  | ask (due : Due) (what : T)
  /-- What a timer is for has another name now. -/
  | change (timer : Timer) (what : T)
  /-- Somebody takes one back. -/
  | cancel (timer : Timer)
  /-- The game wants the next one, in this pulse, which began at this time. `there` says of what a timer
  is for whether it is still in the game. -/
  | next (pulse : U64) (now : I64) (there : T → Bool)

/-- What somebody is told. -/
inductive Answer (T : Type)
  | asked (timer : Timer)
  | changed
  | cancelled (what : Option T)
  | next (found : Option (Timer × T))

/-- How many were ever asked for, and what those are for that wait. -/
structure Book (T : Type) where
  asked : Nat
  waits : Timer → Option T

def Book.empty (T : Type) : Book T := ⟨0, fun _ => none⟩

/-- Nothing has changed but what this timer is for, or whether it waits. -/
def Book.Sets (book after : Book T) (timer : Timer) (what : Option T) : Prop :=
  after.waits timer = what ∧ ∀ other, other ≠ timer → after.waits other = book.waits other

/-- What has to come of a step: this answer, and this book after it. -/
def Book.Does (book : Book T) : Step T → Answer T → Book T → Prop
  -- It waits, and never was there such a timer before.
  | .ask due what, answer, after => ∃ timer, answer = .asked timer ∧ timer.due = due ∧
      timer.number.val = book.asked ∧ after.asked = book.asked + 1 ∧
      book.Sets after timer (some what)
  -- It is for that if it still waits.
  | .change timer what, answer, after => answer = .changed ∧ after.asked = book.asked ∧
      book.Sets after timer ((book.waits timer).map fun _ => what)
  -- It waits no more, and whoever takes it back hears what it was for if it still did.
  | .cancel timer, answer, after => answer = .cancelled (book.waits timer) ∧ after.asked = book.asked ∧
      book.Sets after timer none
  -- One goes off, or none.
  | .next pulse now there, answer, after => ∃ found, answer = .next found ∧ after.asked = book.asked ∧
      match found with
      -- It has waited, it is due, and what it is for is there. What was due before it was for the gone.
      -- All these are forgotten, and it waits no more itself.
      | some (timer, what) => book.waits timer = some what ∧ timer.due.has_come pulse now ∧ there what ∧
          (∀ other gone, book.waits other = some gone → other.due.has_come pulse now →
            other.is_before timer → there gone = false) ∧
          ∀ other, (other = timer ∨ other.due.has_come pulse now ∧ other.is_before timer →
              after.waits other = none) ∧
            (other ≠ timer → ¬ (other.due.has_come pulse now ∧ other.is_before timer) →
              after.waits other = book.waits other)
      -- Whatever is due is for the gone, and is forgotten.
      | none => (∀ other gone, book.waits other = some gone → other.due.has_come pulse now →
            there gone = false) ∧
          ∀ other, (other.due.has_come pulse now → after.waits other = none) ∧
            (¬ other.due.has_come pulse now → after.waits other = book.waits other)

/-- What has to come of these steps, one after the other. -/
inductive Book.Kept : List (Step T) → List (Answer T) → Book T → Prop
  | start : Book.Kept [] [] (Book.empty T)
  | step {steps answers book s answer after} : Book.Kept steps answers book →
      book.Does s answer after → Book.Kept (steps ++ [s]) (answers ++ [answer]) after

/-! ## What the code does -/

/-- Something that answers whether something is there, for the code. -/
@[reducible]
def asks : core.ops.function.Fn (T → Bool) T Bool where
  FnMutInst := {
    FnOnceInst := { call_once := fun there what => ok (there what) }
    call_mut := fun there what => ok (there what, there) }
  call := fun there what => ok (there what)

/-- The steps as the code does them. -/
def Timers.step (t : Timers T) : Step T → Result (Answer T × Timers T)
  | .ask due what => do let (timer, t') ← t.ask due what; ok (.asked timer, t')
  | .change timer what => do
    let (found, back) ← t.get_mut timer
    match found with
    | none => ok (.changed, back none)
    | some _ => ok (.changed, back (some what))
  | .cancel timer => do let (what, t') ← t.cancel timer; ok (.cancelled what, t')
  | .next pulse now there => do let (found, t') ← t.next asks pulse now there; ok (.next found, t')

def Timers.run (t : Timers T) : List (Step T) → Result (List (Answer T) × Timers T)
  | [] => ok ([], t)
  | s :: rest => do
    let (answer, t') ← t.step s
    let (answers, t'') ← t'.run rest
    ok (answer :: answers, t'')

/-- `t` is what the code has after these steps, and `answers` is what it said to each. -/
def After (steps : List (Step T)) (answers : List (Answer T)) (t : Timers T) : Prop :=
  (do let t ← Timers.new T; t.run steps) = ok (answers, t)

/-! ## The claims -/

/-- The code always answers: no sequence of steps makes it panic or run for ever. -/
def EveryStepIsDone (T : Type) : Prop := ∀ steps : List (Step T), steps.length < Usize.max →
  ∃ answers t, After steps answers t

/-- Whatever happens, the code answers as the book has to be kept. And `at` goes through all that wait, each
once, in the order in which they go off; `len` counts them. -/
def TheBookIsKept (T : Type) : Prop := ∀ (steps : List (Step T)) answers t,
  steps.length < Usize.max → After steps answers t →
    ∃ book, Book.Kept steps answers book ∧ ∃ all : List (Timer × T),
      all.Pairwise (fun one other => one.1.is_before other.1) ∧
      (∀ timer what, (timer, what) ∈ all ↔ book.waits timer = some what) ∧
      (∀ place, t.at place = ok all[place.val]?) ∧ ∃ len, t.len = ok len ∧ len.val = all.length

/-- Each goes off at most once. -/
def EachGoesOffOnce (T : Type) : Prop := ∀ (steps : List (Step T)) answers t,
  steps.length < Usize.max → After steps answers t →
    answers.Pairwise fun one other => ∀ timer what what',
      one = .next (some (timer, what)) → other ≠ .next (some (timer, what'))

/-- Who asks gets a timer that nobody had before. So nobody can take back what another one asked for. -/
def EachTimerIsNew (T : Type) : Prop := ∀ (steps : List (Step T)) answers t,
  steps.length < Usize.max → After steps answers t →
    answers.Pairwise fun one other => ∀ timer, one = .asked timer → other ≠ .asked timer

/-- What was asked for and then taken back does not go off after that. -/
def NoneGoesOffThatWasTakenBack (T : Type) : Prop :=
  ∀ (before after : List (Step T)) answers answers' t timer,
    (before ++ .cancel timer :: after).length < Usize.max → answers.length = before.length →
    After (before ++ .cancel timer :: after) (answers ++ answers') t → Answer.asked timer ∈ answers →
      ∀ what, Answer.next (some (timer, what)) ∉ answers'

/-- After these steps, with these answers, the timer is for this: it was asked for with it, or that is what
it was changed to last. -/
def IsFor (done : List (Step T × Answer T)) (timer : Timer) (what : T) : Prop :=
  ∃ before step answer later, done = before ++ (step, answer) :: later ∧
    (step = .ask timer.due what ∧ answer = .asked timer ∨ step = .change timer what) ∧
    ∀ one ∈ later, ∀ other, one.1 ≠ .change timer other

/-- What goes off is due, and is told with what it is for, and that is in the game. -/
def NoneIsEarlyOrForTheGone (T : Type) : Prop :=
  ∀ (steps : List (Step T)) answers t pulse now there timer what,
    (steps ++ [Step.next pulse now there]).length < Usize.max →
    After (steps ++ [.next pulse now there]) (answers ++ [.next (some (timer, what))]) t →
      timer.due.has_come pulse now ∧ IsFor (steps.zip answers) timer what ∧ there what = true

/-- Whoever is told that nothing more is due knows this of each timer that was ever asked for and is due: it
has gone off, or was taken back, or the game was asked, when it was due, whether what it was for then was
there, and said no. -/
def NoneIsLate (T : Type) : Prop :=
  ∀ (steps : List (Step T)) answers t pulse now there timer,
    (steps ++ [Step.next pulse now there]).length < Usize.max →
    After (steps ++ [.next pulse now there]) (answers ++ [.next none]) t →
    Answer.asked timer ∈ answers → timer.due.has_come pulse now →
      (∃ what, Answer.next (some (timer, what)) ∈ answers) ∨ Step.cancel timer ∈ steps ∨
      ∃ before p n asked answer later what,
        steps.zip answers ++ [(.next pulse now there, .next none)] =
          before ++ (.next p n asked, answer) :: later ∧
        IsFor before timer what ∧ timer.due.has_come p n ∧ asked what = false

/-- Of two that go off in the same pulse, the first one is before the other, whatever was done in between.
Only one that was asked for in between can be late for its place. Players see that in the order of what they
read. -/
def TheNewestGoesFirst (T : Type) : Prop :=
  ∀ (steps between : List (Step T)) answers answers' t pulse now there there' one other,
    (steps ++ Step.next pulse now there :: between ++ [Step.next pulse now there']).length < Usize.max →
    answers.length = steps.length →
    After (steps ++ .next pulse now there :: between ++ [.next pulse now there'])
      (answers ++ .next (some one) :: answers' ++ [.next (some other)]) t →
      one.1.is_before other.1 ∨ Answer.asked other.1 ∈ answers'

/-- And all that is so for whatever the game asks with, if it always answers. -/
def AnybodyMayAsk (T : Type) : Prop := ∀ (t : Timers T) (F : Type) (inst : core.ops.function.Fn F T Bool)
  (f : F) (there : T → Bool), (∀ what, inst.call f what = ok (there what)) →
    ∀ pulse now, t.next inst pulse now f = t.next asks pulse now there

end rules.timers
