import Mathlib.Data.Set.Insert

/-! `spec/timers.spock` for the Rust server (`rust_for_ever` there), once more in Lean, to say that the
code does no more than it allows. It is written without a look at the code. Each step has the name that it
has there, and says of the state after it what it says there.

Two things of the file are not here: `LAST` and `END`, where the model checker stops, and what only the
properties there remember (`#fired`, `#taken_back`, `#new`). -/

namespace model

/-- The pulses in an hour of the game. -/
def HOUR : Nat := 300

structure State (Timer : Type) where
  /-- The pulses that were counted since the server started. -/
  tick : Nat
  /-- The clock when the last pulse began. -/
  now : Int
  /-- From when a pulse begins until it is counted. -/
  begun : Bool
  /-- From when it is counted until its last timer has gone off. -/
  busy : Bool
  waits : Set Timer
  /-- Those that wait for a time of the clock, and not for a pulse. -/
  by_clock : Set Timer
  due : Timer → Int
  /-- The first request is 1, and a timer that nobody has asked for yet has 0. -/
  order : Timer → Nat
  asked : Nat
  /-- Those that are for somebody or something that has left the game. -/
  unwanted : Set Timer
  /-- The one that the game is told of now. -/
  told : Option Timer

namespace State

variable {Timer : Type}

def init (now : Int) : State Timer :=
  { tick := 0, now, begun := false, busy := false, waits := ∅, by_clock := ∅, due := fun _ => 0,
    order := fun _ => 0, asked := 0, unwanted := ∅, told := none }

/-! ## Which one is next -/

/-- Its pulse or its time has come. -/
def is_ripe (s : State Timer) (t : Timer) : Prop :=
  (t ∈ s.by_clock ∧ s.due t ≤ s.now) ∨ (t ∉ s.by_clock ∧ s.due t ≤ s.tick)

def is_forgotten (s : State Timer) (t : Timer) : Prop := t ∈ s.unwanted ∧ s.is_ripe t

def rings (s : State Timer) (t : Timer) : Prop := t ∈ s.waits ∧ s.is_ripe t ∧ t ∉ s.unwanted

/-- Those of a pulse come before those of a time. Of two that are due together, the one that was asked for
last comes first. -/
def is_before (s : State Timer) (t u : Timer) : Prop :=
  (t ∉ s.by_clock ∧ u ∈ s.by_clock) ∨
  ((t ∈ s.by_clock ↔ u ∈ s.by_clock) ∧
    (s.due t < s.due u ∨ s.due t = s.due u ∧ s.order u < s.order t))

def comes_first (s : State Timer) (t : Timer) : Prop :=
  s.rings t ∧ ∀ u, u ≠ t → s.rings u → s.is_before t u

/-! ## The steps -/

section
variable [DecidableEq Timer]

def ask_pulses (s : State Timer) (t : Timer) (ahead : Nat) (after : State Timer) : Prop :=
  s.order t = 0 ∧ ahead < HOUR ∧ after = { s with
    waits := insert t s.waits
    due := Function.update s.due t (s.tick + (if ahead = 0 then HOUR - 1 else ahead : Nat))
    order := Function.update s.order t (s.asked + 1)
    asked := s.asked + 1 }

def ask_seconds (s : State Timer) (t : Timer) (seconds : Int) (after : State Timer) : Prop :=
  s.order t = 0 ∧ 0 < seconds ∧ after = { s with
    waits := insert t s.waits
    by_clock := insert t s.by_clock
    due := Function.update s.due t (s.now + seconds)
    order := Function.update s.order t (s.asked + 1)
    asked := s.asked + 1 }

end

/-- One that has gone off, or was taken back before, cannot be taken back. -/
def cancel (s : State Timer) (t : Timer) (after : State Timer) : Prop :=
  t ∈ s.waits ∧ after = { s with waits := s.waits \ {t} }

/-- What this timer is for leaves the game. -/
def leaves (s : State Timer) (t : Timer) (after : State Timer) : Prop :=
  t ∈ s.waits ∧ t ∉ s.unwanted ∧ after = { s with unwanted := insert t s.unwanted }

/-- A pulse begins, and the clock is read. What the players do now is still done in the pulse before. -/
def begin (s : State Timer) (clock : Int) (after : State Timer) : Prop :=
  s.begun = false ∧ s.busy = false ∧ after = { s with now := clock, begun := true, told := none }

/-- The pulse is counted. -/
def count (s : State Timer) (after : State Timer) : Prop :=
  s.begun = true ∧ after = { s with tick := s.tick + 1, begun := false, busy := true, told := none }

/-- The next timer goes off, and those before it that nobody wants any more are forgotten. Or there is
none, and the timers of this pulse are over. -/
def go (s : State Timer) (after : State Timer) : Prop :=
  s.busy = true ∧
  (((∀ t, ¬ s.rings t) ∧ after = { s with
      busy := false
      told := none
      waits := {t | t ∈ s.waits ∧ ¬ s.is_forgotten t} }) ∨
   ∃ t, s.comes_first t ∧ after = { s with
      waits := {u | u ∈ s.waits ∧ u ≠ t ∧ ¬ (s.is_forgotten u ∧ s.is_before u t)}
      told := some t })

end State
end model
