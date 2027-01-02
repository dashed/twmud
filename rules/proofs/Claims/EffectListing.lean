import Rules.Funs
open Aeneas Aeneas.Std Result WP

/-! What the text command and the character panel can name. A spell or
skill can make several changes together. Each run contributes one entry.
The game starts with the previous number set to zero. -/

namespace rules.effects

variable {W : Type}

/-- The numbers that differ from their immediate predecessor, in order. -/
def runHeads (before : I16) : List (EffectId × lasting.Effect W) → List I16
  | [] => []
  | (_, e) :: rest =>
    let tail := runHeads e.of rest
    if e.of = before then tail else e.of :: tail

def Listing.unread (l : Listing W) : List I16 :=
  runHeads l.previous (l.effects.list.val.drop l.next.val)

/-- The same body and effects throughout. Returning an entry consumes
exactly one visible line and advances the cursor. An empty answer is final. -/
def Listing.Reads (l : Listing W) (answer : Option I16) (after : Listing W) : Prop :=
  after.effects = l.effects ∧ after.next.val ≤ l.effects.list.val.length ∧
  match answer with
  | none => after.next.val = l.effects.list.val.length ∧ l.unread = [] ∧ after.unread = []
  | some n => l.next.val < after.next.val ∧ l.unread = n :: after.unread

/-- Every listing starts fresh. Every read terminates and discloses exactly
what comes next, for a list of any length and any signed spell numbers. -/
def OneLinePerRun (W : Type) : Prop :=
  ∀ (copy : core.marker.Copy W),
    (∀ e : Effects W, e.listing copy = ok { effects := e, next := 0#usize, previous := 0#i16 }) ∧
    (∀ l : Listing W, l.next.val ≤ l.effects.list.val.length →
      l.take copy ⦃ r => l.Reads r.1 r.2 ⦄)

end rules.effects
