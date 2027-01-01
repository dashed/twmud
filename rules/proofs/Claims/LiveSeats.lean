import Claims.Admission
open Aeneas Aeneas.Std Result WP

/-! A8. The same owner now holds both kinds of seat. These are assertions about
the replies and successors of the translated operations. Membership uses the
character's identity, including when a save has a different spelling. -/

namespace rules.session.ownership.seats
open admission

variable {N : Type}

def drift (s : Seats N) (a : Names N) := s.adrift.val.map a.key

/-- All connected seats have the controller histories checked by one_controller.
Every other body occurs once, with no controller. -/
structure Stable (a : Names N) (s : Seats N) (owners : Owners N) : Prop where
  played : History a s.playing owners
  distinct : (drift s a).Nodup
  separate : ∀ i k, Holds a s.playing i k → k ∉ drift s a

def Vacancy (s : Seats N) : Prop :=
  s.playing.connected.entries.length < Usize.max ∧ s.adrift.length < Usize.max

def Absent (a : Names N) (s : Seats N) (n : N) : Prop :=
  a.key n ∉ drift s a ∧ ∀ j, ¬ Holds a s.playing j (a.key n)

/-- At the public interface, both lookups agree with the abstract owners. The list
of adrift seats is read from the owner, including its current spelling. -/
def Observations (a : Names N) (s : Seats N) (owners : Owners N) : Prop :=
  Sound a s.playing ∧ AccountsFor s.playing owners ∧
  (∀ id, Seats.body a.same a.copy s id = ok ((owners id.val).map Prod.fst)) ∧
  (∀ n, ∃ found, Seats.controller a.same a.copy s n = ok found ∧
    ∀ i, found.map (fun id => id.val) = some i ↔ Holds a s.playing i (a.key n)) ∧
  (∃ list, Seats.impl.adrift a.same a.copy s = ok list ∧ list.val = s.adrift.val) ∧
  (∀ n, ∃ b, Seats.has_adrift a.same a.copy s n = ok b ∧
    (b = true ↔ a.key n ∈ drift s a))

/-- A new entry reserves exactly the requested character. It issues one fresh
permit which can only be spent as this character, governed by arrival_once.
A refusal preserves the entire table and all the adrift bodies. -/
def Entry (a : Names N) (s : Seats N) (owners : Owners N) : Prop :=
  ∀ source i n g, request source i n = ok (some g) →
  ∀ id body menu, Vacancy s →
  ∃ answer t, Seats.enter a.same a.copy s id g body menu = ok (answer, t) ∧
    match answer with
    | none => t = s ∧ ¬ (menu = false ∧ a.key body ∉ drift s a ∧ Available a s.playing i n id body)
    | some p => menu = false ∧ a.key body ∉ drift s a ∧ Available a s.playing i n id body ∧
        Stable a t (replaceAt owners id (some (body, source))) ∧ t.adrift = s.adrift ∧
        p.issued = some body ∧ Uses a (.player source) body p []

/-- A permitted load is the only way for a new body to start adrift. The refusal
distinguishes an existing body from a waiting player, in that order. -/
def Load (a : Names N) (s : Seats N) (owners : Owners N) : Prop :=
  ∀ body menu, Vacancy s →
  ∃ answer t, Seats.load a.same a.copy s body menu = ok (answer, t) ∧
    match answer with
    | .Err why =>
      t = s ∧ match why with
        | .IsInTheWorld => ¬ Absent a s body
        | .IsAtTheMenu => Absent a s body ∧ menu = true
    | .Ok p => Absent a s body ∧ menu = false ∧ Stable a t owners ∧
        t.playing = s.playing ∧ t.adrift.val = s.adrift.val ++ [body] ∧
        p.issued = some body ∧ Uses a (.load false false) body p []

/-- A late disconnect cannot remove another controller's seat. A successful
disconnect puts the same body in the world exactly once, with no new permit. -/
def Disconnect (a : Names N) (s : Seats N) (owners : Owners N) : Prop :=
  ∀ id, s.adrift.length < Usize.max → ∃ t,
    Seats.disconnect a.same a.copy s id = ok ((owners id.val).map Prod.fst, t) ∧
    Stable a t (replaceAt owners id none) ∧
    t.adrift.val = s.adrift.val ++ ((owners id.val).map Prod.fst).toList

/-- Taking over an adrift body uses the spelling that it already has. Refusal
preserves the seat. Only absence from the adrift list returns a grant for possible use at the menu. -/
def Reconnect (a : Names N) (s : Seats N) (owners : Owners N) : Prop :=
  ∀ source i n g, request source i n = ok (some g) → ∀ id, s.playing.connected.entries.length < Usize.max →
  ∃ answer t, Seats.back a.same a.copy s id g = ok (answer, t) ∧
    match answer with
    | .Absent returned => returned = g ∧ t = s ∧ a.key n ∉ drift s a
    | .Refused => t = s ∧ a.key n ∈ drift s a ∧ ¬ (i = id ∧ owners id.val = none)
    | .Back body => i = id ∧ owners id.val = none ∧ a.key n = a.key body ∧
        Stable a t (replaceAt owners id (some (body, source))) ∧
        ∃ left right, s.adrift.val = left ++ body :: right ∧ t.adrift.val = left ++ right

