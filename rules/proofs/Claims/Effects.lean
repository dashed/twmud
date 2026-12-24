import Rules.Funs
open Aeneas Aeneas.Std Result WP

/-! What effects and items give ends with them: for any number of effects and items. The names are
those of `spec/flags.spock` and `spec/effects.spock`.

What is assumed: before something comes in, there are fewer than `usize::MAX` effects, and fewer than
2^64 have ever begun; and effects and worn changes together fit in one list. -/

namespace rules.effects

/-! ## What the words mean, written without a look at the code -/

/-- One flag: a bit in one of the five sets. -/
inductive Flag
  | affected (bit : Nat)
  | more (bit : Nat)
  | resistant (bit : Nat)
  | immune (bit : Nat)
  | susceptible (bit : Nat)

/-- The flag is one of these. -/
def change.Flags.has (flags : change.Flags) : Flag → Prop
  | .affected bit => flags.affected.val.testBit bit
  | .more bit => flags.more.val.testBit bit
  | .resistant bit => flags.immunity.resistant.val.testBit bit
  | .immune bit => flags.immunity.immune.val.testBit bit
  | .susceptible bit => flags.immunity.susceptible.val.testBit bit

/-- An effect or an item that changes this gives the flag. -/
def change.Change.gives (c : change.Change) (flag : Flag) : Prop :=
  ∃ flags, change.Change.impl.flags c = ok flags ∧ flags.has flag

/-- It makes somebody seem to be of another guild. -/
def change.Change.isOfGuild (c : change.Change) : Prop := change.On.of c.on = ok .Guild

variable {W : Type}

/-- The changes of all effects, from the newest to the oldest. -/
def Effects.all (e : Effects W) : List change.Change := e.list.val.map (fun one => one.2.change)

/-- The ids of all effects, from the newest to the oldest. -/
def Effects.ids (e : Effects W) : List Nat := e.list.val.map (fun one => one.1.val)

/-- Every effect has an id of its own, which is below the next one that is given. A new list is so, and
every step keeps it. -/
def Effects.Ordered (e : Effects W) : Prop :=
  e.ids.Pairwise (· > ·) ∧ ∀ id ∈ e.ids, id < e.came.val

/-- There is room for one more. -/
def Effects.HasRoom (e : Effects W) : Prop := e.list.length < Usize.max ∧ e.came.val < U64.max

/-- Something other than effects gives the flag: what somebody is, what they wear, or a hand that set
it. -/
def Effects.givenBesides (e : Effects W) (besides : Besides) (flag : Flag) : Prop :=
  besides.own.has flag ∨ (∃ c ∈ besides.worn.val, c.gives flag) ∨ e.by_hand.has flag

/-! ## Flags

Who cast an effect is said by a `W`, which can be anything, and `copy` is how Rust copies one. -/

variable (W)

/-- A flag is seen if and only if something gives it and nothing holds it down. -/
def TheFlagHasACause : Prop := ∀ (copy : core.marker.Copy W) (e : Effects W) (besides : Besides),
  e.list.length + besides.worn.length ≤ Usize.max →
  e.flags copy besides ⦃ seen => ∀ flag, seen.has flag ↔
    (e.givenBesides besides flag ∨ ∃ c ∈ e.all, c.gives flag) ∧ ¬ e.held_down.has flag ⦄

