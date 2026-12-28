import Rules.Funs
open Aeneas Aeneas.Std Result WP

namespace rules.effects

/-- The signed word in a player file, read back into a wide number. -/
def signed_word (n : Std.I64) : Std.I64 := core.convert.num.FromI64I32.from (IScalar.cast .I32 n)

/-- The two wide numbers are stored as signed 32-bit words. Both hours and rounds are
written, including the last one. Nothing that costs mana goes into the save. -/
def lasting.Effect.saved {W : Type} (e : lasting.Effect W) : Option lasting.Kept :=
  let entry : Option lasting.Kept := some {
      of := e.of
      left := e.left
      change := {
        on := e.change.on
        «by» := signed_word e.change.by
        flags := signed_word e.change.flags } }
  match e.lasts with
  | .Mana cost _ =>
    match cost with
    | 0#iscalar => entry
    | _ => none
  | .Hours | .Rounds => entry

/-- The save keeps every such effect once in its place, even when two are alike. -/
def OnlyEffectsWithoutUpkeepAreWrittenInOrder (W : Type) : Prop :=
  ∀ (copy : core.marker.Copy W) (e : Effects W),
    e.kept copy ⦃ v => v.val = e.list.val.filterMap (fun x => x.2.saved) ⦄

end rules.effects
