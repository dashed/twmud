import Claims.Merit
import Proofs.Table
open Aeneas Aeneas.Std Result WP

namespace rules.merit

private theorem better_trans {a b c : Merit} (h1 : better a b) (h2 : better b c) : better a c := by
  rcases h1 with hw1 | ⟨hw1, hl1⟩ <;> rcases h2 with hw2 | ⟨hw2, hl2⟩
  · exact Or.inl (Nat.lt_trans hw2 hw1)
  · rw [← hw2]; exact Or.inl hw1
  · rw [hw1]; exact Or.inl hw2
  · exact Or.inr ⟨hw1.trans hw2, Nat.lt_trans hl2 hl1⟩

private theorem better_irrefl (a : Merit) : ¬ better a a := by
  rintro (h | ⟨_, h⟩) <;> exact Nat.lt_irrefl _ h

private theorem better_total_or_eq (a b : Merit) : better a b ∨ a = b ∨ better b a := by
  rcases a with ⟨wa, la⟩
  rcases b with ⟨wb, lb⟩
  by_cases hw : wb.val < wa.val
  · exact Or.inl (Or.inl hw)
  · by_cases hw' : wa.val < wb.val
    · exact Or.inr (Or.inr (Or.inl hw'))
    · have hweq : wa = wb := UScalar.eq_of_val_eq (by omega)
      subst hweq
      by_cases hl : lb.val < la.val
      · exact Or.inl (Or.inr ⟨rfl, hl⟩)
      · by_cases hl' : la.val < lb.val
        · exact Or.inr (Or.inr (Or.inr ⟨rfl, hl'⟩))
        · have hleq : la = lb := UScalar.eq_of_val_eq (by omega)
          subst hleq
          exact Or.inr (Or.inl rfl)

private theorem merit_new_spec (worth : Std.I32) (level : Std.U8) :
    Merit.new worth level ⦃ r =>
      match r with
      | none => worth.val ≤ 0
      | some m => 0 < worth.val ∧ 1 ≤ m.worth.val ∧ m.worth.val ≤ 255 ∧ m.level = level ⦄ := by
  unfold Merit.new
  by_cases hle : worth ≤ 0#i32
  · simp only [hle, ite_true, spec_ok]
    scalar_tac
  · simp only [hle, ite_false]
    by_cases hge : worth ≥ 255#i32
    · simp only [hge, ite_true, spec_ok]
      refine ⟨by scalar_tac, by decide, by decide, rfl⟩
    · simp only [hge, ite_false, lift, bind_ok, spec_ok]
      have hcast : (IScalar.hcast .U8 worth).val = worth.val.toNat := by
        obtain ⟨y, hy, is⟩ :=
          rules.table.answer (IScalar.hcast_inBounds_spec .U8 worth ⟨by scalar_tac, by scalar_tac⟩)
        simp only [lift, ok.injEq] at hy
        subst hy
        omega
      refine ⟨by scalar_tac, ?_, ?_, rfl⟩
      · rw [hcast]; scalar_tac
      · rw [hcast]; scalar_tac

private theorem merit_accessors (m : Merit) :
    Merit.impl.worth m = ok m.worth ∧ Merit.impl.level m = ok m.level :=
  ⟨rfl, rfl⟩

private theorem is_better_spec (a b : Merit) :
    is_better a b ⦃ r => r = true ↔ better a b ⦄ := by
  unfold is_better better
  by_cases hw : a.worth > b.worth
  · simp only [hw, ite_true, spec_ok]
    exact ⟨fun _ => Or.inl (by scalar_tac), fun _ => rfl⟩
  · simp only [hw, ite_false]
    by_cases heq : a.worth = b.worth
    · simp only [heq, ite_true, spec_ok]
      by_cases hl : a.level > b.level
      · simp only [hl, decide_true]
        exact ⟨fun _ => Or.inr ⟨rfl, by scalar_tac⟩, fun _ => rfl⟩
      · simp only [hl, decide_false]
        constructor
        · intro hc; cases hc
        · rintro (h | ⟨_, h⟩) <;> scalar_tac
    · simp only [heq, ite_false, spec_ok]
      constructor
      · intro hc; cases hc
      · rintro (h | ⟨h, _⟩)
        · scalar_tac
        · exact heq h

private theorem same_merit_spec (a b : Merit) :
    same_merit a b ⦃ r => r = true ↔ a = b ⦄ := by
  rcases a with ⟨wa, la⟩
  rcases b with ⟨wb, lb⟩
  unfold same_merit
  by_cases hw : wa = wb
  · subst hw
    simp only [ite_true, spec_ok]
    by_cases hl : la = lb
    · subst hl
      simp only [decide_true, true_iff]
    · simp only [hl, decide_false, Bool.false_eq_true, false_iff]
      intro h; cases h; exact hl rfl
  · simp only [hw, ite_false, spec_ok, Bool.false_eq_true, false_iff]
    intro h; cases h; exact hw rfl

private theorem best_of_spec (merits : Slice Merit) :
    best_of merits ⦃ r =>
      match r with
      | none => merits.val = []
      | some top => top ∈ merits.val ∧ ∀ m ∈ merits.val, ¬ better m top ⦄ := by
  unfold best_of
  step as ⟨b, hb⟩
  cases b with
  | true =>
      simp only [ite_true, spec_ok]
      exact hb.mp rfl
  | false =>
      simp only [Bool.false_eq_true, ite_false]
      have hne : merits.val ≠ [] := fun h => Bool.false_ne_true (hb.mpr h)
      have hpos : 0 < merits.val.length := List.length_pos_of_ne_nil hne
      step as ⟨top0, htop0⟩
      unfold best_of_loop
      apply spec_bind
        (show best_of_loop merits top0 1#usize
          ⦃ top => top ∈ merits.val ∧ ∀ m ∈ merits.val, ¬ better m top ⦄ by
          unfold best_of_loop
          apply loop.spec_decr_nat (measure := fun (_, i) => merits.val.length - i.val)
            (inv := fun (top, i) => 1 ≤ i.val ∧ i.val ≤ merits.val.length ∧ top ∈ merits.val ∧
              ∀ j (hj : j < merits.val.length), j < i.val → ¬ better merits.val[j] top)
          · rintro ⟨top, i⟩ ⟨h1, hle, hmem, hmax⟩
            unfold best_of_loop.body
            by_cases hlt : i < Slice.len merits
            · simp only [hlt, ite_true]
              have hilt : i.val < merits.val.length := by scalar_tac
              step as ⟨m, hm⟩
              apply spec_bind (is_better_spec m top)
              intro okb hokb
              cases okb with
              | true =>
                  simp only [ite_true, bind_ok]
                  step as ⟨i2, hi2⟩
                  have hbm : better m top := hokb.mp rfl
                  refine ⟨by scalar_tac, by scalar_tac, ?_, ?_, by scalar_tac⟩
                  · rw [hm]; exact List.getElem_mem hilt
                  · intro j hj jlt hbj
                    by_cases jlt' : j < i.val
                    · exact hmax j hj jlt' (better_trans hbj hbm)
                    · have jeq : j = i.val := by scalar_tac
                      subst jeq
                      rw [← hm] at hbj
                      exact better_irrefl m hbj
              | false =>
                  simp only [Bool.false_eq_true, ite_false, bind_ok]
                  step as ⟨i2, hi2⟩
                  have hnbm : ¬ better m top := fun h => Bool.false_ne_true (hokb.mpr h)
                  refine ⟨by scalar_tac, by scalar_tac, hmem, ?_, by scalar_tac⟩
                  intro j hj jlt
                  by_cases jlt' : j < i.val
                  · exact hmax j hj jlt'
                  · have jeq : j = i.val := by scalar_tac
                    subst jeq
                    rw [← hm]
                    exact hnbm
            · simp only [hlt, ite_false, spec_ok]
              have hieq : i.val = merits.val.length := by scalar_tac
              refine ⟨hmem, fun m hm => ?_⟩
              rcases List.mem_iff_getElem.mp hm with ⟨j, hj, rfl⟩
              exact hmax j hj (by omega)
          · refine ⟨by decide, by scalar_tac, ?_, ?_⟩
            · rw [htop0]; exact List.getElem_mem hpos
            · intro j hj jlt
              have hj0 : j = 0 := by scalar_tac
              subst hj0
              rw [← htop0]
              exact better_irrefl top0)
      intro top htop
      simp only [spec_ok]
      exact htop

private theorem filter_count_pos {α : Type} [DecidableEq α] {l : List α} {x : α} (hx : x ∈ l) :
    0 < (l.filter (fun m => decide (m = x))).length := by
  have : x ∈ l.filter (fun m => decide (m = x)) := List.mem_filter.mpr ⟨hx, by simp⟩
  exact List.length_pos_of_mem this

private theorem best_count_spec (merits : Slice Merit) :
    best_count merits ⦃ c =>
      (merits.val = [] → c.val = 0) ∧
      (merits.val ≠ [] →
        ∃ top, top ∈ merits.val ∧ (∀ m ∈ merits.val, ¬ better m top) ∧
          0 < c.val ∧ c.val = (merits.val.filter (fun m => decide (m = top))).length) ⦄ := by
  unfold best_count
  apply spec_bind (best_of_spec merits)
  intro o ho
  cases o with
  | none =>
      simp only [spec_ok]
      exact ⟨fun _ => rfl, fun hne => absurd ho hne⟩
  | some top =>
      rcases ho with ⟨hmem, hmax⟩
      unfold best_count_loop
      apply loop.spec_decr_nat (measure := fun (_, i) => merits.val.length - i.val)
        (inv := fun (cnt, i) => i.val ≤ merits.val.length ∧ cnt.val ≤ i.val ∧
          cnt.val = ((merits.val.take i.val).filter (fun m => decide (m = top))).length)
      · rintro ⟨cnt, i⟩ ⟨hle, hcle, hcnt⟩
        unfold best_count_loop.body
        by_cases hlt : i < Slice.len merits
        · simp only [hlt, ite_true]
          have hilt : i.val < merits.val.length := by scalar_tac
          have htake := List.take_succ_eq_append_getElem hilt
          step as ⟨m, hm⟩
          apply spec_bind (same_merit_spec m top)
          intro eqb heqb
          cases eqb with
          | true =>
              simp only [ite_true]
              have hmeq : m = top := heqb.mp rfl
              step as ⟨cnt1, hcnt1⟩
              step as ⟨i2, hi2⟩
              refine ⟨by scalar_tac, by scalar_tac, ?_, by scalar_tac⟩
              rw [hcnt1, hi2, htake, List.filter_append, List.length_append, ← hcnt]
              have hget : merits.val[i.val] = top := hm.symm.trans hmeq
              simp [hget]
          | false =>
              simp only [Bool.false_eq_true, ite_false, bind_ok]
              have hmne : m ≠ top := fun h => Bool.false_ne_true (heqb.mpr h)
              step as ⟨i2, hi2⟩
              refine ⟨by scalar_tac, by scalar_tac, ?_, by scalar_tac⟩
              rw [hi2, htake, List.filter_append, List.length_append, ← hcnt]
              have hget : merits.val[i.val] ≠ top := fun h => hmne (hm.trans h)
              simp [hget]
        · simp only [hlt, ite_false, spec_ok]
          have hieq : i.val = merits.val.length := by scalar_tac
          rw [hieq, List.take_length] at hcnt
          refine ⟨fun hnil => absurd (hnil ▸ hmem) (by simp), fun _ => ?_⟩
          exact ⟨top, hmem, hmax, hcnt ▸ filter_count_pos hmem, hcnt⟩
      · refine ⟨Nat.zero_le _, Nat.le_refl 0, by simp⟩

private theorem best_at_spec (merits : Slice Merit) (nth : Std.Usize) :
    best_at merits nth ⦃ r =>
      match r with
      | none =>
          merits.val = [] ∨
          ∃ top, top ∈ merits.val ∧ (∀ m ∈ merits.val, ¬ better m top) ∧
            (merits.val.filter (fun m => decide (m = top))).length ≤ nth.val
      | some idx =>
          ∃ (h : idx.val < merits.val.length),
            ∀ j (hj : j < merits.val.length), ¬ better merits.val[j] merits.val[idx.val] ⦄ := by
  unfold best_at
  apply spec_bind (best_of_spec merits)
  intro o ho
  cases o with
  | none =>
      simp only [core.option.Option.Insts.CoreOpsTry_traitTry.branch,
        core.option.Option.Insts.CoreOpsTry_traitFromResidualOptionNever.from_residual,
        bind_ok, spec_ok]
      exact Or.inl ho
  | some top =>
      rcases ho with ⟨hmem, hmax⟩
      simp only [core.option.Option.Insts.CoreOpsTry_traitTry.branch, bind_ok]
      unfold best_at_loop
      apply loop.spec_decr_nat (measure := fun (_, i) => merits.val.length - i.val)
        (inv := fun (seen, i) => i.val ≤ merits.val.length ∧ seen.val ≤ i.val ∧ seen.val ≤ nth.val ∧
          seen.val = ((merits.val.take i.val).filter (fun m => decide (m = top))).length)
      · rintro ⟨seen, i⟩ ⟨hle, hsle, hsnth, hseen⟩
        unfold best_at_loop.body
        by_cases hlt : i < Slice.len merits
        · simp only [hlt, ite_true]
          have hilt : i.val < merits.val.length := by scalar_tac
          have htake := List.take_succ_eq_append_getElem hilt
          step as ⟨m, hm⟩
          apply spec_bind (same_merit_spec m top)
          intro eqb heqb
          cases eqb with
          | true =>
              simp only [ite_true]
              have hmeq : m = top := heqb.mp rfl
              by_cases hhit : seen = nth
              · simp only [hhit, ite_true, spec_ok]
                refine ⟨hilt, fun j hj => ?_⟩
                have hget : merits.val[i.val] = top := hm.symm.trans hmeq
                rw [hget]
                exact hmax _ (List.getElem_mem hj)
              · simp only [hhit, ite_false]
                have hlt_nth : seen.val < nth.val := by
                  have : seen.val ≠ nth.val := fun h => hhit (UScalar.eq_of_val_eq h)
                  omega
                step as ⟨seen1, hseen1⟩
                step as ⟨i2, hi2⟩
                refine ⟨by scalar_tac, by scalar_tac, by scalar_tac, ?_, by scalar_tac⟩
                rw [hseen1, hi2, htake, List.filter_append, List.length_append, ← hseen]
                have hget : merits.val[i.val] = top := hm.symm.trans hmeq
                simp [hget]
          | false =>
              simp only [Bool.false_eq_true, ite_false]
              have hmne : m ≠ top := fun h => Bool.false_ne_true (heqb.mpr h)
              step as ⟨i2, hi2⟩
              refine ⟨by scalar_tac, by scalar_tac, hsnth, ?_, by scalar_tac⟩
              rw [hi2, htake, List.filter_append, List.length_append, ← hseen]
              have hget : merits.val[i.val] ≠ top := fun h => hmne (hm.trans h)
              simp [hget]
        · simp only [hlt, ite_false, spec_ok]
          have hieq : i.val = merits.val.length := by scalar_tac
          rw [hieq, List.take_length] at hseen
          exact Or.inr ⟨top, hmem, hmax, hseen ▸ hsnth⟩
      · refine ⟨Nat.zero_le _, Nat.le_refl 0, Nat.zero_le _, by simp⟩

theorem merit_invariants : MeritInvariants :=
  ⟨merit_new_spec, merit_accessors, is_better_spec, same_merit_spec, best_count_spec, best_at_spec⟩

end rules.merit
