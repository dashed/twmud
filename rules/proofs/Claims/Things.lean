import Claims.Within
open Aeneas Aeneas.Std Result WP

/-! Each thing is in one place, for as long as it is there: for any steps, in any order, with any number of
things. A place is in another thing, or it is of a kind that `Things` knows only by its number, such as the
floor of a room. From the kind `ONES` on a place takes one thing, as a slot does.

Two things are left to whoever uses it, and not shown here. That what is no thing is there, a room or a
somebody, `Things` cannot know. And a `T` must not say itself which number it has or where it is.

What is assumed: fewer than `usize::MAX` steps. The proofs know nothing of memory running out. -/

namespace rules.things
open rules.handles (Birth)
open rules.within (Holder Leads)

variable {T : Type} {ONES : U8}

/-! ## The steps -/

/-- What can be done to it. -/
inductive Step (T : Type) where
  | add (value : T) (place : Holder)
  /-- Somebody with the number changes the thing. -/
  | change (thing : Birth) (value : T)
  | put (thing : Birth) (place : Holder)
  | remove (thing : Birth)
  | hand_over (places : Slice Holder) (target : Holder)

def Things.step (s : Things T ONES) : Step T → Result (Things T ONES)
  | .add value place => do let (_, s') ← s.add value place; ok s'
  | .change thing value => do
    let (found, back) ← s.get_mut thing
    match found with
    | none => ok (back none)
    | some _ => ok (back (some value))
  | .put thing place => do let (_, s') ← s.put thing place; ok s'
  | .remove thing => do let (_, s') ← s.remove thing; ok s'
  | .hand_over places target => do let (_, s') ← s.hand_over places target; ok s'

def Things.run (s : Things T ONES) : List (Step T) → Result (Things T ONES)
  | [] => ok s
  | one :: rest => do let s' ← s.step one; s'.run rest

/-- `s` is what a new one is after these steps. -/
def After (steps : List (Step T)) (s : Things T ONES) : Prop :=
  (do let s ← Things.new T ONES; s.run steps) = ok s

/-- What the code says when it is asked: what a number finds, where that thing is, and what is in a place,
one after the other. -/
structure Says (s : Things T ONES) (found : Birth → Option T) (place : Birth → Option Holder)
    (members : Holder → List Birth) : Prop where
  get : ∀ b, s.get b = ok (found b)
  place : ∀ b, s.place b = ok (place b)
  members : ∀ h, ∃ list, s.members h = ok list ∧ list.val.map (·.value) = members h

/-- A place that takes one thing. -/
def TakesOne (ONES : U8) (h : Holder) : Prop := ∃ kind b, h = .Other kind b ∧ ONES.val ≤ kind.val

/-- Why nothing more comes to a place, if that is so: the thing that it is in is not there, or it takes one
and has one. -/
inductive Refuses (ONES : U8) (found : Birth → Option T) (members : Holder → List Birth) :
    Holder → Refused → Prop where
  | gone {c : Birth} : found c = none → Refuses ONES found members (.Member c) .Gone
  | taken {h : Holder} : TakesOne ONES h → members h ≠ [] → Refuses ONES found members h .Taken

/-- The place is one of these, or in a thing that is in one of them, over any number of things. -/
inductive IsWith (place : Birth → Option Holder) (places : List Holder) : Holder → Prop where
  | one {h : Holder} : h ∈ places → IsWith place places h
  | over {c : Birth} {h : Holder} : place c = some h → IsWith place places h → IsWith place places (.Member c)

/-! ## The claims

Each is about every `ONES`, so for a place that takes one thing from whatever kind on. -/

variable (T)

/-- **1.** Whatever is done, it is done: every function comes back and none panics. -/
def EveryStepIsDone : Prop :=
  ∀ (ONES : U8) (steps : List (Step T)), steps.length < Usize.max → ∃ s : Things T ONES, After steps s

/-- **2.** A thing is there exactly if it has a place. It is on the list of that place, once, and on no
other. -/
def EachIsInOnePlace : Prop :=
  ∀ (ONES : U8) steps (s : Things T ONES), steps.length < Usize.max → After steps s →
    ∃ found place members, Says s found place members ∧
      (∀ b, found b = none ↔ place b = none) ∧
      (∀ h, (members h).Nodup) ∧ ∀ b h, b ∈ members h ↔ place b = some h

/-- **3.** What a thing is in is there, and nothing is in itself, over any number of others. -/
def WhatItIsInIsThere : Prop :=
  ∀ (ONES : U8) steps (s : Things T ONES) found place members, steps.length < Usize.max → After steps s →
    Says s found place members →
      ∀ b c, place b = some (.Member c) → found c ≠ none ∧ ¬ Leads place c b

/-- **4.** A place that takes one thing has one at most. -/
def OneInASlot : Prop :=
  ∀ (ONES : U8) steps (s : Things T ONES) found place members, steps.length < Usize.max → After steps s →
    Says s found place members → ∀ h, TakesOne ONES h → (members h).length ≤ 1

/-- **5, for what is new.** It gets a number that finds nothing yet and is above all that were given, comes
to its place, and is the first there; nothing else changes. Or it does not come and nothing changes, because
the place refuses it or no number is left. -/
def WhatIsAddedIsFirst : Prop :=
  ∀ (ONES : U8) steps (s : Things T ONES) found place members, steps.length < Usize.max → After steps s →
    Says s found place members → ∀ value h,
      (∃ why, s.add value h = ok (.Err why, s) ∧
        (Refuses ONES found members h why ∨ why = .Full ∧ ∀ why, ¬ Refuses ONES found members h why)) ∨
      ((∀ why, ¬ Refuses ONES found members h why) ∧
        ∃ b s', s.add value h = ok (.Ok b, s') ∧ found b = none ∧ (∀ x, found x ≠ none → x.val < b.val) ∧
          Says s' (fun x => if x = b then some value else found x) (fun x => if x = b then some h else place x)
            (fun k => if k = h then b :: members k else members k))

/-- **5, for what is there.** The thing goes to its place, is the first there, also if it was there before,
and says where it was; nothing else changes. Or nothing changes at all, because it is gone, or would be in
itself, or because the place refuses it. The place in which it is already does not refuse it. -/
def WhatIsPutIsFirst : Prop :=
  ∀ (ONES : U8) steps (s : Things T ONES) found place members, steps.length < Usize.max → After steps s →
    Says s found place members → ∀ b h,
      (∃ why, s.put b h = ok (.Err why, s) ∧
        (why = .Gone ∧ place b = none ∨
          place b ≠ none ∧ place b ≠ some h ∧ Refuses ONES found members h why ∨
          why = .InItself ∧ ∃ c, h = .Member c ∧ Leads place c b)) ∨
      (∃ before s', s.put b h = ok (.Ok before, s') ∧ place b = some before ∧
        (before = h ∨ ∀ why, ¬ Refuses ONES found members h why) ∧
        (∀ c, h = .Member c → ¬ Leads place c b) ∧
        Says s' found (fun x => if x = b then some h else place x)
          (fun k => if k = h then b :: (members k).filter (· ≠ b) else (members k).filter (· ≠ b)))

/-- **6.** The thing and all that is in it go, over any number of things, each once and with what it was.
Nothing else changes. If the thing is gone already, nothing happens.

The order is the one on which a corpse, a save and the log rely: the thing itself, then what was in it, from
the last that came to the first, then what was in the first of those, and so on. So each comes after what it
was in. -/
def WhatIsInItGoesToo : Prop :=
  ∀ (ONES : U8) steps (s : Things T ONES) found place members, steps.length < Usize.max → After steps s →
    Says s found place members → ∀ b, ∃ gone s', s.remove b = ok (gone, s') ∧
      let out := gone.val.map (·.1)
      (∀ one ∈ gone.val, found one.1 = some one.2) ∧ out.Nodup ∧
      (∀ x, x ∈ out ↔ found x ≠ none ∧ Leads place x b) ∧
      (found b ≠ none → out = b :: out.flatMap fun c => members (.Member c)) ∧
      Says s' (fun x => if x ∈ out then none else found x) (fun x => if x ∈ out then none else place x)
        (fun k => (members k).filter (· ∉ out))

/-- **7.** All that is in some places goes to another one, or nothing does. It comes there in the order of the
places, from each the last that came first, and each is put before those that are there. What is in the
things goes along, and nothing else changes. A place that takes one is refused, and so is one that is with
them. -/
def AllAreHandedOver : Prop :=
  ∀ (ONES : U8) steps (s : Things T ONES) found place members, steps.length < Usize.max → After steps s →
    Says s found place members → ∀ (places : Slice Holder) target, places.val.Nodup →
      (∃ why, s.hand_over places target = ok (.Err why, s) ∧
        (Refuses ONES found members target why ∨ why = .Taken ∧ TakesOne ONES target ∨
          why = .InItself ∧ IsWith place places.val target)) ∨
      (∃ s', s.hand_over places target = ok (.Ok (), s') ∧
        (∀ why, ¬ Refuses ONES found members target why) ∧ ¬ TakesOne ONES target ∧ ¬ IsWith place places.val target ∧
        Says s' found
          (fun x => match place x with
            | some h => if h ∈ places.val then some target else some h
            | none => none)
          (fun k => if k = target then (places.val.flatMap members).reverse ++ members target
            else if k ∈ places.val then [] else members k))

