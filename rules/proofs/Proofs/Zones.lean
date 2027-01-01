import Claims.Zones
open Aeneas Aeneas.Std Result WP

namespace rules.zones

private theorem after_reset_spec (rules : Rules) :
    (rules.mode = 0#i32 → State.after_reset rules = ok .Never) ∧
    (rules.mode ≠ 0#i32 → State.after_reset rules = ok (.Grows 0#i32)) := by
  unfold State.after_reset
  by_cases h : rules.mode = 0#i32
  · simp [h]
  · simp [h]

private theorem first_spec (rules : Rules) :
    ∃ s0, State.first rules = ok s0 ∧ Accounted rules s0 0 false := by
  unfold State.first
  cases hc : rules.can_be_swept with
  | true =>
      refine ⟨.Sleeps, by simp, ?_⟩
      exact ⟨fun _ => rfl, fun _ => rfl, hc⟩
  | false =>
      simp only [Bool.false_eq_true, ite_false]
      by_cases hm : rules.mode = 0#i32
      · refine ⟨.Never, (after_reset_spec rules).1 hm, ?_⟩
        exact ⟨fun _ => rfl, fun _ => rfl, hm⟩
      · refine ⟨.Grows 0#i32, (after_reset_spec rules).2 hm, ?_⟩
        exact ⟨fun _ => rfl, fun _ => rfl, by decide, hm⟩

private theorem when_due_spec (rules : Rules) (asleep empty has_void : Bool) :
    ∃ due,
      State.when_due rules asleep empty has_void = ok due ∧
      (due = .Sweep ↔ empty = true ∧ rules.can_be_swept = true ∧ asleep = false ∧ has_void = true) ∧
      (due = .Later ↔ empty = false ∧ rules.mode ≠ 2#i32) ∧
      (∀ next, due = .Reset next → State.after_reset rules = ok next) := by
  unfold State.when_due
  cases empty with
  | false =>
      simp only [Bool.false_eq_true, ite_false]
      by_cases hm2 : rules.mode = 2#i32
      · simp only [hm2, ite_true]
        by_cases hm0 : rules.mode = 0#i32
        · rw [hm2] at hm0; cases hm0
        · refine ⟨.Reset (.Grows 0#i32), ?_, ?_, ?_, ?_⟩
          · rw [(after_reset_spec rules).2 hm0]; simp only [bind_ok]
          · constructor
            · intro h; cases h
            · rintro ⟨h, _⟩; cases h
          · constructor
            · intro h; cases h
            · rintro ⟨_, hne⟩; exact absurd rfl hne
          · intro next h; cases h; exact (after_reset_spec rules).2 hm0
      · refine ⟨.Later, by simp [hm2], ?_, ?_, ?_⟩
        · constructor
          · intro h; cases h
          · rintro ⟨h, _⟩; cases h
        · exact ⟨fun _ => ⟨trivial, hm2⟩, fun _ => rfl⟩
        · intro _ h; cases h
  | true =>
      simp only [ite_true]
      cases hc : rules.can_be_swept with
      | false =>
          simp only [Bool.false_eq_true, ite_false]
          by_cases hm0 : rules.mode = 0#i32
          · refine ⟨.Reset .Never, ?_, ?_, ?_, ?_⟩
            · rw [(after_reset_spec rules).1 hm0]; simp only [bind_ok]
            · constructor
              · intro h; cases h
              · rintro ⟨_, hc', _⟩; cases hc'
            · constructor
              · intro h; cases h
              · rintro ⟨h, _⟩; cases h
            · intro next h; cases h; exact (after_reset_spec rules).1 hm0
          · refine ⟨.Reset (.Grows 0#i32), ?_, ?_, ?_, ?_⟩
            · rw [(after_reset_spec rules).2 hm0]; simp only [bind_ok]
            · constructor
              · intro h; cases h
              · rintro ⟨_, hc', _⟩; cases hc'
            · constructor
              · intro h; cases h
              · rintro ⟨h, _⟩; cases h
            · intro next h; cases h; exact (after_reset_spec rules).2 hm0
      | true =>
          simp only [ite_true]
          cases asleep with
          | true =>
              simp only [ite_true]
              by_cases hm0 : rules.mode = 0#i32
              · refine ⟨.Reset .Never, ?_, ?_, ?_, ?_⟩
                · rw [(after_reset_spec rules).1 hm0]; simp only [bind_ok]
                · constructor
                  · intro h; cases h
                  · rintro ⟨_, _, ha, _⟩; cases ha
                · constructor
                  · intro h; cases h
                  · rintro ⟨he, _⟩; cases he
                · intro next h; cases h; exact (after_reset_spec rules).1 hm0
              · refine ⟨.Reset (.Grows 0#i32), ?_, ?_, ?_, ?_⟩
                · rw [(after_reset_spec rules).2 hm0]; simp only [bind_ok]
                · constructor
                  · intro h; cases h
                  · rintro ⟨_, _, ha, _⟩; cases ha
                · constructor
                  · intro h; cases h
                  · rintro ⟨he, _⟩; cases he
                · intro next h; cases h; exact (after_reset_spec rules).2 hm0
          | false =>
              simp only [Bool.false_eq_true, ite_false]
              cases has_void with
              | true =>
                  refine ⟨.Sweep, by simp, ?_, ?_, ?_⟩
                  · exact ⟨fun _ => ⟨trivial, trivial, trivial, rfl⟩, fun _ => rfl⟩
                  · constructor
                    · intro h; cases h
                    · rintro ⟨he, _⟩; cases he
                  · intro _ h; cases h
              | false =>
                  simp only [Bool.false_eq_true, ite_false]
                  by_cases hm0 : rules.mode = 0#i32
                  · refine ⟨.Reset .Never, ?_, ?_, ?_, ?_⟩
                    · rw [(after_reset_spec rules).1 hm0]; simp only [bind_ok]
                    · constructor
                      · intro h; cases h
                      · rintro ⟨_, _, _, hv⟩; cases hv
                    · constructor
                      · intro h; cases h
                      · rintro ⟨he, _⟩; cases he
                    · intro next h; cases h; exact (after_reset_spec rules).1 hm0
                  · refine ⟨.Reset (.Grows 0#i32), ?_, ?_, ?_, ?_⟩
                    · rw [(after_reset_spec rules).2 hm0]; simp only [bind_ok]
                    · constructor
                      · intro h; cases h
                      · rintro ⟨_, _, _, hv⟩; cases hv
                    · constructor
                      · intro h; cases h
                      · rintro ⟨he, _⟩; cases he
                    · intro next h; cases h; exact (after_reset_spec rules).2 hm0

private theorem saturating_add_one_nonneg (a : Std.I32) (h : 0 ≤ a.val) :
    0 ≤ (core.num.I32.saturating_add a 1#i32).val := by
  simp only [core.num.I32.saturating_add, IScalar.saturating_add, IScalar.val,
    BitVec.toInt_ofInt]
  have h1 : (1#i32).bv.toInt = 1 := by decide
  have ha : 0 ≤ a.bv.toInt := h
  have hmin : IScalar.min IScalarTy.I32 = -2 ^ 31 := by scalar_tac
  have hmax : IScalar.max IScalarTy.I32 = 2 ^ 31 - 1 := by scalar_tac
  have hx : 0 ≤ max (IScalar.min IScalarTy.I32)
      (min (IScalar.max IScalarTy.I32) (a.bv.toInt + (1#i32).bv.toInt)) ∧
    max (IScalar.min IScalarTy.I32)
      (min (IScalar.max IScalarTy.I32) (a.bv.toInt + (1#i32).bv.toInt)) ≤ 2 ^ 31 - 1 := by
    rw [hmin, hmax, h1]
    omega
  generalize max (IScalar.min IScalarTy.I32)
      (min (IScalar.max IScalarTy.I32) (a.bv.toInt + (1#i32).bv.toInt)) = x at hx ⊢
  have hmod : (2 ^ IScalarTy.I32.numBits : Nat) = 2 ^ 32 := rfl
  rw [hmod, Int.bmod_def]
  split <;> omega

private theorem stepTurn_preserves (rules : Rules) (state : State) (timers : Nat) (by_hand : Bool)
    (hacc : Accounted rules state timers by_hand) (t : Turn) :
    ∃ s' n' b', stepTurn rules state timers by_hand t = ok (s', n', b') ∧
      Accounted rules s' n' b' := by
  rcases hacc with ⟨hzero, hnobh, hst⟩
  cases t with
  | hour =>
      cases state with
      | Grows age =>
          rcases hst with ⟨hage, hne0⟩
          have hne_b : (rules.mode != 0#i32) = true := bne_iff_ne.mpr hne0
          unfold stepTurn State.after_an_hour
          simp only [hne_b, ite_true]
          by_cases hgt : age > rules.lifespan
          · simp only [hgt, ite_true, bind_ok]
            refine ⟨.Waits, timers + 1, by_hand, rfl, ?_⟩
            refine ⟨fun hm0 => absurd hm0 hne0, fun hbh => ?_, Nat.succ_pos _, hne0⟩
            have h0 := hnobh hbh
            dsimp only at h0 ⊢
            omega
          · simp only [hgt, ite_false, lift, bind_ok]
            refine ⟨.Grows (core.num.I32.saturating_add age 1#i32), timers, by_hand, by simp, ?_⟩
            refine ⟨hzero, hnobh, saturating_add_one_nonneg age hage, hne0⟩
      | Waits =>
          refine ⟨.Waits, timers, by_hand, by simp [stepTurn, State.after_an_hour, bind_ok],
            hzero, hnobh, hst⟩
      | Sleeps =>
          refine ⟨.Sleeps, timers, by_hand, by simp [stepTurn, State.after_an_hour, bind_ok],
            hzero, hnobh, hst⟩
      | Never =>
          refine ⟨.Never, timers, by_hand, by simp [stepTurn, State.after_an_hour, bind_ok],
            hzero, hnobh, hst⟩
  | fires asleep empty has_void =>
      unfold stepTurn
      dsimp only
      by_cases ht0 : timers = 0
      · subst ht0
        exact ⟨state, 0, by_hand, by simp, hzero, hnobh, hst⟩
      · simp only [ht0, ite_false]
        have hne0 : rules.mode ≠ 0#i32 := fun hm0 => ht0 (hzero hm0)
        rcases when_due_spec rules asleep empty has_void with ⟨due, hdue, hsweep, _, hreset⟩
        rw [hdue]
        simp only [bind_ok]
        cases due with
        | Reset next =>
            have hnext := hreset next rfl
            rw [(after_reset_spec rules).2 hne0] at hnext
            cases Result.ok_injective hnext
            refine ⟨.Grows 0#i32, timers - 1, by_hand, rfl, ?_⟩
            refine ⟨fun hm0 => absurd hm0 hne0, fun hbh => ?_, by decide, hne0⟩
            have h0 := hnobh hbh
            cases state <;> dsimp only at h0 ⊢ <;> omega
        | Sweep =>
            have hc := (hsweep.mp rfl).2.1
            refine ⟨.Sleeps, timers - 1, by_hand, rfl, ?_⟩
            refine ⟨fun hm0 => absurd hm0 hne0, fun hbh => ?_, hc⟩
            have h0 := hnobh hbh
            cases state <;> dsimp only at h0 ⊢ <;> omega
        | Later =>
            exact ⟨state, timers, by_hand, rfl, hzero, hnobh, hst⟩
  | sweeps asleep empty has_void =>
      unfold stepTurn
      dsimp only
      rcases when_due_spec rules asleep empty has_void with ⟨due, hdue, hsweep, _, _⟩
      rw [hdue]
      simp only [bind_ok]
      cases due with
      | Sweep =>
          have hc := (hsweep.mp rfl).2.1
          exact ⟨.Sleeps, timers, true, rfl, hzero, (fun h => by cases h), hc⟩
      | Reset _ =>
          exact ⟨state, timers, by_hand, rfl, hzero, hnobh, hst⟩
      | Later =>
          exact ⟨state, timers, by_hand, rfl, hzero, hnobh, hst⟩
  | by_hand =>
      unfold stepTurn
      dsimp only
      by_cases hm0 : rules.mode = 0#i32
      · rw [(after_reset_spec rules).1 hm0]
        simp only [bind_ok]
        exact ⟨.Never, timers, true, rfl, hzero, (fun h => by cases h), hm0⟩
      · rw [(after_reset_spec rules).2 hm0]
        simp only [bind_ok]
        exact ⟨.Grows 0#i32, timers, true, rfl, hzero, (fun h => by cases h), by decide, hm0⟩
  | wakes =>
      unfold stepTurn
      dsimp only
      cases state with
      | Sleeps =>
          by_cases hm0 : rules.mode = 0#i32
          · rw [(after_reset_spec rules).1 hm0]
            simp only [bind_ok]
            exact ⟨.Never, timers, by_hand, rfl, hzero, hnobh, hm0⟩
          · rw [(after_reset_spec rules).2 hm0]
            simp only [bind_ok]
            exact ⟨.Grows 0#i32, timers, by_hand, rfl, hzero, hnobh, by decide, hm0⟩
      | Grows _ | Waits | Never =>
          exact ⟨_, timers, by_hand, rfl, hzero, hnobh, hst⟩

private theorem runTurns_preserves (rules : Rules) (state : State) (timers : Nat) (by_hand : Bool)
    (hacc : Accounted rules state timers by_hand) (turns : List Turn) :
    ∃ s' n' b', runTurns rules state timers by_hand turns = ok (s', n', b') ∧
      Accounted rules s' n' b' := by
  induction turns generalizing state timers by_hand with
  | nil => exact ⟨state, timers, by_hand, rfl, hacc⟩
  | cons t rest ih =>
      rcases stepTurn_preserves rules state timers by_hand hacc t with ⟨s1, n1, b1, h1, hacc1⟩
      rcases ih s1 n1 b1 hacc1 with ⟨s2, n2, b2, h2, hacc2⟩
      exact ⟨s2, n2, b2, by simp [runTurns, h1, h2], hacc2⟩

private theorem is_monster_wanted_spec (limit count : Std.I32) :
    is_monster_wanted limit count = ok (decide (count.val < limit.val)) := by
  unfold is_monster_wanted
  by_cases h : count < limit
  · have hv : count.val < limit.val := by scalar_tac
    simp [h, hv]
  · have hv : ¬ count.val < limit.val := by scalar_tac
    simp [h, hv]

private theorem is_unique_spec (limit : Std.I32) :
    is_unique limit = ok (decide (limit = 0#i32 ∨ limit = 1#i32)) := by
  unfold is_unique
  by_cases h0 : limit = 0#i32
  · simp [h0]
  · by_cases h1 : limit = 1#i32 <;> simp [h0, h1]

private theorem is_any_number_spec (limit : Std.I32) :
    is_any_number limit = ok (decide (limit = (-1)#i32 ∨ limit = (-2)#i32)) := by
  unfold is_any_number
  by_cases h1 : limit = (-1)#i32
  · simp [h1]
  · by_cases h2 : limit = (-2)#i32 <;> simp [h1, h2]

private theorem item_chance_branch (limit count roll chance : Std.I32) :
    ∃ wanted,
      (if roll < chance then ok (decide (count ≤ limit)) else ok false) = ok wanted ∧
      (wanted = true → count.val ≤ limit.val) := by
  by_cases hr : roll < chance
  · refine ⟨decide (count ≤ limit), by simp [hr], fun h => ?_⟩
    have hle : count ≤ limit := of_decide_eq_true h
    scalar_tac
  · exact ⟨false, by simp [hr], fun h => by cases h⟩

private theorem item_non_unique_spec (limit count : Std.I32) (always_by_count : Bool)
    (level roll : Std.I32) :
    ∃ wanted,
      (if always_by_count then ok (decide (count < limit))
       else do
         let b ← is_any_number limit
         if b then ok true
         else
           let chance ←
             if level < 100#i32 then ok 95#i32
             else if level < 120#i32 then ok 85#i32
             else ok 65#i32
           if roll < chance then ok (decide (count ≤ limit)) else ok false) = ok wanted ∧
      (wanted = true →
        count.val ≤ limit.val ∨ (limit = (-1)#i32 ∨ limit = (-2)#i32)) := by
  cases always_by_count with
  | true =>
      refine ⟨decide (count < limit), rfl, fun h => ?_⟩
      have hlt : count < limit := of_decide_eq_true h
      exact Or.inl (by scalar_tac)
  | false =>
      simp only [Bool.false_eq_true, ite_false, is_any_number_spec, bind_ok]
      by_cases hany : limit = (-1)#i32 ∨ limit = (-2)#i32
      · refine ⟨true, by simp [hany], fun _ => Or.inr hany⟩
      · simp only [hany, decide_false, Bool.false_eq_true, ite_false]
        by_cases hl1 : level < 100#i32
        · simp only [hl1, ite_true, bind_ok]
          rcases item_chance_branch limit count roll 95#i32 with ⟨w, hw, hle⟩
          exact ⟨w, hw, fun h => Or.inl (hle h)⟩
        · simp only [hl1, ite_false]
          by_cases hl2 : level < 120#i32
          · simp only [hl2, ite_true, bind_ok]
            rcases item_chance_branch limit count roll 85#i32 with ⟨w, hw, hle⟩
            exact ⟨w, hw, fun h => Or.inl (hle h)⟩
          · simp only [hl2, ite_false, bind_ok]
            rcases item_chance_branch limit count roll 65#i32 with ⟨w, hw, hle⟩
            exact ⟨w, hw, fun h => Or.inl (hle h)⟩

private theorem item_wanted_spec (limit count : Std.I32) (first always_by_count : Bool)
    (level roll : Std.I32) :
    ∃ wanted,
      item_wanted limit count first always_by_count level roll = ok wanted ∧
      (wanted = true →
        count.val ≤ limit.val ∨
        (limit = (-1)#i32 ∨ limit = (-2)#i32) ∨
        (first = true ∧ (limit = 0#i32 ∨ limit = 1#i32))) := by
  unfold item_wanted
  cases first with
  | true =>
      simp only [ite_true, is_unique_spec, bind_ok]
      by_cases hu : limit = 0#i32 ∨ limit = 1#i32
      · exact ⟨true, by simp [hu], fun _ => Or.inr (Or.inr ⟨trivial, hu⟩)⟩
      · simp only [hu, decide_false, Bool.false_eq_true, ite_false]
        rcases item_non_unique_spec limit count always_by_count level roll with ⟨w, hw, hp⟩
        refine ⟨w, hw, fun h => ?_⟩
        rcases hp h with h1 | h2
        · exact Or.inl h1
        · exact Or.inr (Or.inl h2)
  | false =>
      simp only [Bool.false_eq_true, ite_false]
      rcases item_non_unique_spec limit count always_by_count level roll with ⟨w, hw, hp⟩
      refine ⟨w, hw, fun h => ?_⟩
      rcases hp h with h1 | h2
      · exact Or.inl h1
      · exact Or.inr (Or.inl h2)

theorem zone_invariants : ZoneInvariants := by
  refine ⟨?_, ?_, ?_, is_monster_wanted_spec, ?_, item_wanted_spec⟩
  · intro rules turns
    rcases first_spec rules with ⟨s0, h0, hacc0⟩
    rcases runTurns_preserves rules s0 0 false hacc0 turns with ⟨s', n', b', hrun, hacc⟩
    exact ⟨s0, s', n', b', h0, hrun, hacc⟩
  · intro s
    cases s <;> rfl
  · intro rules asleep empty has_void
    rcases when_due_spec rules asleep empty has_void with ⟨due, hdue, hsweep, hlater, _⟩
    exact ⟨due, hdue, hsweep, hlater⟩
  · intro limit
    exact ⟨is_unique_spec limit, is_any_number_spec limit⟩

end rules.zones