/-- When a hand sets flags, they are set by hand, and nothing holds them down. -/
def AHandGives : Prop := ∀ (copy : core.marker.Copy W) (e : Effects W) flags,
  e.set copy flags ⦃ e' => e'.list = e.list ∧ e'.came = e.came ∧ ∀ flag,
    (e'.by_hand.has flag ↔ e.by_hand.has flag ∨ flags.has flag) ∧
    (e'.held_down.has flag ↔ e.held_down.has flag ∧ ¬ flags.has flag) ⦄

/-- What takes flags away holds them down, and nothing else is changed. -/
def WhatIsTakenIsHeldDown : Prop := ∀ (copy : core.marker.Copy W) (e : Effects W) flags,
  e.clear copy flags ⦃ e' => e'.list = e.list ∧ e'.came = e.came ∧ ∀ flag,
    (e'.by_hand.has flag ↔ e.by_hand.has flag ∧ ¬ flags.has flag) ∧
    (e'.held_down.has flag ↔ e.held_down.has flag ∨ flags.has flag) ⦄

/-- Whoever goes takes only their own. When an effect ends, no flag comes, and a flag that goes is one
that this effect gave and that nothing else gives. -/
def WhoeverGoesTakesOnlyTheirOwn : Prop := ∀ (copy : core.marker.Copy W) (e e' : Effects W)
  (besides : Besides) id seen seen',
  e.Ordered → e.list.length + besides.worn.length ≤ Usize.max →
  e.«end» copy id = ok (true, e') →
  e.flags copy besides = ok seen → e'.flags copy besides = ok seen' →
  ∀ flag, (seen'.has flag → seen.has flag) ∧
    (seen.has flag → ¬ seen'.has flag →
      (∃ one ∈ e.list.val, one.1 = id ∧ one.2.change.gives flag) ∧
      ¬ e.givenBesides besides flag ∧ ¬ ∃ c ∈ e'.all, c.gives flag)

/-! ## The list -/

/-- `end` takes away the one with this id, and nothing else. The answer is whether it was there. -/
def EndTakesOne : Prop := ∀ (copy : core.marker.Copy W) (e : Effects W), e.Ordered → ∀ id,
  e.«end» copy id ⦃ (was_there, e') => (was_there = true ↔ id.val ∈ e.ids) ∧ e'.Ordered ∧
    e'.list.val = e.list.val.filter (fun one => one.1.val ≠ id.val) ∧
    e'.came = e.came ∧ e'.by_hand = e.by_hand ∧ e'.held_down = e.held_down ⦄

/-- What has ended does nothing: whoever ends it again or comes with its timer, whatever they bring,
changes nothing. -/
def WhatHasEndedDoesNothing : Prop := ∀ (copy : core.marker.Copy W) (e : Effects W) id, id.val ∉ e.ids →
  e.«end» copy id = ok (false, e) ∧
    ∀ caster saves, e.passes copy id caster saves = ok (none, e)

/-- What begins comes first, with an id that nothing ever had, and what it gives is held down no more. -/
def BeginAddsOne : Prop := ∀ (copy : core.marker.Copy W) (e : Effects W), e.Ordered → e.HasRoom → ∀ effect,
  e.begin copy effect ⦃ (id, e') => id = e.came ∧ e'.Ordered ∧
    e'.list.val = (id, effect) :: e.list.val ∧ e'.by_hand = e.by_hand ∧
    ∀ flag, e'.held_down.has flag ↔ e.held_down.has flag ∧ ¬ effect.change.gives flag ⦄

/-- Each effect of a save counts once: those that have an hour left are there, the last of the save
first, each with an id of its own. Nothing is set by hand or held down. -/
def EachEffectCountsOnce : Prop := ∀ (copy : core.marker.Copy W) (kept : Slice lasting.Kept),
  Effects.of_save copy kept ⦃ e => e.Ordered ∧
    e.list.val.map (fun one => (one.2.of, one.2.left, one.2.change)) =
      ((kept.val.filter (fun k => k.left.val ≠ 0)).map (fun k => (k.of, k.left, k.change))).reverse ∧
    ∀ flag, ¬ e.by_hand.has flag ∧ ¬ e.held_down.has flag ⦄

/-- When the hour or the round of an effect is over, that one becomes what `Effect::passes` makes of it,
or goes if it ends. All others stay as they are. -/
def AnHourChangesOne : Prop := ∀ (copy : core.marker.Copy W) (e : Effects W) id effect caster saves,
  e.Ordered →
  (id, effect) ∈ e.list.val →
  e.passes copy id caster saves ⦃ (over, e') => ∃ passed now, effect.passes copy caster saves = ok (passed, now) ∧
    (∃ o, over = some o ∧ o.effect = now ∧ o.paid = passed.paid ∧ o.ends = passed.ends) ∧
    e'.by_hand = e.by_hand ∧ e'.held_down = e.held_down ∧
    e'.list.val = if passed.ends then e.list.val.filter (fun one => one.1.val ≠ id.val)
      else e.list.val.map (fun one => if one.1.val = id.val then (id, now) else one) ⦄

/-- A new list is in order, and every step keeps it so. For `begin`, `end` and `of_save` see above. -/
def EveryStepKeepsTheOrder : Prop := ∀ copy : core.marker.Copy W,
  Effects.new copy ⦃ e => e.Ordered ⦄ ∧ ∀ e : Effects W, e.Ordered →
    (∀ id caster saves, e.passes copy id caster saves ⦃ (_, e') => e'.Ordered ⦄) ∧
    (∀ effect joining, e.HasRoom → e.join copy effect joining ⦃ (_, e') => e'.Ordered ⦄) ∧
    (∀ of, e.end_all_of copy of ⦃ e' => e'.Ordered ∧
      e'.list.val = e.list.val.filter (fun one => one.2.of ≠ of) ⦄) ∧
    e.end_all copy ⦃ e' => e'.Ordered ∧ e'.list.val = [] ⦄ ∧
    e.free copy ⦃ e' => e'.Ordered ⦄ ∧
    e.slap copy ⦃ e' => e'.Ordered ∧ e'.ids = e.ids ⦄ ∧
    (∀ worn, e.list.length + worn.length ≤ Usize.max →
      e.saved copy worn ⦃ e' => e'.list = e.list ∧ e'.came = e.came ∧ e'.by_hand = e.by_hand ⦄)

/-! ## Numbers -/

/-- No order matters: the same changes in another order give the same numbers. Only one of them may be
about the guild, because the last of those counts. -/
def NoOrderMatters : Prop := ∀ (own : numbers.Numbers) (a b : Slice change.Change),
  a.val.Perm b.val → a.val.Pairwise (fun c d => ¬ (c.isOfGuild ∧ d.isOfGuild)) →
  own.changed a = own.changed b

/-- When an effect ends, exactly what it changed is gone: the numbers are those that the own ones and
all other changes give, as if it had never been there. -/
def EndingLeavesNothing : Prop := ∀ (copy : core.marker.Copy W) (e e' : Effects W) (worn : Slice change.Change) id
  (own : numbers.Numbers) (left rest : Slice change.Change),
  e.Ordered → e.list.length + worn.length ≤ Usize.max →
  e.«end» copy id = ok (true, e') →
  (∃ v, e'.changes copy worn = ok v ∧ v.val = left.val) →
  rest.val = (e.list.val.filter (fun one => one.1.val ≠ id.val)).map (fun one => one.2.change)
    ++ worn.val →
  own.changed left = own.changed rest

/-- What began and ended has changed no number, whatever it was. -/
def BeginAndEndLeaveNothing : Prop := ∀ (copy : core.marker.Copy W) (e e' e'' : Effects W)
  (worn : Slice change.Change) (effect : lasting.Effect W) id,
  e.Ordered → e.HasRoom → e.begin copy effect = ok (id, e') → e'.«end» copy id = ok (true, e'') →
  e''.list = e.list ∧ e''.changes copy worn = e.changes copy worn

/-- The numbers always have an answer. -/
def ChangedAnswers : Prop := ∀ (own : numbers.Numbers) (changes : Slice change.Change),
  ∃ seen, own.changed changes = ok seen

end rules.effects
