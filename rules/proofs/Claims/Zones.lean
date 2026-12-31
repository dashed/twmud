import Rules.Funs
open Aeneas Aeneas.Std Result

/-! B7: Multi-turn zone reset clock accounting, sweep/wake transitions, player protection, and
monster/item spawn-limit enforcement on `rules::zones`. -/

namespace rules.zones

/-- Whether a single zone's clock state, timer count, and `by_hand` flag are consistent with its
file rules (`spec/zones.spock` single-zone projection). -/
def Accounted (rules : Rules) (state : State) (timers : Nat) (by_hand : Bool) : Prop :=
  (rules.mode = 0#i32 → timers = 0) ∧
  (by_hand = false → timers = match state with | .Waits => 1 | _ => 0) ∧
  match state with
  | .Grows age => 0 ≤ age.val ∧ rules.mode ≠ 0#i32
  | .Waits => 0 < timers ∧ rules.mode ≠ 0#i32
  | .Sleeps => rules.can_be_swept = true
  | .Never => rules.mode = 0#i32

/-- Any turn in the life of a zone. -/
inductive Turn where
  | hour
  | fires (asleep empty has_void : Bool)
  | sweeps (asleep empty has_void : Bool)
  | by_hand
  | wakes

/-- Execute one turn on `(state, timers, by_hand)`, returning the next triple. -/
def stepTurn (rules : Rules) (state : State) (timers : Nat) (by_hand : Bool) :
    Turn → Result (State × Nat × Bool)
  | .hour => do
      let (next, posted) ← State.after_an_hour state rules
      ok (next, timers + (if posted then 1 else 0), by_hand)
  | .fires asleep empty has_void => do
      if timers = 0 then
        ok (state, 0, by_hand)
      else
        let due ← State.when_due rules asleep empty has_void
        match due with
        | .Reset next => ok (next, timers - 1, by_hand)
        | .Sweep => ok (.Sleeps, timers - 1, by_hand)
        | .Later => ok (state, timers, by_hand)
  | .sweeps asleep empty has_void => do
      let due ← State.when_due rules asleep empty has_void
      match due with
      | .Sweep => ok (.Sleeps, timers, true)
      | .Reset _ => ok (state, timers, by_hand)
      | .Later => ok (state, timers, by_hand)
  | .by_hand => do
      let next ← State.after_reset rules
      ok (next, timers, true)
  | .wakes => do
      match state with
      | .Sleeps =>
          let next ← State.after_reset rules
          ok (next, timers, by_hand)
      | _ => ok (state, timers, by_hand)

/-- Execute an arbitrary sequence of turns on one zone. -/
def runTurns (rules : Rules) (state : State) (timers : Nat) (by_hand : Bool) :
    List Turn → Result (State × Nat × Bool)
  | [] => ok (state, timers, by_hand)
  | t :: rest => do
      let (s1, n1, b1) ← stepTurn rules state timers by_hand t
      runTurns rules s1 n1 b1 rest

/-- B7 invariants on `rules::zones`:
1. Starting from `State.first rules` with 0 timers, ANY sequence of turns keeps `Accounted` (a
   never-reset zone never posts a timer; without manual resets, at most one timer is pending and
   it exists iff `state = State.Waits`; sleeping requires `can_be_swept`).
2. `State.age` returns `some age` iff `state = State.Grows age`.
3. `State.when_due` protects players: returns `Due.Sweep` iff `empty ∧ can_be_swept ∧ ¬asleep ∧ has_void`,
   and returns `Due.Later` iff `¬empty ∧ mode ≠ 2`.
4. `is_monster_wanted limit count = ok true ↔ count.val < limit.val`.
5. `is_unique` and `is_any_number` match their exact limit codes, and `item_wanted` never admits an
   item with `count > limit` unless `is_any_number limit` or `(first ∧ is_unique limit)`. -/
def ZoneInvariants : Prop :=
  (∀ (rules : Rules) (turns : List Turn),
    ∃ s0 s' n' b',
      State.first rules = ok s0 ∧
      runTurns rules s0 0 false turns = ok (s', n', b') ∧
      Accounted rules s' n' b') ∧
  (∀ (s : State),
    State.age s = ok (match s with | .Grows a => some a | _ => none)) ∧
  (∀ (rules : Rules) (asleep empty has_void : Bool),
    ∃ due,
      State.when_due rules asleep empty has_void = ok due ∧
      (due = .Sweep ↔ empty = true ∧ rules.can_be_swept = true ∧ asleep = false ∧ has_void = true) ∧
      (due = .Later ↔ empty = false ∧ rules.mode ≠ 2#i32)) ∧
  (∀ (limit count : Std.I32),
    is_monster_wanted limit count = ok (decide (count.val < limit.val))) ∧
  (∀ (limit : Std.I32),
    is_unique limit = ok (decide (limit = 0#i32 ∨ limit = 1#i32)) ∧
    is_any_number limit = ok (decide (limit = (-1)#i32 ∨ limit = (-2)#i32))) ∧
  (∀ (limit count : Std.I32) (first always_by_count : Bool) (level roll : Std.I32),
    ∃ wanted,
      item_wanted limit count first always_by_count level roll = ok wanted ∧
      (wanted = true →
        count.val ≤ limit.val ∨
        (limit = (-1)#i32 ∨ limit = (-2)#i32) ∨
        (first = true ∧ (limit = 0#i32 ∨ limit = 1#i32))))

end rules.zones