/-- Return a name only to its own menu and only if it was controlled. A
failed world entry or a purge discards the reservation without a grant. -/
def Leave (a : Names N) (s : Seats N) (owners : Owners N) : Prop :=
  ∀ id, (∃ grant t, Seats.to_menu a.same a.copy s id = ok (grant, t) ∧
    Stable a t (replaceAt owners id none) ∧ t.adrift = s.adrift ∧
    match owners id.val with
    | none => grant = none
    | some (n, source) => grant = some ⟨id, n⟩ ∧ request source id n = ok grant ∧ Absent a t n) ∧
  (∃ t, Seats.discard a.same a.copy s id = ok ((owners id.val).map Prod.fst, t) ∧
    Stable a t (replaceAt owners id none) ∧ t.adrift = s.adrift)

def Remove (a : Names N) (s : Seats N) (owners : Owners N) : Prop :=
  ∀ body, ∃ found t, Seats.gone a.same a.copy s body = ok (found, t) ∧
    Stable a t owners ∧ t.playing = s.playing ∧
    if found then ∃ left prior right, s.adrift.val = left ++ prior :: right ∧
      a.key prior = a.key body ∧ t.adrift.val = left ++ right
    else a.key body ∉ drift s a ∧ t = s

def Target (a : Names N) (s : Seats N) (old new : N) (used : Bool) : Prop :=
  a.key old = a.key new ∨ (used = false ∧ Absent a s new)

/-- A rename keeps the controller, or keeps the body adrift. Changing only
the spelling is always allowed. It may never silently replace a different
player. The file move is an external prerequisite for a change of identity. -/
def Rename (a : Names N) (s : Seats N) (owners : Owners N) : Prop :=
  ∀ old new used, Vacancy s →
  ∃ allowed answer t, Seats.may_rename a.same a.copy s old new used = ok allowed ∧
    (allowed = true ↔ Target a s old new used) ∧
    Seats.rename a.same a.copy s old new used = ok (answer, t) ∧
    match answer with
    | none => t = s ∧ (allowed = false ∨ Absent a s old)
    | some prior => allowed = true ∧ a.key prior = a.key old ∧
        ((∃ id : U64, ∃ source, owners id.val = some (prior, source) ∧ t.adrift = s.adrift ∧
            Stable a t (replaceAt owners id (some (new, source)))) ∨
         (∃ left right, s.adrift.val = left ++ prior :: right ∧
            t.adrift.val = left ++ new :: right ∧ t.playing = s.playing ∧ Stable a t owners))

/-- The basis and the preservation step at every method of the sole owner.
The protocol allows arbitrarily many connections, names and transfers, given
room to grow the corresponding Rust collections. -/
def OneLiveSeat : Prop := ∀ N (a : Names N),
  (∃ s, Seats.new a.same a.copy = ok s ∧ Stable a s (fun _ => none) ∧ s.adrift.val = [] ∧
    Vacancy s) ∧
  ∀ s owners, Stable a s owners →
    Observations a s owners ∧ Entry a s owners ∧ Load a s owners ∧
    Disconnect a s owners ∧ Reconnect a s owners ∧ Leave a s owners ∧
    Remove a s owners ∧ Rename a s owners

/-- Take the connection list, newest first, with one actual player. The
existing how_many_end decision must reach that controller and stop there.
After the actual release and reconnect, even a late call with the old Id
finds no body and cannot remove the new one. The caller supplies the honest
list of matching connections. Waiting links have no seat in this table. -/
def ReclaimsSeat : Prop := ∀ N (a : Names N) s owners (old next : U64) n original
    source grant spelling (plays : Slice Bool) (at_ : Nat) (at_player : at_ < plays.val.length),
    Stable a s owners → Vacancy s →
    owners old.val = some (n, original) → owners next.val = none →
    request source next spelling = ok (some grant) → a.key spelling = a.key n →
    (∀ i (lt : i < plays.val.length), plays.val[i] = true ↔ i = at_) →
    ∃ count lost back late,
      how_many_end plays = ok count ∧ count.val = at_ + 1 ∧
      Seats.disconnect a.same a.copy s old = ok (some n, lost) ∧
      Seats.has_adrift a.same a.copy lost n = ok true ∧
      Seats.back a.same a.copy lost next grant = ok (.Back n, back) ∧
      Seats.has_adrift a.same a.copy back n = ok false ∧
      Seats.body a.same a.copy back old = ok none ∧
      Seats.disconnect a.same a.copy back old = ok (none, late) ∧
      Seats.body a.same a.copy late next = ok (some n) ∧
      Seats.controller a.same a.copy late spelling = ok (some next) ∧
      Stable a late (replaceAt (replaceAt owners old none) next (some (n, source)))

end rules.session.ownership.seats
