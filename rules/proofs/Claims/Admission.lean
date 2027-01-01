import Claims.Ownership
open Aeneas Aeneas.Std Result WP

/-! A8. The actual login grant, the reservation made before entry and the right to go
back to the menu. Every successful step extends the history used by one_controller.
A failed attempt keeps that history and the table unchanged. -/

namespace rules.session.ownership.admission

variable {N : Type}

def request (source : Admission) (connection : U64) (n : N) : Result (Option (Grant N)) :=
  match source with
  | .password kept made => Grant.password connection n kept made
  | .byName passwords has used => Grant.by_name connection n passwords has used
  | .created first welcome approved => Grant.newcomer connection n first welcome approved

/-- Check each route against the credential requirements, including refusals. The
connection and account are the actual arguments of the original request. -/
def Grants : Prop := ∀ N (source : Admission) (i : U64) (n : N),
  ∃ response, request source i n = ok response ∧
    (response = none ↔ ¬ source.valid) ∧
    (∀ g, response = some g ↔ source.valid ∧ g.connection = i ∧ g.confirmed = n)

def Available (a : Names N) (s : Links N) (i : U64) (n : N) (id : U64) (body : N) : Prop :=
  i = id ∧ a.key n = a.key body ∧ Free a s id body

def Placed (a : Names N) (owners : Owners N) (id : U64) (body : N)
    (source : Admission) (t : Links N) : Prop :=
  History a t (replaceAt owners id (some (body, source))) ∧ t.connected.has id.val = some body

/-- Evaluate a grant against the connection and the seat at use. A reconnect obtains
the actual seat from the adrift map. No arrival is returned by this operation. -/
def Reserves (a : Names N) (s : Links N) (owners : Owners N) : Prop :=
  ∀ (source : Admission) i n g, request source i n = ok (some g) →
  ∀ id body, s.connected.entries.length < Usize.max →
  ∃ reply t, Links.reserve a.same s id g body = ok (reply, t) ∧
    match reply with
    | .Err returned => returned = body ∧ t = s ∧ ¬ Available a s i n id body
    | .Ok () => Available a s i n id body ∧ Placed a owners id body source t

def CanArrive (a : Names N) (s : Links N) (i : U64) (n : N) (id : U64) (body : N)
    (adrift menu : Bool) : Prop :=
  adrift = false ∧ menu = false ∧ Available a s i n id body

/-- One successful entry reserves the name immediately and issues a permit for that
body. Its later spellings and spends follow the same Uses history as arrival_once. -/
def Enters (a : Names N) (s : Links N) (owners : Owners N) : Prop :=
  ∀ (source : Admission) i n g, request source i n = ok (some g) →
  ∀ id body adrift menu, s.connected.entries.length < Usize.max →
  ∃ reply t, Links.enter a.same a.copy s id g body adrift menu = ok (reply, t) ∧
    match reply with
    | none => t = s ∧ ¬ CanArrive a s i n id body adrift menu
    | some p => CanArrive a s i n id body adrift menu ∧
        Placed a owners id body source t ∧ p.issued = some body ∧
        Uses a (.player source) body p []

/-- A body already reserved cannot return another permit, even with a different spelling,
a different connection, a valid grant, and empty menu and adrift observations. -/
def BlocksDuplicate (a : Names N) (s : Links N) : Prop :=
  ∀ id g body (holder : Nat), Holds a s holder (a.key body) →
    s.connected.entries.length < Usize.max →
    Links.enter a.same a.copy s id g body false false = ok (none, s)

/-- Returning to the menu takes exactly one seat. The original authority follows it,
including after a permitted change of name. No new password decision is made at quit. -/
def Menu (a : Names N) (s : Links N) (owners : Owners N) : Prop :=
  ∀ id, ∃ reply t, Links.to_menu a.same s id = ok (reply, t) ∧
    History a t (replaceAt owners id none) ∧
    match owners id.val with
    | none => reply = none
    | some (n, source) =>
        reply = some ⟨id, n⟩ ∧ request source id n = ok reply ∧
        Grant.impl.confirmed (⟨id, n⟩ : Grant N) = ok n ∧ Free a t id n

def ControlsEntry : Prop := ∀ N (a : Names N) s owners, History a s owners →
  Reserves a s owners ∧ Enters a s owners ∧ BlocksDuplicate a s ∧ Menu a s owners

/-- A non-vacuous first admission. With the same valid credential decision and an
empty table, changing only the connection or only the account distinguishes a
successful reservation from a refusal. Both grants came from actual requests. -/
def TakesOnlyItsOwnGrant : Prop :=
  ∀ N (a : Names N) (source : Admission) (i j : U64) (n other : N),
    source.valid → i ≠ j ∨ a.key n ≠ a.key other →
    ∃ s t,
      ownership.Links.new a.same = ok s ∧
      request source i n = ok (some ⟨i, n⟩) ∧
      request source j other = ok (some ⟨j, other⟩) ∧
      Links.reserve a.same s i ⟨i, n⟩ n = ok (.Ok (), t) ∧
      Placed a (fun _ => none) i n source t ∧
      Links.reserve a.same s i ⟨j, other⟩ n = ok (.Err n, s)

/-- Re-enter on the same connection. No later disconnect or second call to leave is
needed. The returned grant actually permits entry, and the resulting permit can be
spent once. The new history keeps the same owner with the current saved spelling. -/
def ReturnsToPlay : Prop := ∀ N (a : Names N) s owners (id : U64) n source current,
  History a s owners → owners id.val = some (n, source) → a.key n = a.key current →
  s.connected.entries.length < Usize.max →
  ∃ g waiting p playing,
    Links.to_menu a.same s id = ok (some g, waiting) ∧
    Links.to_menu a.same waiting id = ok (none, waiting) ∧
    Links.enter a.same a.copy waiting id g current false false = ok (some p, playing) ∧
    Permit.spend a.copy a.same p = ok (some current, ⟨none⟩) ∧
    Permit.spend a.copy a.same (⟨none⟩ : Permit N) = ok (none, ⟨none⟩) ∧
    History a playing (replaceAt owners id (some (current, source)))

end rules.session.ownership.admission
