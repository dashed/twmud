import Claims.Timers
import Claims.TimersModel
import Mathlib.Logic.Relation
open Aeneas Aeneas.Std Result

/-! The timers as the game uses them: each step of theirs is one that `spec/timers.spock` allows, and what
is due goes off in the end. For any number of timers, and of steps in any order.

The timers are the translated Rust code. What is around them is not: `Heart` in `game/src/pulse.rs`, which
counts the pulses, and the rest of the game. What these two do is written here by hand, as `Game.does`, and
what is **assumed** of them as `Game.May`. Beside that, there are fewer than `usize::MAX` steps. -/

namespace rules.timers

variable {T : Type}

/-! ## The game around the timers -/

/-- What `Heart` has, and what of the game counts here. -/
structure Game (T : Type) where
  timers : Timers T
  tick : U64
  now : I64
  /-- From when a pulse begins until it is counted, and from then until its last timer has gone off. -/
  begun : Bool
  busy : Bool
  /-- All that has left the game. It never comes back: somebody new is another one. -/
  gone : Set T

def Game.start (timers : Timers T) (now : I64) : Game T :=
  { timers, tick := 0#u64, now, begun := false, busy := false, gone := ∅ }

inductive Act (T : Type)
  /-- `Heart::in_pulses`, when it is worked out how many pulses that are. -/
  | in_pulses (ahead : U64) (what : T)
  | in_seconds (seconds : I64) (what : T)
  | cancel (timer : Timer)
  /-- `Heart::rename`, for one timer. -/
  | rename (timer : Timer) (what : T)
  /-- Somebody or something leaves the game. -/
  | leaves (what : T)
  /-- `Heart::begin`: the next pulse begins, and the clock shows this. -/
  | begin (clock : I64)
  /-- `Heart::advance` comes to the place where the pulse is counted. -/
  | count
  /-- `Heart::advance` is at the timers, and asks for the next. -/
  | go

/-- The timer is one of those that wait, and it is for this. -/
def Timers.Waits (t : Timers T) (timer : Timer) (what : T) : Prop :=
  ∃ place, t.at place = ok (some (timer, what))

/-- **What is assumed** of `Heart` and of the game: when they do what. -/
def Game.May (g : Game T) : Act T → Prop
  -- Kani proves this of the pulses ahead: `a_timer_is_less_than_an_hour_ahead` in game/src/pulse.rs.
  | .in_pulses ahead _ => 0 < ahead.val ∧ ahead.val < 300 ∧ g.tick.val + ahead.val ≤ U64.max
  | .in_seconds seconds _ => 0 < seconds.val ∧ g.now.val + seconds.val ≤ I64.max
  | .cancel _ => True
  -- It is another name of the same: both are there, or none.
  | .rename timer what => ∀ was, g.timers.Waits timer was → (was ∈ g.gone ↔ what ∈ g.gone)
  | .leaves _ => True
  -- A pulse is counted when it has begun, then the timers have their turn until there is no more, and only
  -- then the next one begins.
  | .begin _ => g.begun = false ∧ g.busy = false
  | .count => g.begun = true ∧ g.tick.val < U64.max
  | .go => g.busy = true

open Classical in
/-- What they do then, with the code of the timers. The answer is the timer that somebody has asked for, or
the one that goes off. -/
noncomputable def Game.does (g : Game T) : Act T → Result (Option Timer × Game T)
  | .in_pulses ahead what => do
    let due ← g.tick + ahead
    let (timer, timers) ← g.timers.ask (.Pulse due) what
    ok (some timer, { g with timers })
  | .in_seconds seconds what => do
    let due ← g.now + seconds
    let (timer, timers) ← g.timers.ask (.Time due) what
    ok (some timer, { g with timers })
  | .cancel timer => do
    let (_, timers) ← g.timers.cancel timer
    ok (none, { g with timers })
  | .rename timer what => do
    let (_, timers) ← g.timers.step (.change timer what)
    ok (none, { g with timers })
  | .leaves what => ok (none, { g with gone := insert what g.gone })
  | .begin clock => ok (none, { g with now := clock, begun := true })
  | .count => do
    let tick ← g.tick + 1#u64
    ok (none, { g with tick, begun := false, busy := true })
  | .go => do
    let (found, timers) ← g.timers.next asks g.tick g.now fun what => decide (what ∉ g.gone)
    match found with
    | some (timer, _) => ok (some timer, { g with timers })
    | none => ok (none, { g with timers, busy := false })

/-- What was done from one game to a later one, and answered. -/
inductive Game.Then (g : Game T) : List (Act T × Option Timer) → Game T → Prop
  | nothing : Game.Then g [] g
  | step {done g' act answer g''} : Game.Then g done g' → g'.May act → g'.does act = ok (answer, g'') →
      Game.Then g (done ++ [(act, answer)]) g''

/-- What was done since the start of the server. -/
def Game.After (done : List (Act T × Option Timer)) (g : Game T) : Prop :=
  ∃ timers now, Timers.new T = ok timers ∧ (Game.start timers now).Then done g

/-! ## The model beside it -/

/-- The model is where the game is. A timer has there the number of the request. -/
structure Shows (s : model.State Nat) (g : Game T) : Prop where
  tick : s.tick = g.tick.val
  now : s.now = g.now.val
  begun : s.begun = g.begun
  busy : s.busy = g.busy
  waits : ∀ n, n ∈ s.waits ↔ ∃ timer what, timer.number.val = n ∧ g.timers.Waits timer what
  due : ∀ timer what, g.timers.Waits timer what → match timer.due with
    | .Pulse due => timer.number.val ∉ s.by_clock ∧ s.due timer.number.val = due.val
    | .Time due => timer.number.val ∈ s.by_clock ∧ s.due timer.number.val = due.val
  order : ∀ timer what, g.timers.Waits timer what → s.order timer.number.val = timer.number.val + 1
  unwanted : ∀ timer what, g.timers.Waits timer what →
    (timer.number.val ∈ s.unwanted ↔ what ∈ g.gone)

/-- Which step of the model it is that the game does here, with this answer. -/
def Act.Is (act : Act T) (g : Game T) (answer : Option Timer) (s after : model.State Nat) : Prop :=
  match act, answer with
  -- Somebody may ask for what is gone already. That is as if it left at once.
  | .in_pulses ahead what, some timer => ∃ asked, s.ask_pulses timer.number.val ahead.val asked ∧
      (what ∉ g.gone ∧ after = asked ∨ what ∈ g.gone ∧ asked.leaves timer.number.val after)
  | .in_seconds seconds what, some timer => ∃ asked, s.ask_seconds timer.number.val seconds.val asked ∧
      (what ∉ g.gone ∧ after = asked ∨ what ∈ g.gone ∧ asked.leaves timer.number.val after)
  -- Whoever takes back one that waits no more changes nothing.
  | .cancel timer, none => (∃ what, g.timers.Waits timer what) ∧ s.cancel timer.number.val after ∨
      (∀ what, ¬ g.timers.Waits timer what) ∧ after = s
  -- The model does not know what a timer is for.
  | .rename _ _, none => after = s
  -- There, each timer that is for it has this step of its own, one after the other.
  | .leaves _, none => Relation.ReflTransGen (fun s after => ∃ t, model.State.leaves s t after) s after
  | .begin clock, none => s.begin clock.val after
  | .count, none => s.count after
  | .go, timer => s.go after ∧ after.told = timer.map (·.number.val)
  | _, _ => False

/-- The game and the model, step by step side by side since the start. -/
inductive Alongside : List (Act T × Option Timer) → Game T → model.State Nat → Prop
  | start {timers} (now : I64) : Timers.new T = ok timers →
      Alongside [] (Game.start timers now) (.init now.val)
  | step {done g s act answer g' s'} : Alongside done g s → g.May act → g.does act = ok (answer, g') →
      act.Is g answer s s' → Shows s' g' → Alongside (done ++ [(act, answer)]) g' s'

/-! ## The claims -/

/-- The code does no more than the model allows. Wherever the game has come with the model beside it, the
model is where the game is. And whatever the game does next, the code answers, and the model has a step for
it, with the same answer, after which it is again where the game is. So there is a way through the model for
all that the game can do. -/
def EachStepIsOneOfTheModel (T : Type) : Prop := ∀ done (g : Game T) s,
  done.length < Usize.max → Alongside done g s → Shows s g ∧
    ∀ act, g.May act → ∃ answer g' s', g.does act = ok (answer, g') ∧ act.Is g answer s s' ∧ Shows s' g'

/-- A pulse ends: however much is asked for while it lasts, no more timers go off in it than waited when it
was counted. So `Heart` is soon told that there is no more. What is assumed for that is that the game does
what a timer is for, and comes back. -/
def APulseEnds (T : Type) : Prop := ∀ before later (g g' : Game T) len,
  (before ++ later).length < Usize.max → Game.After before g → g.Then later g' →
  g.busy = true → (∀ step ∈ later, step.1 ≠ .count) → g.timers.len = ok len →
    (later.filter fun step => step.2.isSome && step.1 matches .go).length ≤ len.val

/-- What is due goes off in the end. When 299 more pulses are over, or one is over that began when the clock
showed the time or later, then a timer that waited before has gone off, or was taken back, or what it is for
is gone. What is assumed for that is that `Heart` goes on, pulse after pulse, and for a time that the clock
gets there. -/
def WhatIsDueGoesOffInTheEnd (T : Type) : Prop := ∀ before later (g g' : Game T) timer what,
  (before ++ later).length < Usize.max → Game.After before g → g.Then later g' →
  g.timers.Waits timer what → g'.begun = false → g'.busy = false →
  (match timer.due with
    | .Pulse _ => 299 ≤ (later.filter fun step => step.1 matches .count).length
    | .Time due => due.val ≤ g'.now.val) →
    (.go, some timer) ∈ later ∨ (.cancel timer, none) ∈ later ∨
      ∃ called ∈ g'.gone, called = what ∨ (.rename timer called, none) ∈ later

end rules.timers
