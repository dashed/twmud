import Claims.Things
import Mathlib.Data.Set.Insert
open Aeneas Aeneas.Std Result

/-! `spec/places.spock` in Lean, and the L6 step-by-step refinement connecting translated
`rules::things::Things` to `model.places.State` for any number of items, holders, and steps. -/

namespace model.places

/-- State of all items, their places, list ordering, container weights (`counted`), and
carried weights (`load`) from `spec/places.spock`. -/
structure State (Item Holder : Type) where
  there : Set Item
  nowhere : Set Item
  held : Set (Item × Holder)
  inside : Set (Item × Item)
  holds : Set (Holder × Item)
  contains : Set (Item × Item)
  before : Set (Item × Item)
  counted : Set (Item × Item)
  load : Set (Item × Holder)

namespace State

variable {Item Holder : Type}

def init : State Item Holder :=
  { there := ∅, nowhere := ∅, held := ∅, inside := ∅, holds := ∅, contains := ∅,
    before := ∅, counted := ∅, load := ∅ }

def part_of (s : State Item Holder) (x a : Item) : Prop :=
  x = a ∨ (x, a) ∈ s.counted

def has_place (SLOTS : Set Holder) (s : State Item Holder) (h : Holder) : Prop :=
  h ∉ SLOTS ∨ ∀ x, (h, x) ∉ s.holds

def made (s : State Item Holder) (i : Item) : State Item Holder :=
  { s with
    there := insert i s.there
    nowhere := insert i s.nowhere }

def out (s : State Item Holder) (i : Item) : State Item Holder :=
  { s with
    nowhere := insert i s.nowhere
    held := { p | p ∈ s.held ∧ p.1 ≠ i }
    inside := { p | p ∈ s.inside ∧ p.1 ≠ i }
    holds := { p | p ∈ s.holds ∧ p.2 ≠ i }
    contains := { p | p ∈ s.contains ∧ p.2 ≠ i }
    before := { p | p ∈ s.before ∧ p.1 ≠ i ∧ p.2 ≠ i }
    counted := { p | p ∈ s.counted ∧ ¬ (s.part_of p.1 i ∧ (i, p.2) ∈ s.counted) }
    load := { p | p ∈ s.load ∧ ¬ s.part_of p.1 i } }

def into_holder (HANDS : Set Holder) (s : State Item Holder) (i : Item) (h : Holder) :
    State Item Holder :=
  { s with
    nowhere := s.nowhere \ {i}
    held := insert (i, h) s.held
    holds := insert (h, i) s.holds
    before := { p | p ∈ s.before ∨ (p.1 = i ∧ (h, p.2) ∈ s.holds) }
    load := { p | p ∈ s.load ∨ (p.2 = h ∧ h ∈ HANDS ∧ s.part_of p.1 i) } }

def into_item (s : State Item Holder) (i c : Item) : State Item Holder :=
  { s with
    nowhere := s.nowhere \ {i}
    inside := insert (i, c) s.inside
    contains := insert (c, i) s.contains
    before := { p | p ∈ s.before ∨ (p.1 = i ∧ (c, p.2) ∈ s.contains) }
    counted := { p | p ∈ s.counted ∨ (s.part_of p.1 i ∧ s.part_of c p.2) }
    load := { p | p ∈ s.load ∨ (s.part_of p.1 i ∧ (c, p.2) ∈ s.load) } }

def ended (s : State Item Holder) (i : Item) : State Item Holder :=
  let on := { x | x ∈ s.there ∧ ¬ s.part_of x i }
  { there := on
    nowhere := s.nowhere ∩ on
    held := s.held
    inside := { p | p ∈ s.inside ∧ ¬ s.part_of p.1 i }
    holds := s.holds
    contains := { p | p ∈ s.contains ∧ ¬ s.part_of p.1 i }
    before := { p | p ∈ s.before ∧ ¬ s.part_of p.1 i }
    counted := { p | p ∈ s.counted ∧ ¬ s.part_of p.2 i }
    load := s.load }

def make_in (SLOTS HANDS : Set Holder) (s : State Item Holder) (i : Item) (h : Holder)
    (after : State Item Holder) : Prop :=
  i ∉ s.there ∧ s.has_place SLOTS h ∧ after = (s.made i).into_holder HANDS i h

def make_inside (s : State Item Holder) (i c : Item) (after : State Item Holder) : Prop :=
  i ∉ s.there ∧ c ∈ s.there ∧ after = (s.made i).into_item i c

def put_in (SLOTS HANDS : Set Holder) (s : State Item Holder) (i : Item) (h : Holder)
    (after : State Item Holder) : Prop :=
  i ∈ s.there ∧ ((i, h) ∈ s.held ∨ s.has_place SLOTS h) ∧
  after = (s.out i).into_holder HANDS i h

def put_inside (HANDS : Set Holder) (s : State Item Holder) (i c : Item)
    (after : State Item Holder) : Prop :=
  let _ := HANDS
  i ∈ s.there ∧ c ∈ s.there ∧ ¬ s.part_of c i ∧
  after = (s.out i).into_item i c

def end_ (s : State Item Holder) (i : Item) (after : State Item Holder) : Prop :=
  i ∈ s.there ∧ after = (s.out i).ended i

end State
end model.places

namespace rules.things
open rules.handles (Birth)
open rules.within (Holder Leads)

abbrev Place := U8 × U64

def Place.holder (h : Place) : Holder := .Other h.1 h.2

def slotsOf (ONES : U8) : Set Place := { h | ONES.val ≤ h.1.val }

