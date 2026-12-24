import Claims.Table
open Aeneas Aeneas.Std Result WP

/-! A handle finds what it was made for, or nothing: for any number of things that come and go, in any
order. The names are those of `spec/handles.spock`.

What is assumed: before something comes in, fewer than `usize::MAX` things are there. -/

namespace rules.handles

variable {T : Type}

/-! ## What the numbers mean, written without a look at the code -/

/-- Nobody has the number yet, or a thing has it, or its thing is gone. -/
inductive Life (T : Type)
  | unborn
  | here (thing : T)
  | gone

/-- What a handle with this number finds. -/
def Life.found : Life T → Option T
  | .here thing => some thing
  | _ => none

def Life.changed : Life T → T → Life T
  | .here _, thing => .here thing
  | life, _ => life

def Life.removed : Life T → Life T
  | .here _ => .gone
  | life => life

/-- All numbers, and the one that the next thing gets. -/
structure Book (T : Type) where
  next : Nat
  life : Nat → Life T

/-- What can happen. -/
inductive Step (T : Type)
  /-- Something comes. -/
  | insert (thing : T)
  /-- Somebody with a handle changes the thing. -/
  | change (birth : Birth) (thing : T)
  /-- Somebody with a handle takes the thing away. -/
  | remove (birth : Birth)

/-- Nothing gets this number: it is the last that fits in 64 bits. -/
def NEVER : Nat := 18446744073709551615

def Book.step (book : Book T) : Step T → Book T
  | .insert thing =>
    if book.next = NEVER then book
    else ⟨book.next + 1, fun b => if b = book.next then .here thing else book.life b⟩
  | .change birth thing =>
    ⟨book.next, fun b => if b = birth.val then (book.life b).changed thing else book.life b⟩
  | .remove birth =>
    ⟨book.next, fun b => if b = birth.val then (book.life b).removed else book.life b⟩

/-- As the code begins, when it takes so many things in all. -/
def Book.empty (T : Type) (in_all : Nat) : Book T := ⟨NEVER - in_all, fun _ => .unborn⟩

/-! ## What the code does -/

