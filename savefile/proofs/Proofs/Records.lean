import Proofs.Arrays
open Aeneas Aeneas.Std Result WP

/-! The records: each of their fields is good, so they are. The order of the fields is that of the
Rust code, or Lean refuses it. -/

namespace savefile

/-- What a `Part` does, as the macro `fields!` puts it. -/
local macro "same" : term => `(fun _ _ _ => rfl)

theorem Skill.good : Good record.Skill.Insts.SavefilePassPart Any Any :=
  .whole (.two same U8.good Bool.good)

theorem ItemEffect.good : Good record.ItemEffect.Insts.SavefilePassPart Any Any :=
  .whole (.two same I16.good I32.good)

theorem Guild.good : Good record.Guild.Insts.SavefilePassPart Any Any :=
  .whole (.two same U8.good I8.good)

theorem God.good : Good record.God.Insts.SavefilePassPart Any Any :=
  .whole (.two same I32.good U32.good)

theorem Levels.good : Good record.Levels.Insts.SavefilePassPart Any Any :=
  .whole (.two same (Array.good U8.good (by simp)) (Array.good U8.good (by simp)))

theorem Times.good : Good record.Times.Insts.SavefilePassPart Any Any :=
  .whole (.three same I32.good I32.good I32.good)

theorem Body.good : Good record.Body.Insts.SavefilePassPart Any Any :=
  .whole (.three same U8.good U8.good I8.good)

theorem Conditions.good : Good record.Conditions.Insts.SavefilePassPart Any Any :=
  .whole (.three same I8.good I8.good I8.good)

theorem Death.good : Good record.Death.Insts.SavefilePassPart Any Any :=
  .whole (.three same I8.good U8.good U32.good)

theorem GuildPapers.good : Good record.GuildPapers.Insts.SavefilePassPart Any Any :=
  .whole (.three same I32.good I32.good I32.good)

theorem Kills.good : Good record.Kills.Insts.SavefilePassPart Any Any :=
  .whole (.three same I32.good I32.good I32.good)

theorem Place.good : Good ⟨record.Place.Insts.SavefilePassPart.pass⟩ Any Any :=
  .whole (.three same I16.good I16.good I16.good)

/-! Of a longer one, `rest` is what comes after the first four. -/

theorem Effect.good : Good record.Effect.Insts.SavefilePassPart Any Any :=
  .whole (.more (More := ⟨record.PartEffect.pass.rest⟩) same I16.good I16.good I32.good I8.good
    (.one (From := Any) same I32.good))

theorem Header.good : Good Header.Insts.SavefilePassPart Any Any :=
  .whole (.more (More := ⟨PartHeader.pass.rest⟩) same U32.good I32.good I32.good I32.good
    (.one (From := Any) same I32.good))

theorem Youth.good : Good record.Youth.Insts.SavefilePassPart Any Any :=
  .whole (.more (More := ⟨record.PartYouth.pass.rest⟩) same I8.good I8.good I32.good I8.good
    (.two (From := Any) same I8.good I8.good))

theorem Abilities.good : Good record.Abilities.Insts.SavefilePassPart Any Any :=
  .whole (.more (More := ⟨record.PartAbilities.pass.rest⟩) same I8.good I8.good I8.good I8.good
    (.three (From := Any) same I8.good I8.good I8.good))

theorem Points.good : Good record.Points.Insts.SavefilePassPart Any Any :=
  .whole (.more (More := ⟨record.PartPoints.pass.rest⟩) same I16.good I16.good I32.good I32.good
    (.more (More := ⟨record.PartPoints.pass.rest.rest⟩) (From := Any) same I16.good I16.good I16.good I32.good
    (.more (More := ⟨record.PartPoints.pass.rest.rest.rest⟩) (From := Any) same I32.good U32.good I16.good I16.good
    (.three (From := Any) same I32.good I32.good I32.good))))

/-- Each of the four fits. -/
def Names.Valid (t : record.Names) : Prop := Fits 4095 t.name.val ∧ Fits 4095 t.short_description.val ∧
  Fits 4095 t.description.val ∧ Fits 4095 t.title.val

theorem Names.good : Good record.Names.Insts.SavefilePassPart Names.Valid Any :=
  .whole (.four same LongText.good LongText.good LongText.good LongText.good (fun _ v => v)
    (fun _ _ _ _ _ _ a b c d => ⟨a, b, c, d⟩))

def Poofs.Valid (t : record.Poofs) : Prop := Fits 255 t.arrival.val ∧ Fits 255 t.departure.val

theorem Poofs.good : Good record.Poofs.Insts.SavefilePassPart Poofs.Valid Any :=
  .whole (.three same I8.good ShortText.good ShortText.good (fun _ v => ⟨trivial, v⟩)
    (fun _ _ _ _ _ _ a b => ⟨a, b⟩))

end savefile
