import Claims.Table
import Claims.Session
open Aeneas Aeneas.Std Result WP

/-! A8. The connected seats and the right to make a *new* body are linear in the game.
The table and the permits below are the ones in `Sessions` and `Arrival`. The two histories
track the source of each current seat and the spends of one issued permit, respectively.
Existing bodies move between owners without issuing a new permit. -/

namespace rules.session.ownership

variable {N : Type}

/-- The game's case-insensitive equality on names. Two different saved spellings can
denote one body. No fixed name length, encoding as a number, or injective hash. -/
structure Names (N : Type) where
  key : N → List U8
  same : core.cmp.Eq N
  copy : core.clone.Clone N
  compares : ∀ a b, same.partialEqInst.eq a b ⦃ r => r = true ↔ key a = key b ⦄
  copies : ∀ a, copy.clone a = ok a

/-- What the private Player constructor requires. A player already at the menu retains
the original authority on leaving the world. A permitted rename moves it with the seat.
The caller supplies the saved hash and the result of crypt for that account. -/
inductive Admission where
  | password (kept made : Slice U8)
  | byName (passwords hasPassword inUse : Bool)
  | created (first welcome approved : Bool)

def Admission.granted : Admission → Prop
  | .password kept made => same_password kept made = ok true
  | .byName passwords has inUse => name_is_enough passwords has inUse = ok true
  | .created first welcome approved => (first || welcome || approved) = true

def Admission.valid : Admission → Prop
  | .password kept made =>
    isHash kept ∧ isHash made ∧
      ∀ i (hk : i < kept.val.length) (hm : i < made.val.length),
        i < 10 → kept.val[i] = made.val[i]
  | .byName passwords has inUse => passwords = false ∧ (has = true ∨ inUse = false)
  | .created first welcome approved => first = true ∨ welcome = true ∨ approved = true

def Holds (a : Names N) (s : Links N) (i : Nat) (k : List U8) : Prop :=
  (s.connected.has i).map a.key = some k

structure Sound (a : Names N) (s : Links N) : Prop where
  sorted : s.connected.Ordered
  fits : ∀ i, s.connected.has i ≠ none → i ≤ U64.max
  unique : ∀ i j k, Holds a s i k → Holds a s j k → i = j

/-- The expected register records which login gave the current player authority.
Only a successful attachment grants control. An old end affects only its own Id. -/
abbrev Owners (N : Type) := Nat → Option (N × Admission)

def replaceAt (old : Owners N) (i : U64) (new : Option (N × Admission)) : Owners N :=
  fun j => if j = i.val then new else old j