/-- `x` appears strictly before `y` in the list `l`. -/
def BeforeList {α : Type} (x y : α) (l : List α) : Prop :=
  ∃ l1 l2 l3, l = l1 ++ x :: l2 ++ y :: l3

/-- Actions corresponding to `spec/places.spock` carried out through `rules::things::Things`. -/
inductive Act (T : Type) where
  | add_in (value : T) (h : Place)
  | add_inside (value : T) (c : Birth)
  | put_in (b : Birth) (h : Place)
  | put_inside (b : Birth) (c : Birth)
  | remove (b : Birth)

/-- Execute one action via translated `Things::{add, put, remove}`. Returns `some b` when the
action adds, moves, or removes an existing item `b`, and `none` when refused or a no-op. -/
def Things.does {T : Type} {ONES : U8} (s : Things T ONES) : Act T → Result (Option Birth × Things T ONES)
  | .add_in value h => do
      let (res, s') ← s.add value h.holder
      match res with
      | .Ok b => ok (some b, s')
      | .Err _ => ok (none, s')
  | .add_inside value c => do
      let (res, s') ← s.add value (.Member c)
      match res with
      | .Ok b => ok (some b, s')
      | .Err _ => ok (none, s')
  | .put_in b h => do
      let (res, s') ← s.put b h.holder
      match res with
      | .Ok _ => ok (some b, s')
      | .Err _ => ok (none, s')
  | .put_inside b c => do
      let (res, s') ← s.put b (.Member c)
      match res with
      | .Ok _ => ok (some b, s')
      | .Err _ => ok (none, s')
  | .remove b => do
      let (gone, s') ← s.remove b
      if gone.val.isEmpty then ok (none, s') else ok (some b, s')

/-- The `spec/places.spock` state agrees with `Things` on all 9 relations. -/
structure Shows {T : Type} {ONES : U8} (HANDS : Set Place)
    (m : model.places.State Birth Place) (s : Things T ONES) : Prop where
  there : ∀ b, b ∈ m.there ↔ ∃ v, s.get b = ok (some v)
  nowhere : m.nowhere = ∅
  held : ∀ b h, (b, h) ∈ m.held ↔ s.place b = ok (some h.holder)
  inside : ∀ b c, (b, c) ∈ m.inside ↔ s.place b = ok (some (.Member c))
  holds : ∀ h b, (h, b) ∈ m.holds ↔ ∃ list, s.members h.holder = ok list ∧ b ∈ list.val.map (·.value)
  contains : ∀ c b, (c, b) ∈ m.contains ↔ ∃ list, s.members (.Member c) = ok list ∧ b ∈ list.val.map (·.value)
  before : ∀ x y, (x, y) ∈ m.before ↔
    ∃ k list, s.members k = ok list ∧ BeforeList x y (list.val.map (·.value))
  counted : ∀ x c, (x, c) ∈ m.counted ↔
    x ≠ c ∧ ∃ place, (∀ b, s.place b = ok (place b)) ∧ Leads place x c
  load : ∀ x h, (x, h) ∈ m.load ↔
    h ∈ HANDS ∧ ∃ place root, (∀ b, s.place b = ok (place b)) ∧
      Leads place x root ∧ place root = some h.holder

/-- Each accepted step is the exact `spec/places.spock` transition; each refused step leaves `m`
unchanged. -/
def Act.Is {T : Type} (ONES : U8) (HANDS : Set Place) (act : Act T) (ans : Option Birth)
    (m after : model.places.State Birth Place) : Prop :=
  match act, ans with
  | .add_in _ h, some b => m.make_in (slotsOf ONES) HANDS b h after
  | .add_in _ _, none => after = m
  | .add_inside _ c, some b => m.make_inside b c after
  | .add_inside _ _, none => after = m
  | .put_in b h, some b' => b' = b ∧ m.put_in (slotsOf ONES) HANDS b h after
  | .put_in _ _, none => after = m
  | .put_inside b c, some b' => b' = b ∧ m.put_inside HANDS b c after
  | .put_inside _ _, none => after = m
  | .remove b, some b' => b' = b ∧ m.end_ b after
  | .remove b, none => b ∉ m.there ∧ after = m

/-- `Things` and `model.places.State` stepping side by side since start. -/
inductive Alongside {T : Type} (ONES : U8) (HANDS : Set Place) :
    List (Act T × Option Birth) → Things T ONES → model.places.State Birth Place → Prop
  | start {s : Things T ONES} : Things.new T ONES = ok s → Alongside ONES HANDS [] s .init
  | step {done s m act ans s' m'} :
      Alongside ONES HANDS done s m → s.does act = ok (ans, s') →
      act.Is ONES HANDS ans m m' → Shows HANDS m' s' →
      Alongside ONES HANDS (done ++ [(act, ans)]) s' m'

/-- L6 refinement: for every `ONES` and every `HANDS`, every step on `rules::things::Things` is
answered and matched by an exact step of `spec/places.spock`, preserving `Shows` on all 9 sets. -/
def EachStepIsOneOfTheModel (T : Type) : Prop :=
  ∀ (ONES : U8) (HANDS : Set Place) done (s : Things T ONES) m,
    done.length < Usize.max → Alongside ONES HANDS done s m →
      Shows HANDS m s ∧
      ∀ act, ∃ ans s' m',
        s.does act = ok (ans, s') ∧ act.Is ONES HANDS ans m m' ∧ Shows HANDS m' s'

end rules.things