/-- **8.** A number finds the thing that it was given for, as whoever had this number left it, or nothing. -/
def ANumberFindsItsThing : Prop :=
  ∀ (ONES : U8) (before after : List (Step T)) value h (s s' s'' : Things T ONES) b,
    (before ++ .add value h :: after).length < Usize.max →
    After before s → s.add value h = ok (.Ok b, s') → s'.run after = ok s'' →
      s''.get b = ok none ∨ s''.get b = ok (some (after.foldl (fun now step => match step with
        | .change x new => if x = b then new else now
        | _ => now) value))

/-- **8.** Once a number finds nothing, it never finds anything again. -/
def WhatIsGoneStaysGone : Prop :=
  ∀ (ONES : U8) (before between after : List (Step T)) value h (s s1 s2 s3 : Things T ONES) b,
    (before ++ .add value h :: between ++ after).length < Usize.max →
    After before s → s.add value h = ok (.Ok b, s1) → s1.run between = ok s2 → s2.get b = ok none →
    s2.run after = ok s3 → s3.get b = ok none

variable {T}

/-- Somebody goes through the things, from the one that comes before `at_` on, and between two of them
anything may happen: `s'` is what is left in the end, `met` are those that they came to, and `steps` is all
that happened. -/
inductive Walk : Things T ONES → Birth → List Birth → List (Step T) → Things T ONES → Prop where
  | done {s : Things T ONES} {at_ : Birth} : s.before at_ = ok none → Walk s at_ [] [] s
  | next {s s1 s' : Things T ONES} {at_ b : Birth} {met : List Birth} {now steps : List (Step T)} :
    s.before at_ = ok (some b) → s.run now = ok s1 → Walk s1 b met steps s' →
      Walk s at_ (b :: met) (now ++ steps) s'

variable (T)

/-- **9.** Whoever goes through them so, from a thing that is there, comes from newer to older things, so to
none twice; to each older one that is there at the beginning and still in the end; and to none that came
since. -/
def WhoeverStaysIsMet : Prop :=
  ∀ (ONES : U8) steps (s s' : Things T ONES) at_ met now, (steps ++ now).length < Usize.max → After steps s →
    s.get at_ ≠ ok none → Walk s at_ met now s' →
      (at_ :: met).Pairwise (fun a b => b.val < a.val) ∧
      (∀ b ∈ met, s.get b ≠ ok none) ∧
      ∀ b : Birth, b.val < at_.val → s.get b ≠ ok none → s'.get b ≠ ok none → b ∈ met

/-- **10.** `at` goes through all that are there, each once, from the oldest to the newest, and `len` counts
them. `first` gives the first in a place, and none if nothing is there. -/
def AllAreGoneThrough : Prop :=
  ∀ (ONES : U8) steps (s : Things T ONES) found place members, steps.length < Usize.max → After steps s →
    Says s found place members →
      (∀ h, s.first h = ok (members h).head?) ∧
      ∃ all : List (Birth × T), all.Pairwise (fun a b => a.1.val < b.1.val) ∧
        (∀ b value, (b, value) ∈ all ↔ found b = some value) ∧
        (∀ nth, s.at nth = ok all[nth.val]?) ∧
        (∃ n, s.len = ok n ∧ n.val = all.length) ∧ s.is_empty = ok all.isEmpty

/-! ## A list of all that is in some places, such as what somebody takes into their save -/

/-- `b` is in one of the places, over any number of things, and each of those is one that somebody opens. -/
inductive IsMet (place : Birth → Option Holder) (opens : Birth → Prop) (places : List Holder) : Birth → Prop where
  | itself {b : Birth} {h : Holder} : place b = some h → h ∈ places → IsMet place opens places b
  | over {b c : Birth} : place b = some (.Member c) → IsMet place opens places c → opens c →
      IsMet place opens places b

/-- `out` is `waiting`, one after the other, and each that somebody opens is followed by all that is in it,
before the next one comes. -/
inductive InOrder (members : Holder → List Birth) (opens : Birth → Prop) : List Birth → List Birth → Prop where
  | done : InOrder members opens [] []
  | opened {b : Birth} {waiting out : List Birth} : opens b →
      InOrder members opens (members (.Member b) ++ waiting) out → InOrder members opens (b :: waiting) (b :: out)
  | shut {b : Birth} {waiting out : List Birth} : ¬ opens b → InOrder members opens waiting out →
      InOrder members opens (b :: waiting) (b :: out)

/-- What a list says of a thing is so: it is in one of the places, or in one that stands before it. -/
def IsWhereItIs (place : Birth → Option Holder) (places : List Holder) (before : List Birth) (one : Listed) : Prop :=
  match one.at with
  | .Place h => h ∈ places ∧ place one.thing = some h
  | .Inside i => ∃ c, before[i.val]? = some c ∧ place one.thing = some (.Member c)

/-- **11.** Whoever lists what is in some places, and in what they open there, gets each of these things
once; nothing else; and with each the place that it is in. The order is the one of a save: each is
followed by all that is in it, from the last that came to the first.

Each place is given once, and none is in another one of them. Whoever says what is opened always answers. -/
def WhatIsMetIsListed : Prop :=
  ∀ (ONES : U8) steps (s : Things T ONES) found place members, steps.length < Usize.max → After steps s →
    Says s found place members → ∀ (F : Type) (asks : core.ops.function.Fn F T Bool) (f : F) (opens : T → Bool),
    (∀ value, asks.call f value = ok (opens value)) → ∀ (places : Slice Holder), places.val.Nodup →
    (∀ c h, .Member c ∈ places.val → place c = some h → ¬ IsWith place places.val h) →
      let does := fun b => ∃ value, found b = some value ∧ opens value = true
      ∃ list, s.listed asks places f = ok list ∧
        let out := list.val.map (·.thing)
        out.Nodup ∧
        (∀ b, b ∈ out ↔ IsMet place does places.val b) ∧
        (∀ i one, list.val[i]? = some one → IsWhereItIs place places.val (out.take i) one) ∧
        InOrder members does (places.val.flatMap members) out

end rules.things