/-- Read an arbitrary sequence of real calls. Disconnect, quit and the first half of a
takeover release a seat. Login, re-entry, reconnect and the second half of a takeover
attach one. Failed attempts must preserve every link. Renaming replaces the entry
at the same Id, leaving its former authority intact. -/
inductive History (a : Names N) : Links N → Owners N → Prop where
  | start {s} : Links.new a.same = ok s → History a s (fun _ => none)
  | attach {s old s' i who grant} : History a s old → Admission.granted grant →
      s.connected.entries.length < Usize.max →
      Links.attach a.same s i who = ok (.Ok (), s') →
      History a s' (replaceAt old i (some (who, grant)))
  | refused {s old s' i who returned} : History a s old →
      s.connected.entries.length < Usize.max →
      Links.attach a.same s i who = ok (.Err returned, s') → History a s' old
  | release {s old s' i returned} : History a s old →
      Links.release a.same s i = ok (returned, s') → History a s' (replaceAt old i none)
  | rename {s old t} {i : U64} {who source spelling} : History a s old →
      old i.val = some (who, source) → (∀ j, j ≠ i.val → ¬ Holds a s j (a.key spelling)) →
      s.connected.entries.length < Usize.max →
      s.connected.insert (UScalar.cast .U128 i) spelling = ok (some who, t) →
      History a ⟨t⟩ (replaceAt old i (some (spelling, source)))

def AccountsFor (s : Links N) (owners : Owners N) : Prop :=
  (∀ i, s.connected.has i = (owners i).map Prod.fst) ∧
  ∀ i n g, owners i = some (n, g) → g.valid

/-- Agreement of both lookups, including a late command from an old link. -/
def Observed (a : Names N) (s : Links N) : Prop :=
  (∀ i, Links.body a.same s i = ok (s.connected.has i.val)) ∧
  ∀ who, ∃ found, Links.controller a.same s who = ok found ∧
    ∀ i, found.map (fun id => id.val) = some i ↔ Holds a s i (a.key who)

def Free (a : Names N) (s : Links N) (id : U64) (who : N) : Prop :=
  s.connected.has id.val = none ∧ (∀ i, ¬ Holds a s i (a.key who))

/-- Check the actual reply, too. Reject a second holder even if a caller missed
a required disconnect. Leave both the table and the refused seat intact. -/
def Attach (a : Names N) (s : Links N) : Prop :=
  ∀ i n, s.connected.entries.length < Usize.max →
    ∃ r t, Links.attach a.same s i n = ok (r, t) ∧
      match r with
      | .Err who => who = n ∧ t = s ∧ ¬ Free a s i n
      | .Ok () => Free a s i n ∧ Sound a t ∧
        ∀ j, t.connected.has j = if j = i.val then some n else s.connected.has j

/-- An end hands back precisely its own seat. A late end cannot take a seat away
from its present controller, even after any number of changes of hands. -/
def Release (a : Names N) (s : Links N) : Prop :=
  ∀ i, ∃ n t, Links.release a.same s i = ok (n, t) ∧ n = s.connected.has i.val ∧
    Sound a t ∧ ∀ j, t.connected.has j = if j = i.val then none else s.connected.has j

/-- A real, successful admission from an empty world for every granted login.
This also rules out a controller that refuses or diverges on every attempt. -/
def First (a : Names N) : Prop := ∀ i n (g : Admission), g.granted →
  ∃ s, History a s (replaceAt (fun _ => none) i (some (n, g))) ∧
    Sound a s ∧ AccountsFor s (replaceAt (fun _ => none) i (some (n, g))) ∧
    Observed a s ∧ s.connected.entries.length ≤ 1

def OneController : Prop := ∀ N (a : Names N),
  First a ∧
  ∀ s owners, History a s owners →
    Sound a s ∧ AccountsFor s owners ∧ Observed a s ∧ Attach a s ∧ Release a s

/-- A handover may not attach while the old seat is still occupied. After
release, the seat attaches to the new controller. The new controller
survives both a late command lookup and a late disconnect. During a break of
the link, the same released seat can remain adrift for any length of time. -/
def TakesOver : Prop := ∀ N (a : Names N), First a ∧
  ∀ s owners (old next : U64) n (g : Admission),
  History a s owners → g.granted → s.connected.has old.val = some n →
  s.connected.has next.val = none → s.connected.entries.length < Usize.max →
  ∃ adrift back after_,
    Links.attach a.same s next n = ok (.Err n, s) ∧
    Links.release a.same s old = ok (some n, adrift) ∧
    Links.attach a.same adrift next n = ok (.Ok (), back) ∧
    Links.body a.same back old = ok none ∧
    Links.release a.same back old = ok (none, after_) ∧
    Links.controller a.same after_ n = ok (some next) ∧
    Links.body a.same after_ next = ok (some n) ∧
    History a after_ (replaceAt (replaceAt (replaceAt owners old none)
      next (some (n, g))) old none)

/-- Use one history per permit, including if the same connection re-enters under
the same name. Only a new seat issues one. A god's load grants no connection. -/
inductive Origin where
  | player (g : Admission)
  | load (inWorld atMenu : Bool)

def Origin.allowed : Origin → Prop
  | .player g => g.granted
  | .load world menu => may_load world menu = ok (.Ok ())

def Origin.valid : Origin → Prop
  | .player g => g.valid
  | .load world menu => world = false ∧ menu = false

inductive Uses (a : Names N) (source : Origin) (n : N) :
    Permit N → List N → Prop where
  | issue {p} : source.allowed → Permit.issue a.copy a.same n = ok (n, p) → Uses a source n p []
  | spell {p names spelling p'} : Uses a source n p names →
      Permit.spell a.copy a.same p spelling = ok p' → Uses a source n p' names
  | spend {p names answer p'} : Uses a source n p names →
      Permit.spend a.copy a.same p = ok (answer, p') → Uses a source n p' (answer.toList ++ names)

/-- Follows the returned permit after every step. Once spent, no spelling or later
attempt may return a second name. Count successes, not attempts. -/
def ArrivalOnce : Prop := ∀ N (a : Names N) n,
  (∃ p, Permit.issue a.copy a.same n = ok (n, p)) ∧
  ∀ source p names, Uses a source n p names → source.valid ∧
    (p.issued.toList ++ names).map a.key = [a.key n] ∧ names.length ≤ 1 ∧
    Permit.body a.copy a.same p = ok p.issued ∧
    Permit.spend a.copy a.same p = ok (p.issued, ⟨none⟩)

/-- A concrete single character for the two-controller and arrival counterexamples. -/
def single : Names Unit where
  key _ := []
  same := { partialEqInst := { eq := fun _ _ => ok true } }
  copy := { clone := fun x => ok x }
  compares := by intros; simp
  copies := by intros; rfl

end rules.session.ownership
