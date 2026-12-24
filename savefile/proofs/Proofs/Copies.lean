import Proofs.Way
open Aeneas Aeneas.Std Result WP

/-! A copy of a save is the save. -/

namespace savefile

theorem copy_all {T : Type} {c : core.clone.Clone T} (h : ∀ x, c.clone x = ok x) (v : alloc.vec.Vec T) :
    alloc.vec.CloneVec.clone c v = ok v := by
  unfold alloc.vec.CloneVec.clone
  obtain ⟨l, is, h⟩ := answer (Slice.clone_spec (clone := c.clone) (s := v.slice) fun x _ => h x)
  rw [is, ← h]
  work_out

theorem copy_array {T : Type} {n : Usize} {c : core.clone.Clone T} (h : ∀ x, c.clone x = ok x) (a : Array T n) :
    core.array.CloneArray.clone c a = ok a := by
  obtain ⟨b, is, rfl⟩ := answer (core.array.CloneArray.clone_spec c a fun x _ => h x)
  exact is

theorem Bounded.clone {MOST : Usize} (t : text.Bounded MOST) :
    text.Bounded.Insts.CoreCloneClone.clone t = ok t := by
  unfold text.Bounded.Insts.CoreCloneClone.clone
  rw [copy_all fun _ => rfl]
  work_out

theorem Private.clone (t : text.Private) : text.Private.Insts.CoreCloneClone.clone t = ok t := by
  unfold text.Private.Insts.CoreCloneClone.clone
  rw [Bounded.clone]
  work_out

/-! These have only numbers and arrays of them. -/

theorem Times.clone (t : record.Times) : record.Times.Insts.CoreCloneClone.clone t = ok t := by
  unfold record.Times.Insts.CoreCloneClone.clone
  simp [lift, copy_array]

theorem Body.clone (t : record.Body) : record.Body.Insts.CoreCloneClone.clone t = ok t := by
  unfold record.Body.Insts.CoreCloneClone.clone
  simp [lift, copy_array]

theorem Levels.clone (t : record.Levels) : record.Levels.Insts.CoreCloneClone.clone t = ok t := by
  unfold record.Levels.Insts.CoreCloneClone.clone
  simp [lift, copy_array]

theorem Abilities.clone (t : record.Abilities) : record.Abilities.Insts.CoreCloneClone.clone t = ok t := by
  unfold record.Abilities.Insts.CoreCloneClone.clone
  simp [lift, copy_array]

theorem Points.clone (t : record.Points) : record.Points.Insts.CoreCloneClone.clone t = ok t := by
  unfold record.Points.Insts.CoreCloneClone.clone
  simp [lift, copy_array]

theorem Conditions.clone (t : record.Conditions) : record.Conditions.Insts.CoreCloneClone.clone t = ok t := by
  unfold record.Conditions.Insts.CoreCloneClone.clone
  simp [lift, copy_array]

theorem Guild.clone (t : record.Guild) : record.Guild.Insts.CoreCloneClone.clone t = ok t := by
  unfold record.Guild.Insts.CoreCloneClone.clone
  simp [lift, copy_array]

theorem Youth.clone (t : record.Youth) : record.Youth.Insts.CoreCloneClone.clone t = ok t := by
  unfold record.Youth.Insts.CoreCloneClone.clone
  simp [lift, copy_array]

theorem GuildPapers.clone (t : record.GuildPapers) : record.GuildPapers.Insts.CoreCloneClone.clone t = ok t := by
  unfold record.GuildPapers.Insts.CoreCloneClone.clone
  simp [lift, copy_array]

theorem God.clone (t : record.God) : record.God.Insts.CoreCloneClone.clone t = ok t := by
  unfold record.God.Insts.CoreCloneClone.clone
  simp [lift, copy_array]

theorem Kills.clone (t : record.Kills) : record.Kills.Insts.CoreCloneClone.clone t = ok t := by
  unfold record.Kills.Insts.CoreCloneClone.clone
  simp [lift, copy_array]

theorem Skill.clone (t : record.Skill) : record.Skill.Insts.CoreCloneClone.clone t = ok t := by
  unfold record.Skill.Insts.CoreCloneClone.clone
  simp [lift, copy_array]

