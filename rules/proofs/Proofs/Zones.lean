import Claims.Zones
open Aeneas Aeneas.Std Result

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
          · rw [(after_reset_spec rules).2 hm0]; rfl
          · constructor <;> (intro h; cases h)
          · constructor
            · intro h; cases h
            · rintro ⟨_, hne⟩; exact absurd hm2 hne
          · intro next h; cases h; exact (after_reset_spec rules).2 hm0
      · refine ⟨.Later, by simp [hm2], ?_, ?_, ?_⟩
        · constructor
          · intro h; cases h
          · rintro ⟨h, _⟩; cases h
        · exact ⟨fun _ => ⟨rfl, hm2⟩, fun _ => rfl⟩
        · intro _ h; cases h
  | true =>
      simp only [ite_true]
      cases hc : rules.can_be_swept with
      | false =>
          simp only [Bool.false_eq_true, ite_false]
          by_cases hm0 : rules.mode = 0#i32
          · refine ⟨.Reset .Never, ?_, ?_, ?_, ?_⟩
            · rw [(after_reset_spec rules).1 hm0]; rfl
            · constructor <;> (intro h; rcases h with ⟨_, hc', _⟩ <;> cases hc')
            · constructor <;> (intro h; rcases h with ⟨h, _⟩ <;> cases h)
            · intro next h; cases h; exact (after_reset_spec rules).1 hm0
          · refine ⟨.Reset (.Grows 0#i32), ?_, ?_, ?_, ?_⟩
            · rw [(after_reset_spec rules).2 hm0]; rfl
            · constructor <;> (intro h; rcases h with ⟨_, hc', _⟩ <;> cases hc')
            · constructor <;> (intro h; rcases h with ⟨h, _⟩ <;> cases h)
            · intro next h; cases h; exact (after_reset_spec rules).2 hm0
      | true =>
          simp only [ite_true]
          cases asleep with
          | true =>
              simp only [ite_true]
              by_cases hm0 : rules.mode = 0#i32
              · refine ⟨.Reset .Never, ?_, ?_, ?_, ?_⟩
                · rw [(after_reset_spec rules).1 hm0]; rfl
                · constructor
                  · intro h; cases h
                  · rintro ⟨_, _, ha, _⟩; cases ha
                · constructor
                  · intro h; cases h
                  · rintro ⟨he, _⟩; cases he
                · intro next h; cases h; exact (after_reset_spec rules).1 hm0
              · refine ⟨.Reset (.Grows 0#i32), ?_, ?_, ?_, ?_⟩
                · rw [(after_reset_spec rules).2 hm0]; rfl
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
                  · exact ⟨fun _ => ⟨rfl, rfl, rfl, rfl⟩, fun _ => rfl⟩
                  · constructor
                    · intro h; cases h
                    · rintro ⟨he, _⟩; cases he
                  · intro _ h; cases h
              | false =>
                  simp only [Bool.false_eq_true, ite_false]
                  by_cases hm0 : rules.mode = 0#i32
                  · refine ⟨.Reset .Never, ?_, ?_, ?_, ?_⟩
                    · rw [(after_reset_spec rules).1 hm0]; rfl
                    · constructor
                      · intro h; cases h
                      · rintro ⟨_, _, _, hv⟩; cases hv
                    · constructor
                      · intro h; cases h
                      · rintro ⟨he, _⟩; cases he
                    · intro next h; cases h; exact (after_reset_spec rules).1 hm0
                  · refine ⟨.Reset (.Grows 0#i32), ?_, ?_, ?_, ?_⟩
                    · rw [(after_reset_spec rules).2 hm0]; rfl
                    · constructor
                      · intro h; cases h
                      · rintro ⟨_, _, _, hv⟩; cases hv
                    · constructor
                      · intro h; cases h
                      · rintro ⟨he, _⟩; cases he
                    · intro next h; cases h; exact (after_reset_spec rules).2 hm0

private theorem saturating_add_one_nonneg (a : Std.I32) (h : 0 ≤ a.val) :
    0 ≤ (core.num.I32.saturating_add a 1#i32).val := by
  have := core.num.I32.saturating_add_eq a 1#i32
  simp [Std.I32.max, Std.I32.min] at *
  omega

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
          have hne_b : (rules.mode != 0#i32) = true := by simpa using hne0
          unfold stepTurn State.after_an_hour
          simp only [hne_b, ite_true]
          by_cases hgt : age > rules.lifespan
          · simp only [hgt, ite_true, bind_ok]
            refine ⟨.Waits, timers + 1, by_hand, rfl, ?_⟩
            refine ⟨fun hm0 => absurd hm0 hne0, fun hbh => ?_, Nat.succ_pos _, hne0⟩
            have := hnobh hbh
            omega
          · simp only [hgt, ite_false, lift, bind_ok]
            refine ⟨.Grows (core.num.I32.saturating_add age 1#i32), timers, by_hand, rfl, ?_⟩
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
            have := hnobh hbh
            cases state <;> simp at this <;> omega
        | Sweep =>
            have hc := (hsweep.mp rfl).2.1
            refine ⟨.Sleeps, timers - 1, by_hand, rfl, ?_⟩
            refine ⟨fun hm0 => absurd hm0 hne0, fun hbh => ?_, hc⟩
            have := hnobh hbh
            cases state <;> simp at this <;> omega
        | Later =>
            exact ⟨state, timers, by_hand, rfl, hzero, hnobh, hst⟩
  | sweeps asleep empty has_void =>
      unfold stepTurn
      rcases when_due_spec rules asleep empty has_void with ⟨due, hdue, hsweep, _, _⟩
      rw [hdue]
      simp only [bind_ok]
      cases due with
      | Sweep =>
          have hc := (hsweep.mp rfl).2.1
          exact ⟨.Sleeps, timers, true, rfl, hzero, fun h => by cases h, hc⟩
      | Reset _ =>
          exact ⟨state, timers, by_hand, rfl, hzero, hnobh, hst⟩
      | Later =>
          exact ⟨state, timers, by_hand, rfl, hzero, hnobh, hst⟩
  | by_hand =>
      unfold stepTurn
      by_cases hm0 : rules.mode = 0#i32
      · rw [(after_reset_spec rules).1 hm0]
        simp only [bind_ok]
        exact ⟨.Never, timers, true, rfl, hzero, fun h => by cases h, hm0⟩
      · rw [(after_reset_spec rules).2 hm0]
        simp only [bind_ok]
        exact ⟨.Grows 0#i32, timers, true, rfl, hzero, fun h => by cases h, by decide, hm0⟩
  | wakes =>
      unfold stepTurn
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

private theorem item_wanted_spec (limit count : Std.I32) (first always_by_count : Bool)
    (level roll : Std.I32) :
    ∃ wanted,
      item_wanted limit count first always_by_count level roll = ok wanted ∧
      (wanted = true →
        count.val ≤ limit.val ∨
        (limit = (-1)#i32 ∨ limit = (-2)#i32) ∨
        (first = true ∧ (limit = 0#i32 ∨ limit = 1#i32))) := by
  unfold item_wanted
  simp only [is_unique_spec, is_any_number_spec, bind_ok]
  cases first <;> cases always_by_count <;>
    split_ifs <;>
    refine ⟨_, rfl, ?_⟩ <;>
    intro h
  all_goals
    first
    | cases h
    | (left; have : count.val < limit.val := of_decide_eq_true h; omega)
    | (left; exact of_decide_eq_true h)
    | (right; left; exact of_decide_eq_true (by assumption))
    | (right; right; exact ⟨rfl, of_decide_eq_true (by assumption)⟩)

theorem zone_invariants : ZoneInvariants := by
  refine ⟨?_, ?_, ?_, ?_, ?_, item_wanted_spec⟩
  · intro rules turns
    rcases first_spec rules with ⟨s0, h0, hacc0⟩
    rcases runTurns_preserves rules s0 0 false hacc0 turns with ⟨s', n', b', hrun, hacc⟩
    exact ⟨s0, s', n', b', h0, hrun, hacc⟩
  · intro s
    cases s <;> rfl
  · intro rules asleep empty has_void
    rcases when_due_spec rules asleep empty has_void with ⟨due, hdue, hsweep, hlater, _⟩
    exact ⟨due, hdue, hsweep, hlater⟩
  · intro limit count
    rfl
  · intro limit
    exact ⟨is_unique_spec limit, is_any_number_spec limit⟩

end rules.zones
