import Claims.Save
import Proofs.Answer
open Aeneas Aeneas.Std Result WP

/-! A new save, which keeps all the rules. The reader begins with one. -/

namespace savefile

theorem Bounded.default (MOST : Usize) : ∃ t : text.Bounded MOST,
    text.Bounded.Insts.CoreDefaultDefault.default MOST = ok t ∧ t.val = [] :=
  ⟨alloc.vec.Vec.new U8, by simp [text.Bounded.Insts.CoreDefaultDefault.default,
    alloc.vec.Vec.Insts.CoreDefaultDefault.default], by simp⟩

theorem Fits.none (most : Nat) : Fits most [] := by simp [Fits]

/-- A new one has no skills and no effects. The others may be anything. -/
def Character.From (t : record.Character) : Prop := t.skills.val = [] ∧ t.effects.val = []

theorem Character.default : ∃ c, record.Character.Insts.CoreDefaultDefault.default = ok c ∧ Character.Valid c ∧
    Character.From c := by
  simp only [record.Character.Insts.CoreDefaultDefault.default,
    record.Tongues.Insts.CoreDefaultDefault.default, record.Names.Insts.CoreDefaultDefault.default,
    text.Private.Insts.CoreDefaultDefault.default, record.Times.Insts.CoreDefaultDefault.default,
    record.Body.Insts.CoreDefaultDefault.default, record.Levels.Insts.CoreDefaultDefault.default,
    record.Abilities.Insts.CoreDefaultDefault.default, record.Points.Insts.CoreDefaultDefault.default,
    record.Skills.Insts.CoreDefaultDefault.default, record.Conditions.Insts.CoreDefaultDefault.default,
    record.Effects.Insts.CoreDefaultDefault.default, record.Poofs.Insts.CoreDefaultDefault.default,
    record.Guild.Insts.CoreDefaultDefault.default, record.Youth.Insts.CoreDefaultDefault.default,
    record.GuildPapers.Insts.CoreDefaultDefault.default, record.God.Insts.CoreDefaultDefault.default,
    record.Kills.Insts.CoreDefaultDefault.default, text.Bounded.Insts.CoreDefaultDefault.default,
    core.option.Option.Insts.CoreDefaultDefault.default, alloc.vec.Vec.Insts.CoreDefaultDefault.default,
    core.default.DefaultArray.default]
  work_out
  refine ⟨_, rfl, ?_⟩
  simp [Character.Valid, Names.Valid, Poofs.Valid, Skills.Valid, Effects.Valid, Fits, Character.From]
  scalar_tac

/-- What there is before the file is asked. -/
theorem Save.default : ∃ s, Save.Insts.CoreDefaultDefault.default = ok s ∧ Save.Valid s ∧
    Character.From s.character ∧ s.items.val = [] ∧ s.aliases.val = [] := by
  obtain ⟨c, default, valid, is⟩ := Character.default
  unfold Save.Insts.CoreDefaultDefault.default items.Items.Insts.CoreDefaultDefault.default
    record.Aliases.Insts.CoreDefaultDefault.default alloc.vec.Vec.Insts.CoreDefaultDefault.default
  rw [default]
  refine ⟨{ character := c, items := alloc.vec.Vec.new _, aliases := alloc.vec.Vec.new _ }, by work_out,
    ⟨valid, ?_, ?_⟩, is, by simp, by simp⟩
  · simp [Items.Valid, Entries.Valid]
  · simp [Aliases.Valid]

end savefile
