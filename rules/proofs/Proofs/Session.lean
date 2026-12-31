import Claims.Session
open Aeneas Aeneas.Std Result WP

namespace rules.session

private theorem is_hash_byte_spec (byte : Std.U8) :
    is_hash_byte byte ⦃ r => r = true ↔ isHashByte byte ⦄ := by
  unfold is_hash_byte isHashByte
  split_ifs <;>
  · by_cases h122 : byte ≤ 122#u8 <;>
    · simp only [spec_ok]
      try simp only [h122, decide_true, decide_false]
      constructor
      · intro h
        first
        | (cases h; done)
        | (left; constructor <;> scalar_tac)
        | (right; left; constructor <;> scalar_tac)
        | (right; right; constructor <;> scalar_tac)
      · rintro (⟨_, _⟩ | ⟨_, _⟩ | ⟨_, _⟩) <;> first | trivial | rfl | scalar_tac

private theorem is_hash_spec (bytes : Slice Std.U8) :
    is_hash bytes ⦃ r => r = true ↔ isHash bytes ⦄ := by
  unfold is_hash is_hash_loop
  apply loop.spec_decr_nat (measure := fun at_ => bytes.val.length - at_.val)
    (inv := fun at_ => at_.val ≤ bytes.val.length ∧
      ∀ i (hi : i < bytes.val.length), i < at_.val → isHashByte bytes.val[i])
  · rintro at_ ⟨hle, hinv⟩
    unfold is_hash_loop.body
    by_cases h : at_ < Slice.len bytes
    · simp only [h, ite_true]
      have hlt : at_.val < bytes.val.length := by scalar_tac
      step as ⟨b, hb⟩
      apply spec_bind (is_hash_byte_spec b)
      intro okb hokb
      cases okb with
      | false =>
          simp only [Bool.false_eq_true, ite_false, spec_ok]
          constructor
          · intro hc; cases hc
          · intro hhash
            have hbi : isHashByte b := by rw [hb]; exact hhash.2 at_.val hlt
            exact Bool.false_ne_true (hokb.mpr hbi)
      | true =>
          simp only [ite_true]
          step as ⟨at1, hat1⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          intro i hi hilt
          by_cases hlt' : i < at_.val
          · exact hinv i hi hlt'
          · have heq : i = at_.val := by scalar_tac
            subst heq
            rw [← hb]
            exact hokb.mp rfl
    · simp only [h, ite_false, spec_ok]
      have heq : at_.val = bytes.val.length := by scalar_tac
      by_cases hge : Slice.len bytes ≥ COUNTED
      · simp only [hge, decide_true]
        constructor
        · intro _
          exact ⟨by unfold COUNTED at hge; scalar_tac, fun i hi => hinv i hi (by omega)⟩
        · intro _; trivial
      · simp only [hge, decide_false]
        constructor
        · intro hc; cases hc
        · intro hhash
          exfalso
          apply hge
          unfold COUNTED
          have := hhash.1
          scalar_tac
  · refine ⟨Nat.zero_le _, fun _ _ hi => by scalar_tac⟩

private theorem same_password_spec (kept made : Slice Std.U8) :
    same_password kept made ⦃ r =>
      r = true ↔
        isHash kept ∧ isHash made ∧
        ∀ i (h1 : i < kept.val.length) (h2 : i < made.val.length),
          i < 10 → kept.val[i] = made.val[i] ⦄ := by
  unfold same_password
  apply spec_bind (is_hash_spec kept)
  intro b1 hb1
  cases b1 with
  | false =>
      simp only [Bool.false_eq_true, ite_false, spec_ok]
      constructor
      · intro hc; cases hc
      · rintro ⟨hk, _, _⟩
        exact Bool.false_ne_true (hb1.mpr hk)
  | true =>
      simp only [ite_true]
      apply spec_bind (is_hash_spec made)
      intro b2 hb2
      cases b2 with
      | false =>
          simp only [Bool.false_eq_true, ite_false, spec_ok]
          constructor
          · intro hc; cases hc
          · rintro ⟨_, hm, _⟩
            exact Bool.false_ne_true (hb2.mpr hm)
      | true =>
          simp only [ite_true]
          have hk : isHash kept := hb1.mp rfl
          have hm : isHash made := hb2.mp rfl
          unfold same_password_loop
          apply loop.spec_decr_nat (measure := fun at_ => 10 - at_.val)
            (inv := fun at_ => at_.val ≤ 10 ∧
              ∀ i (h1 : i < kept.val.length) (h2 : i < made.val.length),
                i < at_.val → kept.val[i] = made.val[i])
          · rintro at_ ⟨hle, hinv⟩
            unfold same_password_loop.body
            by_cases h : at_ < COUNTED
            · simp only [h, ite_true]
              have hat10 : at_.val < 10 := by unfold COUNTED at h; scalar_tac
              have h1 : at_.val < kept.val.length := by have := hk.1; omega
              have h2 : at_.val < made.val.length := by have := hm.1; omega
              step as ⟨x, hx⟩
              step as ⟨y, hy⟩
              by_cases hne : x ≠ y
              · have hbn : (x != y) = true := by simpa using hne
                simp only [hbn, ite_true, spec_ok]
                constructor
                · intro hc; cases hc
                · rintro ⟨_, _, hall⟩
                  exact absurd (by rw [hx, hy]; exact hall at_.val h1 h2 hat10) hne
              · have heq_xy : x = y := Classical.byContradiction hne
                have hbn : (x != y) = false := by simp [heq_xy]
                simp only [hbn, Bool.false_eq_true, ite_false]
                step as ⟨at1, hat1⟩
                refine ⟨by scalar_tac, ?_, by scalar_tac⟩
                intro i hi1 hi2 hilt
                by_cases hlt' : i < at_.val
                · exact hinv i hi1 hi2 hlt'
                · have heq : i = at_.val := by scalar_tac
                  subst heq
                  rw [← hx, ← hy]
                  exact heq_xy
            · simp only [h, ite_false, spec_ok]
              have hat10 : at_.val = 10 := by unfold COUNTED at h; scalar_tac
              constructor
              · intro _
                exact ⟨hk, hm, fun i h1 h2 hi => hinv i h1 h2 (by omega)⟩
              · intro _; trivial
          · refine ⟨by decide, fun _ _ _ hi => by scalar_tac⟩

