import Claims.Life
import Proofs.Position
import Proofs.Table
open Aeneas Aeneas.Std Result WP

namespace rules.life

private theorem adjusted_dead (hp : Std.I32) (new_hp : Std.I32) (body : Body) :
    Life.adjusted { hit_points := hp, state := .Died } new_hp body =
      ok { hit_points := hp, state := .Died } := by
  simp [Life.adjusted, Life.is_dead]

private theorem adjusted_alive (hp : Std.I32) (was : position.Position) (new_hp : Std.I32) (body : Body) :
    Life.adjusted { hit_points := hp, state := .At was } new_hp body =
      ok { hit_points := new_hp, state := .At (rules.position.rule new_hp.val body.paralysed body.mounted was) } := by
  have hu := rules.position.updated_is_the_rule was
    { hit_points := new_hp, paralysed := body.paralysed, mounted := body.mounted }
  simp [Life.adjusted, Life.is_dead, Life.position, life.position, hu]

private theorem with_dead (hp : Std.I32) (new_hp : Std.I32) (body : Body) :
    Life.with { hit_points := hp, state := .Died } new_hp body =
      ok ({ hit_points := hp, state := .Died }, .Nothing) := by
  simp [Life.with, adjusted_dead]

private theorem with_alive (hp : Std.I32) (was : position.Position) (new_hp : Std.I32) (body : Body) :
    ∃ l' out,
      Life.with { hit_points := hp, state := .At was } new_hp body = ok (l', out) ∧
      ((out = .Died ∧ l'.state = .Died) ∨ (out = .Nothing ∧ ∃ p, l'.state = .At p)) := by
  simp only [Life.with, adjusted_alive, bind_ok]
  cases hpos : rules.position.rule new_hp.val body.paralysed body.mounted was with
  | Dead =>
      refine ⟨{ hit_points := new_hp, state := .Died }, .Died, ?_, Or.inl ⟨rfl, rfl⟩⟩
      simp [Life.ended, Life.is_dead]
  | MortallyWounded | Incapacitated | Stunned | Sleeping | Resting | Sitting | Fighting | Standing | Mounted =>
      exact ⟨{ hit_points := new_hp, state := .At _ }, .Nothing, rfl, Or.inr ⟨rfl, _, rfl⟩⟩

private theorem restored_wp (has : Std.I32) (gain : Std.U64) (most : Std.I32) :
    restored has gain most ⦃ _ => True ⦄ := by
  unfold restored
  simp only [lift, bind_ok]
  step as ⟨room, hroom⟩
  by_cases hneg : room < 0#i64
  · simp only [hneg, ite_true, spec_ok]
  · simp only [hneg, ite_false]
    by_cases hge : gain ≥ IScalar.hcast .U64 room
    · simp only [hge, ite_true, spec_ok]
    · simp only [hge, ite_false]
      have hroom_u64 : (IScalar.hcast .U64 room).val = room.val.toNat := by
        obtain ⟨y, hy, is⟩ :=
          rules.table.answer (IScalar.hcast_inBounds_spec .U64 room ⟨by scalar_tac, by scalar_tac⟩)
        simp only [lift, ok.injEq] at hy
        subst hy
        omega
      have hgain_i64 : (UScalar.hcast .I64 gain).val = gain.val := by
        obtain ⟨z, hz, iz⟩ :=
          rules.table.answer (UScalar.hcast_inBounds_spec .I64 gain (by scalar_tac))
        simp only [lift, ok.injEq] at hz
        subst hz
        exact iz
      have hgain_lt : (gain.val : Int) < room.val := by
        have h1 : 0 ≤ room.val := by scalar_tac
        have h2 : gain.val < (IScalar.hcast .U64 room).val := by scalar_tac
        omega
      have hmax : (IScalar.cast .I64 has).val + (UScalar.hcast .I64 gain).val ≤ I64.max := by
        rw [hgain_i64]; scalar_tac
      step as ⟨i5, hi5⟩
      trivial

private theorem restored_total (has : Std.I32) (gain : Std.U64) (most : Std.I32) :
    ∃ res, restored has gain most = ok res := by
  obtain ⟨res, hres, -⟩ := rules.table.answer (restored_wp has gain most)
  exact ⟨res, hres⟩

private theorem execStep_spec (l : Life) (s : Step) :
    ∃ l' d,
      execStep l s = ok (l', d) ∧
      (l.state = .Died → l' = l ∧ d = 0) ∧
      (∀ was, l.state = .At was → (d = 0 ∧ ∃ p, l'.state = .At p) ∨ (d = 1 ∧ l'.state = .Died)) := by
  cases s with
  | wounded amount body =>
      cases l with | mk hp st =>
      cases st with
      | Died =>
          refine ⟨{ hit_points := hp, state := .Died }, 0, ?_, fun _ => ⟨rfl, rfl⟩, (fun _ h => by cases h)⟩
          simp only [execStep, Life.wounded, lift, bind_ok]
          split_ifs <;> simp [with_dead, bind_ok]
      | At was =>
          simp only [execStep, Life.wounded, lift, bind_ok]
          split_ifs with hlt
          · simp only [bind_ok]
            rcases with_alive hp was (core.num.I32.saturating_sub hp 0#i32) body with ⟨l', out, hok, hout⟩
            rw [hok]
            rcases hout with ⟨rfl, hd⟩ | ⟨rfl, p, hp'⟩
            · exact ⟨l', 1, by simp [bind_ok], (fun h => by cases h), fun _ _ => Or.inr ⟨rfl, hd⟩⟩
            · exact ⟨l', 0, by simp [bind_ok], (fun h => by cases h), fun _ _ => Or.inl ⟨rfl, p, hp'⟩⟩
          · simp only [bind_ok]
            rcases with_alive hp was (core.num.I32.saturating_sub hp amount) body with ⟨l', out, hok, hout⟩
            rw [hok]
            rcases hout with ⟨rfl, hd⟩ | ⟨rfl, p, hp'⟩
            · exact ⟨l', 1, by simp [bind_ok], (fun h => by cases h), fun _ _ => Or.inr ⟨rfl, hd⟩⟩
            · exact ⟨l', 0, by simp [bind_ok], (fun h => by cases h), fun _ _ => Or.inl ⟨rfl, p, hp'⟩⟩
  | drained amount =>
      cases l with | mk hp st =>
      cases st with
      | Died =>
          refine ⟨{ hit_points := hp, state := .Died }, 0, ?_, fun _ => ⟨rfl, rfl⟩, (fun _ h => by cases h)⟩
          simp [execStep, Life.drained, Life.is_dead, bind_ok]
      | At was =>
          simp only [execStep, Life.drained, Life.is_dead, lift, bind_ok, Bool.false_eq_true, ite_false]
          split_ifs <;>
          · simp only [bind_ok]
            exact ⟨{ hit_points := _, state := .At was }, 0, rfl, (fun h => by cases h), fun _ _ => Or.inl ⟨rfl, was, rfl⟩⟩
  | healed amount most body =>
      cases l with | mk hp st =>
      cases st with
      | Died =>
          simp only [execStep, Life.healed, lift, bind_ok]
          split_ifs <;>
          · simp only [bind_ok]
            rcases restored_total hp _ _ with ⟨after, hafter⟩
            rw [hafter]
            simp only [bind_ok]
            split_ifs <;>
            · simp only [bind_ok, adjusted_dead]
              exact ⟨{ hit_points := hp, state := .Died }, 0, rfl, fun _ => ⟨rfl, rfl⟩, (fun _ h => by cases h)⟩
      | At was =>
          simp only [execStep, Life.healed, lift, bind_ok]
          split_ifs <;>
          · simp only [bind_ok]
            rcases restored_total hp _ _ with ⟨after, hafter⟩
            rw [hafter]
            simp only [bind_ok]
            split_ifs <;>
            · simp only [bind_ok, adjusted_alive]
              exact ⟨{ hit_points := _, state := .At _ }, 0, rfl, (fun h => by cases h), fun _ _ => Or.inl ⟨rfl, _, rfl⟩⟩
  | adjusted new_hp body =>
      cases l with | mk hp st =>
      cases st with
      | Died =>
          exact ⟨{ hit_points := hp, state := .Died }, 0, by simp [execStep, adjusted_dead, bind_ok], fun _ => ⟨rfl, rfl⟩, (fun _ h => by cases h)⟩
      | At was =>
          exact ⟨{ hit_points := new_hp, state := .At (rules.position.rule new_hp.val body.paralysed body.mounted was) }, 0, by simp [execStep, adjusted_alive, bind_ok], (fun h => by cases h), fun _ _ => Or.inl ⟨rfl, _, rfl⟩⟩
  | ended =>
      cases l with | mk hp st =>
      cases st with
      | Died =>
          exact ⟨{ hit_points := hp, state := .Died }, 0, by simp [execStep, Life.ended, Life.is_dead, bind_ok], fun _ => ⟨rfl, rfl⟩, (fun _ h => by cases h)⟩
      | At was =>
          exact ⟨{ hit_points := hp, state := .Died }, 1, by simp [execStep, Life.ended, Life.is_dead, bind_ok], (fun h => by cases h), fun _ _ => Or.inr ⟨rfl, rfl⟩⟩

theorem life_invariants : LifeInvariants := by
  refine ⟨?_, adjusted_alive⟩
  intro l steps
  induction steps generalizing l with
  | nil =>
      refine ⟨l, 0, rfl, fun _ => ⟨rfl, rfl⟩, fun was h => ⟨Nat.zero_le 1, ?_⟩⟩
      constructor
      · intro h0; cases h0
      · intro hd; rw [h] at hd; cases hd
  | cons s rest ih =>
      rcases execStep_spec l s with ⟨l1, d1, hstep, hdead1, halive1⟩
      rcases ih l1 with ⟨l2, d2, hrest, hdead2, halive2⟩
      refine ⟨l2, d1 + d2, ?_, ?_, ?_⟩
      · simp [runSteps, hstep, hrest]
      · intro hdead
        rcases hdead1 hdead with ⟨rfl, rfl⟩
        rcases hdead2 hdead with ⟨rfl, rfl⟩
        exact ⟨rfl, rfl⟩
      · intro was halive
        rcases halive1 was halive with ⟨rfl, p, hp⟩ | ⟨rfl, hd⟩
        · rcases halive2 p hp with ⟨hle, hiff⟩
          simpa using And.intro hle hiff
        · rcases hdead2 hd with ⟨rfl, rfl⟩
          exact ⟨Nat.le_refl 1, ⟨fun _ => hd, fun _ => rfl⟩⟩

end rules.life