theorem Effect.clone (t : record.Effect) : record.Effect.Insts.CoreCloneClone.clone t = ok t := by
  unfold record.Effect.Insts.CoreCloneClone.clone
  simp [lift, copy_array]

theorem ItemEffect.clone (t : record.ItemEffect) : record.ItemEffect.Insts.CoreCloneClone.clone t = ok t := by
  unfold record.ItemEffect.Insts.CoreCloneClone.clone
  simp [lift, copy_array]

theorem Death.clone (t : record.Death) : record.Death.Insts.CoreCloneClone.clone t = ok t := by
  unfold record.Death.Insts.CoreCloneClone.clone
  simp [lift, copy_array]

theorem Names.clone (t : record.Names) : record.Names.Insts.CoreCloneClone.clone t = ok t := by
  unfold record.Names.Insts.CoreCloneClone.clone
  simp [Bounded.clone]

theorem Poofs.clone (t : record.Poofs) : record.Poofs.Insts.CoreCloneClone.clone t = ok t := by
  unfold record.Poofs.Insts.CoreCloneClone.clone
  simp [lift, Bounded.clone]

theorem Skills.clone (t : record.Skills) : record.Skills.Insts.CoreCloneClone.clone t = ok t := by
  unfold record.Skills.Insts.CoreCloneClone.clone
  rw [copy_all Skill.clone]
  work_out

theorem Effects.clone (t : record.Effects) : record.Effects.Insts.CoreCloneClone.clone t = ok t := by
  unfold record.Effects.Insts.CoreCloneClone.clone
  rw [copy_all Effect.clone]
  work_out

theorem Alias.clone (t : record.Alias) : record.Alias.Insts.CoreCloneClone.clone t = ok t := by
  unfold record.Alias.Insts.CoreCloneClone.clone
  simp [Bounded.clone]

theorem Aliases.clone (t : record.Aliases) : record.Aliases.Insts.CoreCloneClone.clone t = ok t := by
  unfold record.Aliases.Insts.CoreCloneClone.clone
  rw [copy_all Alias.clone]
  work_out

theorem MaybeDeath.clone (t : Option record.Death) :
    core.option.Option.Insts.CoreCloneClone.clone record.Death.Insts.CoreCloneClone t = ok t := by
  cases t <;> simp [core.option.Option.Insts.CoreCloneClone.clone, Death.clone]

theorem Item.clone (t : record.Item) : record.Item.Insts.CoreCloneClone.clone t = ok t := by
  unfold record.Item.Insts.CoreCloneClone.clone
  simp [lift, Bounded.clone, copy_array, ItemEffect.clone]

theorem Holder.clone (t : items.Holder items.ItemIndex) :
    items.Holder.Insts.CoreCloneClone.clone items.ItemIndex.Insts.CoreCloneClone t = ok t := by
  cases t <;> simp [items.Holder.Insts.CoreCloneClone.clone, slot.Slot.Insts.CoreCloneClone.clone,
    items.ItemIndex.Insts.CoreCloneClone.clone]

theorem Items.clone (t : items.Items) : items.Items.Insts.CoreCloneClone.clone t = ok t := by
  unfold items.Items.Insts.CoreCloneClone.clone
  rw [copy_all]
  · work_out
  · rintro ⟨h, i⟩
    simp [core.clone.CloneTuple2.clone, Holder.clone, Item.clone]

theorem Character.clone (t : record.Character) : record.Character.Insts.CoreCloneClone.clone t = ok t := by
  unfold record.Character.Insts.CoreCloneClone.clone record.Tongues.Insts.CoreCloneClone.clone
  simp [lift, copy_array, Bounded.clone, Private.clone, Times.clone, Body.clone, Levels.clone, Abilities.clone, Points.clone, Conditions.clone, Guild.clone, Youth.clone, GuildPapers.clone, God.clone, Kills.clone,
    Names.clone, Poofs.clone, Skills.clone, Effects.clone, MaybeDeath.clone]

theorem Save.clone (t : Save) : Save.Insts.CoreCloneClone.clone t = ok t := by
  unfold Save.Insts.CoreCloneClone.clone
  simp [Character.clone, Items.clone, Aliases.clone]

end savefile
