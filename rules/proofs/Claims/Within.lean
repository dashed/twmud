import Rules.Funs
open Aeneas Aeneas.Std Result WP

/-! `Within` says who is with whom. For any steps, in any order, by any number of members:

- each member is with one holder or with none, and both ends say the same;
- the members of a holder are in the order in which they came, the last one first;
- whoever moves changes nothing for anybody else;
- nobody is with themselves, over any number of others.

What is assumed: fewer than `usize::MAX` steps. The proofs know nothing of memory running out. -/

namespace rules.within
open rules.handles (Birth)

deriving instance DecidableEq for Holder

/-- What can be done to it. -/
inductive Step where
  | put (member : Birth) (holder : Holder)
  | take (member : Birth)
  | clear (holder : Holder)

def Within.step (w : Within) : Step → Result Within
  | .put member holder => do let (_, w') ← w.put member holder; ok w'
  | .take member => do let (_, w') ← w.take member; ok w'
  | .clear holder => do let (_, w') ← w.clear holder; ok w'

def Within.run (w : Within) : List Step → Result Within
  | [] => ok w
  | s :: rest => do let w' ← w.step s; w'.run rest

/-- `w` is what a new one is after these steps. -/
def After (steps : List Step) (w : Within) : Prop := (do let w ← Within.new; w.run steps) = ok w

/-- What the code says when it is asked: of each member the holder, and of each holder the members. -/
structure Says (w : Within) (holder : Birth → Option Holder) (members : Holder → List Birth) : Prop where
  holder : ∀ m, w.holder m = ok (holder m)
  members : ∀ h, ∃ found, w.members h = ok found ∧ found.val.map (·.value) = members h

/-- `a` is `b`, or is with somebody who is with `b`, over any number. -/
inductive Leads (holder : Birth → Option Holder) : Birth → Birth → Prop where
  | here (a : Birth) : Leads holder a a
  | over {a b c : Birth} : holder a = some (.Member c) → Leads holder c b → Leads holder a b

/-- Whatever is done, it is done: every function comes back and none panics. -/
def EveryStepIsDone : Prop :=
  ∀ steps : List Step, steps.length < Usize.max → ∃ w, After steps w

/-- Whoever is asked answers, and both ends say the same: a member is on the list of the holder that they
are with, once, and on no other list. -/
def BothEndsAgree : Prop :=
  ∀ steps w, steps.length < Usize.max → After steps w → ∃ holder members, Says w holder members ∧
    (∀ h, (members h).Nodup) ∧ ∀ m h, m ∈ members h ↔ holder m = some h

/-- Nobody is with themselves, over any number of others. -/
def NothingIsInItself : Prop :=
  ∀ steps w holder members, steps.length < Usize.max → After steps w → Says w holder members →
    ∀ m c, holder m = some (.Member c) → ¬ Leads holder c m

/-- Whoever goes to a holder is the first there, and says where they were. For everybody else nothing
changes, neither the holder nor the order on any list. It is refused only when the member would be with
themselves, and then nothing changes at all. -/
def OneThingMoves : Prop :=
  ∀ steps w holder members, steps.length < Usize.max → After steps w → Says w holder members →
    ∀ m h,
      ((∃ c, h = .Member c ∧ Leads holder c m) ∧ w.put m h = ok (.Err (), w)) ∨
      ((∀ c, h = .Member c → ¬ Leads holder c m) ∧ ∃ w', w.put m h = ok (.Ok (holder m), w') ∧
        Says w' (fun x => if x = m then some h else holder x)
          (fun k => if k = h then m :: (members k).filter (· ≠ m) else (members k).filter (· ≠ m)))

/-- Whoever is taken away is with nobody, and says where they were. For everybody else nothing changes. -/
def WhatIsTakenIsNowhere : Prop :=
  ∀ steps w holder members, steps.length < Usize.max → After steps w → Says w holder members →
    ∀ m, ∃ w', w.take m = ok (holder m, w') ∧
      Says w' (fun x => if x = m then none else holder x) (fun k => (members k).filter (· ≠ m))

/-- `clear` gives all members of a holder, in their order, and they are with nobody afterwards. For
everybody else nothing changes. -/
def ClearTakesAll : Prop :=
  ∀ steps w holder members, steps.length < Usize.max → After steps w → Says w holder members →
    ∀ h, ∃ gone w', w.clear h = ok (gone, w') ∧ gone.val = members h ∧
      Says w' (fun x => if holder x = some h then none else holder x)
        (fun k => if k = h then [] else members k)

/-- The other questions fit to these: `first` is the head of the list, `leads_to` goes from holder to
holder, `all` has everybody who is with somebody, once, and `len` counts them. -/
def EveryAnswerFits : Prop :=
  ∀ steps w holder members, steps.length < Usize.max → After steps w → Says w holder members →
    (∀ h, w.first h = ok (members h).head?) ∧
    (∀ a b, ∃ leads, w.leads_to a b = ok leads ∧ (leads = true ↔ Leads holder a b)) ∧
    ∃ all len, w.all = ok all ∧ w.len = ok len ∧ len.val = all.val.length ∧
      (all.val.map (·.value)).Nodup ∧ ∀ m, m ∈ all.val.map (·.value) ↔ holder m ≠ none

end rules.within
