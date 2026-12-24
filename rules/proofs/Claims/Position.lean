import Rules.Funs
open Aeneas Aeneas.Std Result

/-! What hit points make of a position, for every position, every number and every condition. -/

namespace rules.position

/-- From the worst to the best, as the numbers of the C++ server. -/
def Position.rank : Position → Nat
  | .Dead => 0 | .MortallyWounded => 1 | .Incapacitated => 2 | .Stunned => 3 | .Sleeping => 4
  | .Resting => 5 | .Sitting => 6 | .Fighting => 7 | .Standing => 8 | .Mounted => 9

/-- The rule as spec/position.spock has it, written without a look at the code. -/
def rule (hits : Int) (paralysed mounted : Bool) (was : Position) : Position :=
  if hits > 0 then
    if was.rank > 3 then was
    else if paralysed then .Stunned
    else if mounted then .Mounted
    else .Standing
  else if hits > -3 then .Stunned
  else if hits > -6 then .Incapacitated
  else if hits > -11 then .MortallyWounded
  else .Dead

/-- The code always answers, and the answer is that of the rule. -/
def UpdatedIsTheRule : Prop := ∀ (was : Position) (c : Condition),
  Position.updated was c = ok (rule c.hit_points.val c.paralysed c.mounted was)

end rules.position
