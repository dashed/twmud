import Proofs.Death
import Proofs.Effects
import Proofs.New
import Proofs.Skills
import Proofs.Tongues
open Aeneas Aeneas.Std Result WP

/-! The character: all its fields, four at a time. -/

namespace savefile

local macro "same" : term => `(fun _ _ _ => rfl)

/-- Four fields that may be anything at first, and then the rest. -/
local macro_rules
  | `(tactic| each_field) => `(tactic| (intros; refine ⟨?_, ?_, ?_, ?_, ?_⟩ <;> first | trivial | assumption))

namespace Character
open record.PartCharacter.pass

theorem last : Good ⟨rest.rest.rest.rest.rest.rest.rest.rest.rest⟩ Character.Valid Any (fun _ => 2)
    (fun t s => { s with dropped := t.dropped }) :=
  .as (.one same U16.good) fun _ _ => rfl

theorem ninth : Good ⟨rest.rest.rest.rest.rest.rest.rest.rest⟩ Character.Valid Any (fun _ => 30)
    (fun t s => { s with
      god := t.god, log := t.log, kills := t.kills, hit_point_rule := t.hit_point_rule, dropped := t.dropped }) :=
  .as (.more (More := ⟨rest.rest.rest.rest.rest.rest.rest.rest.rest⟩) same God.good I32.good Kills.good I32.good last) fun _ _ => rfl

theorem eighth : Good ⟨rest.rest.rest.rest.rest.rest.rest⟩ Character.Valid Any (fun _ => 60)
    (fun t s => { s with
      death := t.death, wimpy := t.wimpy, youth := t.youth, guild_papers := t.guild_papers,
      god := t.god, log := t.log, kills := t.kills, hit_point_rule := t.hit_point_rule, dropped := t.dropped }) :=
  .as (.more (More := ⟨rest.rest.rest.rest.rest.rest.rest.rest⟩) same MaybeDeath.good I16.good Youth.good
    GuildPapers.good ninth) fun _ _ => rfl

theorem seventh : Good ⟨rest.rest.rest.rest.rest.rest⟩ Character.Valid Any (fun _ => 578)
    (fun t s => { s with
      prompt := t.prompt, guild := t.guild, channels := t.channels, host := t.host,
      death := t.death, wimpy := t.wimpy, youth := t.youth, guild_papers := t.guild_papers,
      god := t.god, log := t.log, kills := t.kills, hit_point_rule := t.hit_point_rule, dropped := t.dropped }) :=
  .as (.more (More := ⟨rest.rest.rest.rest.rest.rest.rest⟩) same ShortText.good Guild.good I32.good Private.good eighth
    (fun _ v => ⟨v.2.2.2.2.2.1, trivial, trivial, v.2.2.2.2.2.2⟩)
    (fun _ _ _ _ _ v a _ _ d => ⟨v.1, v.2.1, v.2.2.1, v.2.2.2.1, v.2.2.2.2.1, a, d⟩)) fun _ _ => rfl

theorem sixth : Good ⟨rest.rest.rest.rest.rest⟩ Character.Valid (fun s => s.effects.val = [])
    (fun t => 14 * t.effects.val.length + 1097)
    (fun t s => { s with
      conditions := t.conditions, effects := t.effects, poofs := t.poofs, deletion := t.deletion,
      prompt := t.prompt, guild := t.guild, channels := t.channels, host := t.host,
      death := t.death, wimpy := t.wimpy, youth := t.youth, guild_papers := t.guild_papers,
      god := t.god, log := t.log, kills := t.kills, hit_point_rule := t.hit_point_rule, dropped := t.dropped }) :=
  .as (.more (More := ⟨rest.rest.rest.rest.rest.rest⟩) same Conditions.good Effects.good Poofs.good I16.good seventh
    (fun _ v => ⟨trivial, v.2.2.2.1, v.2.2.2.2.1, trivial⟩)
    (fun _ _ _ _ _ v _ b c _ => ⟨v.1, v.2.1, v.2.2.1, b, c, v.2.2.2.2.2⟩)
    (fun _ _ h => ⟨trivial, h, trivial, trivial, trivial⟩)) fun _ _ => rfl

theorem fifth : Good ⟨rest.rest.rest.rest⟩ Character.Valid From (fun t => 14 * t.effects.val.length + 2091)
    (fun t s => { s with
      invisible := t.invisible, trust := t.trust, skills := t.skills, saving_throws := t.saving_throws,
      conditions := t.conditions, effects := t.effects, poofs := t.poofs, deletion := t.deletion,
      prompt := t.prompt, guild := t.guild, channels := t.channels, host := t.host,
      death := t.death, wimpy := t.wimpy, youth := t.youth, guild_papers := t.guild_papers,
      god := t.god, log := t.log, kills := t.kills, hit_point_rule := t.hit_point_rule, dropped := t.dropped }) :=
  .as (.more (More := ⟨rest.rest.rest.rest.rest⟩) same I8.good I8.good Skills.good (Array.good I16.good (by simp)) sixth
    (fun _ v => ⟨trivial, trivial, v.2.2.1, trivial⟩)
    (fun _ _ _ _ _ v _ _ c _ => ⟨v.1, v.2.1, c, v.2.2.2⟩)
    (fun _ _ h => ⟨trivial, trivial, h.1, trivial, h.2⟩)) fun _ _ => rfl

theorem fourth : Good ⟨rest.rest.rest⟩ Character.Valid From (fun t => 14 * t.effects.val.length + 2146)
    (fun t s => { s with
      points := t.points, alignment := t.alignment, practices := t.practices, flags := t.flags,
      invisible := t.invisible, trust := t.trust, skills := t.skills, saving_throws := t.saving_throws,
      conditions := t.conditions, effects := t.effects, poofs := t.poofs, deletion := t.deletion,
      prompt := t.prompt, guild := t.guild, channels := t.channels, host := t.host,
      death := t.death, wimpy := t.wimpy, youth := t.youth, guild_papers := t.guild_papers,
      god := t.god, log := t.log, kills := t.kills, hit_point_rule := t.hit_point_rule, dropped := t.dropped }) :=
  .as (.more (More := ⟨rest.rest.rest.rest⟩) same Points.good I32.good I8.good U32.good fifth) fun _ _ => rfl

theorem third : Good ⟨rest.rest⟩ Character.Valid From (fun t => 14 * t.effects.val.length + 2189)
    (fun t s => { s with
      classes := t.classes, levels := t.levels, race := t.race, abilities := t.abilities,
      points := t.points, alignment := t.alignment, practices := t.practices, flags := t.flags,
      invisible := t.invisible, trust := t.trust, skills := t.skills, saving_throws := t.saving_throws,
      conditions := t.conditions, effects := t.effects, poofs := t.poofs, deletion := t.deletion,
      prompt := t.prompt, guild := t.guild, channels := t.channels, host := t.host,
      death := t.death, wimpy := t.wimpy, youth := t.youth, guild_papers := t.guild_papers,
      god := t.god, log := t.log, kills := t.kills, hit_point_rule := t.hit_point_rule, dropped := t.dropped }) :=
  .as (.more (More := ⟨rest.rest.rest⟩) same U16.good Levels.good I16.good Abilities.good fourth) fun _ _ => rfl

theorem second : Good ⟨rest⟩ Character.Valid From (fun t => 14 * t.effects.val.length + 2212)
    (fun t s => { s with
      times := t.times, home := t.home, room := t.room, body := t.body,
      classes := t.classes, levels := t.levels, race := t.race, abilities := t.abilities,
      points := t.points, alignment := t.alignment, practices := t.practices, flags := t.flags,
      invisible := t.invisible, trust := t.trust, skills := t.skills, saving_throws := t.saving_throws,
      conditions := t.conditions, effects := t.effects, poofs := t.poofs, deletion := t.deletion,
      prompt := t.prompt, guild := t.guild, channels := t.channels, host := t.host,
      death := t.death, wimpy := t.wimpy, youth := t.youth, guild_papers := t.guild_papers,
      god := t.god, log := t.log, kills := t.kills, hit_point_rule := t.hit_point_rule, dropped := t.dropped }) :=
  .as (.more (More := ⟨rest.rest⟩) same Times.good I32.good I32.good Body.good third) fun _ _ => rfl

theorem good : Good record.Character.Insts.SavefilePassPart Character.Valid From
    fun t => 14 * t.effects.val.length + 18889 :=
  .whole (.more (More := ⟨rest⟩) same Tongues.good I32.good Names.good Private.good second
    (fun _ v => ⟨trivial, trivial, v.1, v.2.1⟩)
    (fun _ _ _ _ _ v _ _ c d => ⟨c, d, v.2.2⟩))

end Character
end savefile