private theorem name_is_enough_spec (passwords has_password in_use : Bool) :
    name_is_enough passwords has_password in_use =
      ok (!passwords && (has_password || !in_use)) := by
  cases passwords <;> cases has_password <;> cases in_use <;> simp [name_is_enough]

private theorem one_more_wrong_spec (before : Std.U8) :
    one_more_wrong before ⦃ r =>
      match r with
      | none => 2 ≤ before.val
      | some n => before.val < 2 ∧ n.val = before.val + 1 ⦄ := by
  unfold one_more_wrong TRIES
  step as ⟨lim, hlim⟩
  by_cases hge : before ≥ lim
  · simp only [hge, ite_true, spec_ok]
    scalar_tac
  · simp only [hge, ite_false]
    step as ⟨n, hn⟩
    exact ⟨by scalar_tac, by scalar_tac⟩

private theorem how_many_end_spec (plays : Slice Bool) :
    how_many_end plays ⦃ ends =>
      ends.val ≤ plays.val.length ∧
      (∀ i (hi : i < plays.val.length), i + 1 < ends.val → plays.val[i] = false) ∧
      (ends.val < plays.val.length →
        0 < ends.val ∧ ∀ (hp : ends.val - 1 < plays.val.length), plays.val[ends.val - 1] = true) ⦄ := by
  unfold how_many_end how_many_end_loop
  apply loop.spec_decr_nat (measure := fun at_ => plays.val.length - at_.val)
    (inv := fun at_ => at_.val ≤ plays.val.length ∧
      ∀ i (hi : i < plays.val.length), i < at_.val → plays.val[i] = false)
  · rintro at_ ⟨hle, hinv⟩
    unfold how_many_end_loop.body
    by_cases h : at_ < Slice.len plays
    · simp only [h, ite_true]
      have hlt : at_.val < plays.val.length := by scalar_tac
      step as ⟨b, hb⟩
      cases b with
      | true =>
          simp only [ite_true]
          step as ⟨i1, hi1⟩
          refine ⟨by scalar_tac, ?_, ?_⟩
          · intro i hi hilt
            exact hinv i hi (by scalar_tac)
          · intro _
            refine ⟨by scalar_tac, fun hp => ?_⟩
            have heq : i1.val - 1 = at_.val := by scalar_tac
            simp only [heq, ← hb]
      | false =>
          simp only [Bool.false_eq_true, ite_false]
          step as ⟨at1, hat1⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          intro i hi hilt
          by_cases hlt' : i < at_.val
          · exact hinv i hi hlt'
          · have heq : i = at_.val := by scalar_tac
            subst heq
            exact hb.symm
    · simp only [h, ite_false, spec_ok]
      have heq : at_.val = plays.val.length := by scalar_tac
      refine ⟨by scalar_tac, ?_, ?_⟩
      · intro i hi _
        exact hinv i hi (by omega)
      · intro hlt
        exfalso
        scalar_tac
  · refine ⟨Nat.zero_le _, fun _ _ hi => by scalar_tac⟩

private theorem may_load_spec (in_world at_menu : Bool) :
    may_load in_world at_menu =
      ok (if in_world then .Err .IsInTheWorld
          else if at_menu then .Err .IsAtTheMenu
          else .Ok ()) := by
  cases in_world <;> cases at_menu <;> simp [may_load]

private theorem may_rename_spec (same in_use adrift : Bool) :
    may_rename same in_use adrift = ok (same || (!in_use && !adrift)) := by
  cases same <;> cases in_use <;> cases adrift <;> simp [may_rename]

theorem session_invariants : SessionInvariants :=
  ⟨is_hash_byte_spec, is_hash_spec, same_password_spec, name_is_enough_spec,
   one_more_wrong_spec, how_many_end_spec, may_load_spec, may_rename_spec⟩

end rules.session
