import Rules.Funs
open Aeneas Aeneas.Std Result WP

/-! `Table` is a function from keys to values, with an order: for any number of entries.

Each claim says that the function always answers, which in Rust means that it ends and does not panic,
and what the table has afterwards for every key.

What is assumed: before something comes in, there are fewer than `usize::MAX` entries. The proofs know
nothing of memory running out. -/

namespace rules.table

/-- What the table has for a key. -/
def Table.has {T : Type} (t : Table T) (k : Nat) : Option T :=
  (t.entries.val.find? (fun e => e.key.val = k)).map Entry.value

/-- The keys, one after the other. -/
def Table.keys {T : Type} (t : Table T) : List Nat := t.entries.val.map (fun e => e.key.val)

/-- The keys are in strict order, so each is there once. A new table is so, and every step keeps it. -/
def Table.Ordered {T : Type} (t : Table T) : Prop := t.keys.Pairwise (· < ·)

variable (T : Type)

def NewIsEmpty : Prop := ∃ t : Table T, Table.new T = ok t ∧ t.Ordered ∧ ∀ k, t.has k = none

/-- `get` gives what the table has. -/
def GetGivesWhatIsThere : Prop := ∀ t : Table T, t.Ordered → ∀ key,
  t.get key ⦃ found => found = t.has key.val ⦄

/-- After `insert` the key has the value, every other key has what it had, and the keys are in order. The
answer is what the key had before. -/
def InsertChangesOneKey : Prop := ∀ t : Table T, t.Ordered → ∀ key value,
  t.entries.length < Usize.max →
  t.insert key value ⦃ (before, t') => before = t.has key.val ∧ t'.Ordered ∧
    ∀ k, t'.has k = if k = key.val then some value else t.has k ⦄

/-- After `remove` the key has nothing, every other key has what it had, and the keys are in order. The
answer is what the key had before. -/
def RemoveChangesOneKey : Prop := ∀ t : Table T, t.Ordered → ∀ key,
  t.remove key ⦃ (gone, t') => gone = t.has key.val ∧ t'.Ordered ∧
    ∀ k, t'.has k = if k = key.val then none else t.has k ⦄

/-- `get_mut` gives what the table has, and what is written there is what the key has from then on. Every
other key has what it had, and the keys stay in order. If there is nothing, nothing changes. -/
def GetMutChangesOneKey : Prop := ∀ t : Table T, t.Ordered → ∀ key,
  t.get_mut key ⦃ found back => found = t.has key.val ∧
    (∀ value, t.has key.val ≠ none → (back (some value)).Ordered ∧
      ∀ k, (back (some value)).has k = if k = key.val then some value else t.has k) ∧
    (t.has key.val = none → back none = t) ⦄

/-- `at` gives the entries in the order of their keys, and nothing after the last. -/
def AtGoesThroughAll : Prop := ∀ (t : Table T) place,
  t.at place ⦃ found => found = t.entries.val[place.val]? ⦄

/-- `before` gives the last entry below the key: the table has nothing between the two. -/
def BeforeIsNextToIt : Prop := ∀ t : Table T, t.Ordered → ∀ key,
  t.before key ⦃ found => match found with
    | none => ∀ k < key.val, t.has k = none
    | some e => e.key.val < key.val ∧ t.has e.key.val = some e.value ∧
        ∀ k, e.key.val < k → k < key.val → t.has k = none ⦄

def LenCountsAll : Prop := ∀ t : Table T, t.len ⦃ n => n.val = t.keys.length ⦄

end rules.table
