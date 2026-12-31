import Claims.Life
import Proofs.Position
open Aeneas Aeneas.Std Result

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

private theorem restored_total (has : Std.I32) (gain : Std.U64) (most : Std.I32) :
    ∃ res, restored has gain most = ok res := by
  unfold restored
  simp only [bind_ok, lift]
  have hsub : ∃ r : Std.I64, (IScalar.cast .I64 most - IScalar.cast .I64 has) = ok r := by
    have h1 := has.hBounds
    have h2 := most.hBounds
    refine ⟨_, ?_⟩
    exact Std.I64.sub_eq (by
      simp [IScalar.cast, Std.I32.min, Std.I32.max, Std.I64.min, Std.I64.max] at *
      omega)
  rcases hsub with ⟨room, hroom⟩
  rw [hroom]
  simp only [bind_ok]
  split_ifs with hneg
  · exact ⟨most, rfl⟩
  · split_ifs with hge
    · exact ⟨most, rfl⟩
    · have hadd : ∃ s : Std.I64, (IScalar.cast .I64 has + UScalar.hcast .I64 gain) = ok s := by
        have h1 := has.hBounds
        have h2 := most.hBounds
        have hroomv : room.val = most.val - has.val := by
          have := Std.I64.sub_spec (x := IScalar.cast .I64 most) (y := IScalar.cast .I64 has)
          rw [hroom] at this
          simp [IScalar.cast] at this ⊢
          omega
        have hgain_lt : gain.val < room.val := by
          simp [IScalar.hcast, Std.I64.min, Std.I64.max] at hneg hge
          omega
        refine ⟨_, ?_⟩
        exact Std.I64.add_eq (by
          simp [IScalar.cast, UScalar.hcast, Std.I32.min, Std.I32.max, Std.I64.min, Std.I64.max] at *
          omega)
      rcases hadd with ⟨s, hs⟩
      rw [hs]
      simp [bind_ok, lift]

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
          refine ⟨{ hit_points := hp, state := .Died }, 0, ?_, fun _ => ⟨rfl, rfl⟩, fun _ h => nomatch h⟩
          simp only [execStep, Life.wounded, lift, bind_ok]
          split_ifs <;> simp [with_dead, bind_ok]
      | At was =>
          simp only [execStep, Life.wounded, lift, bind_ok]
          split_ifs with hlt
          · simp only [bind_ok]
            rcases with_alive hp was (core.num.I32.saturating_sub hp 0#i32) body with ⟨l', out, hok, hout⟩
            rw [hok]
            refine ⟨l', match out with | .Died => 1 | .Nothing => 0, by simp [bind_ok], fun h => nomatch h, fun _ _ => ?_⟩
            rcases hout with ⟨rfl, hd⟩ | ⟨rfl, p, hp'⟩
            · exact Or.inr ⟨rfl, hd⟩
            · exact Or.inl ⟨rfl, p, hp'⟩
          · simp only [bind_ok]
            rcases with_alive hp was (core.num.I32.saturating_sub hp amount) body with ⟨l', out, hok, hout⟩
            rw [hok]
            refine ⟨l', match out with | .Died => 1 | .Nothing => 0, by simp [bind_ok], fun h => nomatch h, fun _ _ => ?_⟩
            rcases hout with ⟨rfl, hd⟩ | ⟨rfl, p, hp'⟩
            · exact Or.inr ⟨rfl, hd⟩
            · exact Or.inl ⟨rfl, p, hp'⟩
  | drained amount =>
      cases l with | mk hp st =>
      cases st with
      | Died =>
          refine ⟨{ hit_points := hp, state := .Died }, 0, ?_, fun _ => ⟨rfl, rfl⟩, fun _ h => nomatch h⟩
          simp [execStep, Life.drained, Life.is_dead, bind_ok]
      | At was =>
          simp only [execStep, Life.drained, Life.is_dead, lift, bind_ok]
          split_ifs <;>
            exact ⟨{ hit_points := _, state := .At was }, 0, by simp [bind_ok], fun h => nomatch h, fun _ _ => Or.inl ⟨rfl, was, rfl⟩⟩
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
              exact ⟨{ hit_points := hp, state := .Died }, 0, rfl, fun _ => ⟨rfl, rfl⟩, fun _ h => nomatch h⟩
      | At was =>
          simp only [execStep, Life.healed, lift, bind_ok]
          split_ifs <;>
          · simp only [bind_ok]
            rcases restored_total hp _ _ with ⟨after, hafter⟩
            rw [hafter]
            simp only [bind_ok]
            split_ifs <;>
            · simp only [bind_ok, adjusted_alive]
              exact ⟨{ hit_points := _, state := .At _ }, 0, rfl, fun h => nomatch h, fun _ _ => Or.inl ⟨rfl, _, rfl⟩⟩
  | adjusted new_hp body =>
      cases l with | mk hp st =>
      cases st with
      | Died =>
          exact ⟨{ hit_points := hp, state := .Died }, 0, by simp [execStep, adjusted_dead, bind_ok], fun _ => ⟨rfl, rfl⟩, fun _ h => nomatch h⟩
      | At was =>
          exact ⟨{ hit_points := new_hp, state := .At _ }, 0, by simp [execStep, adjusted_alive, bind_ok], fun h => nomatch h, fun _ _ => Or.inl ⟨rfl, _, rfl⟩⟩
  | ended =>
      cases l with | mk hp st =>
      cases st with
      | Died =>
          exact ⟨{ hit_points := hp, state := .Died }, 0, by simp [execStep, Life.ended, Life.is_dead, bind_ok], fun _ => ⟨rfl, rfl⟩, fun _ h => nomatch h⟩
      | At was =>
          exact ⟨{ hit_points := hp, state := .Died }, 1, by simp [execStep, Life.ended, Life.is_dead, bind_ok], fun h => nomatch h, fun _ _ => Or.inr ⟨rfl, rfl⟩⟩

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
