import Claims.LiveSeats
open Aeneas Aeneas.Std Result WP

/-! Follow a session for any number of steps. A grant is a move-only Rust
argument. The caller can hold the grant returned by a failed search for an
adrift body, or obtain a new one by leaving the world. The indices below
are observations of the returned values. They are never used to decide
which answer the Rust methods give. -/

namespace rules.session.ownership.seats
open admission

variable {N : Type}

/-- Keep the login inputs with their reply. A returned menu grant comes
from a controlled seat, without another comparison with the saved hash. -/
inductive Ticket (N : Type) where
  | login (source : Admission) (connection : U64) (n : N) (g : Grant N)
  | menu (connection : U64) (g : Grant N)

def Ticket.grant : Ticket N → Grant N
  | .login _ _ _ g | .menu _ g => g

def Ticket.givenBack (ticket : Ticket N) (g : Grant N) : Ticket N :=
  match ticket with
  | .login source i n _ => .login source i n g
  | .menu i _ => .menu i g

/-- A receipt for an actual arrival. Successes count the names *returned*
by spend. Spelling and spending use the successor permit, even on failure. -/
structure Receipt (N : Type) where
  body : N
  permit : Permit N
  successes : List N

/-- Inserting at the front and selecting by a split lets later operations
take grants and arrivals in any order. The free inputs include the account
reread at entry, the caller's connection Id and the menu observation. -/
inductive Run (a : Names N) : Seats N → List (Ticket N) → List (Receipt N) → Prop where
  | start {s} : Seats.new a.same a.copy = ok s → Run a s [] []
  | request {s tickets log source i n r} : Run a s tickets log →
      admission.request source i n = ok r →
      Run a s (r.toList.map (.login source i n) ++ tickets) log
  | enter {s l ticket r log i n menu answer t} : Run a s (l ++ ticket :: r) log →
      Vacancy s →
      Seats.enter a.same a.copy s i ticket.grant n menu = ok (answer, t) →
      Run a t (l ++ r) (answer.toList.map (fun p => ⟨n, p, []⟩) ++ log)
  | back {s l ticket r log i answer t} : Run a s (l ++ ticket :: r) log →
      s.playing.connected.entries.length < Usize.max →
      Seats.back a.same a.copy s i ticket.grant = ok (answer, t) →
      Run a t (match answer with
        | .Absent returned => l ++ ticket.givenBack returned :: r
        | .Back _ | .Refused => l ++ r) log
  | menu {s tickets log i r t} : Run a s tickets log →
      Seats.to_menu a.same a.copy s i = ok (r, t) →
      Run a t (r.toList.map (.menu i) ++ tickets) log
  | discard {s tickets log i r t} : Run a s tickets log →
      Seats.discard a.same a.copy s i = ok (r, t) → Run a t tickets log
  | disconnect {s tickets log i r t} : Run a s tickets log →
      s.adrift.length < Usize.max →
      Seats.disconnect a.same a.copy s i = ok (r, t) → Run a t tickets log
  | load {s tickets log n menu answer t} : Run a s tickets log → Vacancy s →
      Seats.load a.same a.copy s n menu = ok (answer, t) →
      Run a t tickets (match answer with
        | .Err _ => log
        | .Ok p => ⟨n, p, []⟩ :: log)
  | gone {s tickets log n found t} : Run a s tickets log →
      Seats.gone a.same a.copy s n = ok (found, t) → Run a t tickets log
  | rename {s tickets log n spelling used r t} : Run a s tickets log → Vacancy s →
      Seats.rename a.same a.copy s n spelling used = ok (r, t) → Run a t tickets log
  | spell {s tickets l n p spent r spelling next} :
      Run a s tickets (l ++ ⟨n, p, spent⟩ :: r) →
      Permit.spell a.copy a.same p spelling = ok next →
      Run a s tickets (l ++ ⟨n, next, spent⟩ :: r)
  | spend {s tickets l n p spent r answer next} :
      Run a s tickets (l ++ ⟨n, p, spent⟩ :: r) →
      Permit.spend a.copy a.same p = ok (answer, next) →
      Run a s tickets (l ++ ⟨n, next, answer.toList ++ spent⟩ :: r)

def Legitimate : Ticket N → Prop
  | .login source i n g => source.valid ∧ request source i n = ok (some g)
  | .menu i g => ∃ source, source.valid ∧ request source i g.confirmed = ok (some g)

/-- Control and pending arrivals after any interleaving. The real body lookup
must already be clear at the old connection immediately after disconnect,
even if the caller got the expected body back. -/
def EverySession : Prop := ∀ N (a : Names N),
  (∀ i n (source : Admission), source.valid →
    ∃ s g t p, Seats.new a.same a.copy = ok s ∧ request source i n = ok (some g) ∧
      Seats.enter a.same a.copy s i g n false = ok (some p, t) ∧
      Uses a (.player source) n p [] ∧ Run a t [] [⟨n, p, []⟩] ∧
      Vacancy t ∧ Seats.body a.same a.copy t i = ok (some n)) ∧
  ∀ s tickets log, Run a s tickets log →
    (∃ owners, Stable a s owners ∧ Observations a s owners) ∧
    (∀ g ∈ tickets, Legitimate g) ∧
    (∀ r ∈ log, ∃ source, Uses a source r.body r.permit r.successes ∧ source.valid ∧
      (r.permit.issued.toList ++ r.successes).map a.key = [a.key r.body] ∧
      r.successes.length ≤ 1) ∧
    (∀ i, s.adrift.length < Usize.max →
      ∃ old t, Seats.disconnect a.same a.copy s i = ok (old, t) ∧
        Seats.body a.same a.copy s i = ok old ∧ Seats.body a.same a.copy t i = ok none ∧
        ∀ j, j ≠ i → Seats.body a.same a.copy t j = Seats.body a.same a.copy s j)

/-- Full session control and one-use arrival safety across arbitrary histories:
every property of `EverySession`, plus direct single-controller uniqueness across
distinct connections and direct purge/discard clearance without disturbing other seats. -/
def SessionControl : Prop :=
  EverySession ∧
  ∀ N (a : Names N) s tickets log, Run a s tickets log →
    (∀ i j n1 n2, Seats.body a.same a.copy s i = ok (some n1) →
      Seats.body a.same a.copy s j = ok (some n2) → a.key n1 = a.key n2 → i = j) ∧
    (∀ i, ∃ old t, Seats.discard a.same a.copy s i = ok (old, t) ∧
      Seats.body a.same a.copy s i = ok old ∧ Seats.body a.same a.copy t i = ok none ∧
      ∀ j, j ≠ i → Seats.body a.same a.copy t j = Seats.body a.same a.copy s j)

end rules.session.ownership.seats