/-- The steps as the code does them. -/
def Handles.step (h : Handles T) : Step T → Result (Handles T)
  | .insert thing => do let (_, h') ← h.insert thing; ok h'
  | .change birth thing => do
    let (found, back) ← h.get_mut birth
    match found with
    | none => ok (back none)
    | some _ => ok (back (some thing))
  | .remove birth => do let (_, h') ← h.remove birth; ok h'

def Handles.run (h : Handles T) : List (Step T) → Result (Handles T)
  | [] => ok h
  | s :: rest => do let h' ← h.step s; h'.run rest

/-- `h` is what the code has after these steps, begun with room for so many things. -/
def After (T : Type) (in_all : U64) (steps : List (Step T)) (h : Handles T) : Prop :=
  (do let h ← Handles.limited T in_all; h.run steps) = ok h

/-! ## The claims -/

/-- The code always answers: no sequence of steps makes it panic or run for ever. -/
def EveryStepIsDone (T : Type) : Prop := ∀ (in_all : U64) (steps : List (Step T)),
  steps.length < Usize.max → ∃ h, After T in_all steps h

/-- After any steps a handle finds just what the book has for its number. -/
def WhatIsThereIsFound (T : Type) : Prop := ∀ (in_all : U64) (steps : List (Step T)) h,
  steps.length < Usize.max → After T in_all steps h → ∀ birth : Birth,
    h.get birth = ok ((steps.foldl Book.step (Book.empty T in_all.val)).life birth.val).found

/-- A handle finds the thing that it was made for, as whoever had this handle left it, or nothing. `last`
is what those steps made of it that name this very number. -/
def last (birth : Birth) (thing : T) (steps : List (Step T)) : T :=
  steps.foldl (fun now s => match s with
    | .change b new => if b = birth then new else now
    | _ => now) thing

def NothingElseIsReached (T : Type) : Prop :=
  ∀ (in_all : U64) (before after : List (Step T)) (thing : T) h birth h' h'',
    (before ++ .insert thing :: after).length < Usize.max →
    After T in_all before h → h.insert thing = ok (.Ok birth, h') → h'.run after = ok h'' →
      h''.get birth = ok (some (last birth thing after)) ∨ h''.get birth = ok none

/-- Once a handle finds nothing, it never finds anything again. -/
def WhatIsGoneStaysGone (T : Type) : Prop :=
  ∀ (in_all : U64) (before between after : List (Step T)) (thing : T) h birth h1 h2 h3,
    (before ++ .insert thing :: between ++ after).length < Usize.max →
    After T in_all before h → h.insert thing = ok (.Ok birth, h1) → h1.run between = ok h2 →
    h2.get birth = ok none → h2.run after = ok h3 → h3.get birth = ok none

/-- What is taken away is gone, and whoever takes it away gets what the handle found. -/
def WhatIsTakenIsGone (T : Type) : Prop :=
  ∀ (in_all : U64) (steps : List (Step T)) h (birth : Birth),
    steps.length < Usize.max → After T in_all steps h →
      ∃ taken h', h.get birth = ok taken ∧ h.remove birth = ok (taken, h') ∧ h'.get birth = ok none

/-- What comes later has a higher number. So no number is given twice, and handles are in the order in
which their things came. -/
def HandlesAreInOrder (T : Type) : Prop :=
  ∀ (in_all : U64) (before between : List (Step T)) (one other : T) h first h' h'' second h''',
    (before ++ .insert one :: between).length < Usize.max →
    After T in_all before h → h.insert one = ok (.Ok first, h') → h'.run between = ok h'' →
    h''.insert other = ok (.Ok second, h''') → first.val < second.val

/-- Only what the handle was made for goes or changes: whoever has another number finds what they found. -/
def OnlyWhatIsMeantGoes (T : Type) : Prop :=
  ∀ (in_all : U64) (steps : List (Step T)) h (birth other : Birth) (thing : T) h',
    steps.length < Usize.max → After T in_all steps h → other ≠ birth →
    (h.step (.remove birth) = ok h' ∨ h.step (.change birth thing) = ok h') →
      h'.get other = h.get other

/-- `insert` gives the thing back only when no number is left, and then nothing changes. -/
def OnlyTheEndRefuses (T : Type) : Prop :=
  ∀ (in_all : U64) (steps : List (Step T)) h (thing : T),
    steps.length < Usize.max → After T in_all steps h →
      ∃ left : U64, h.left = ok left ∧
        if left.val = 0 then h.insert thing = ok (.Err thing, h)
        else ∃ birth h', h.insert thing = ok (.Ok birth, h')

/-- `at` goes through all that is there, each once, from the oldest to the newest; `len` counts them; and
`before` gives the one that comes before a number, whether that one is there or not. -/
def AllAreGoneThrough (T : Type) : Prop :=
  ∀ (in_all : U64) (steps : List (Step T)) h,
    steps.length < Usize.max → After T in_all steps h → ∃ all : List (Birth × T),
      all.Pairwise (fun a b => a.1.val < b.1.val) ∧
      (∀ birth thing, (birth, thing) ∈ all ↔ h.get birth = ok (some thing)) ∧
      (∀ place, h.at place = ok all[place.val]?) ∧
      (∃ len, h.len = ok len ∧ len.val = all.length) ∧
      ∀ birth : Birth, ∃ found, h.before birth = ok found ∧
        match found with
        | none => ∀ one ∈ all, birth.val ≤ one.1.val
        | some last => last.val < birth.val ∧ last ∈ all.map (·.1) ∧
            ∀ one ∈ all, one.1.val < birth.val → one.1.val ≤ last.val

end rules.handles
