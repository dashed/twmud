import Claims.Merit
import Proofs.Table
open Aeneas Aeneas.Std Result WP

namespace rules.merit

private theorem better_trans {a b c : Merit} (h1 : better a b) (h2 : better b c) : better a c := by
  rcases h1 with hw1 | ⟨hw1, hl1⟩ <;> rcases h2 with hw2 | ⟨hw2, hl2⟩
  · exact Or.inl (Nat.lt_trans hw2 hw1)
  · exact Or.inl (hw2 ▸ hw1)
  · exact Or.inl (hw1.symm ▸ hw2)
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
      refine ⟨by scalar_tac, by decide, by decide, trivial⟩
    · simp only [hge, ite_false, lift, bind_ok, spec_ok]
      have hcast : (IScalar.hcast .U8 worth).val = worth.val.toNat := by
        obtain ⟨y, hy, is⟩ :=
          rules.table.answer (IScalar.hcast_inBounds_spec .U8 worth ⟨by scalar_tac, by scalar_tac⟩)
        simp only [lift, ok.injEq] at hy
        subst hy
        omega
      refine ⟨by scalar_tac, ?_, ?_, trivial⟩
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
    exact ⟨fun _ => Or.inl (by scalar_tac), fun _ => trivial⟩
  · simp only [hw, ite_false]
    by_cases heq : a.worth = b.worth
    · simp only [heq, ite_true, spec_ok]
      by_cases hl : a.level > b.level
      · simp only [hl, decide_true]
        exact ⟨fun _ => Or.inr ⟨trivial, by scalar_tac⟩, fun _ => trivial⟩
      · simp only [hl, decide_false]
        constructor
        · intro hc; cases hc
        · rintro (h | ⟨_, h⟩) <;> scalar_tac
    · simp only [heq, ite_false, spec_ok]
      constructor
      · intro hc; cases hc
      · rintro (h | ⟨h, _⟩)
        · scalar_tac
        · exact h.elim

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
      simp only [decide_true]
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
  by_cases hempty : Slice.len merits = 0#usize
  · simp only [hempty, ite_true, spec_ok]
    have hlen : merits.val.length = 0 := by scalar_tac
    exact List.eq_nil_of_length_eq_zero hlen
  · simp only [hempty, ite_false]
    have hpos : 0 < merits.val.length := by
      have : (Slice.len merits).val ≠ 0 := fun h => hempty (UScalar.eq_of_val_eq (by simpa using h))
      scalar_tac
    step as ⟨top0, htop0⟩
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
      · refine ⟨Nat.zero_le _, Nat.le_refl _, by simp⟩

private theorem same_indices {α : Type} {p q : α → Bool} {xs : List α} {start : Nat}
    (same : ∀ x ∈ xs, p x = q x) : xs.findIdxs p start = xs.findIdxs q start := by
  induction xs generalizing start with
  | nil => rfl
  | cons x xs ih =>
      rw [List.findIdxs_cons, List.findIdxs_cons, same x (by simp),
        ih (fun m hm => same m (List.mem_cons_of_mem _ hm))]

/-- The scan uses equality to the top value. The specification compares every entry to all
the others. These two criteria select precisely the same positions. -/
private theorem maximal_indices_eq {ms : List Merit} {top : Merit} (mem : top ∈ ms)
    (best : ∀ m ∈ ms, ¬ better m top) :
    maximalIndices ms = ms.findIdxs (fun m => decide (m = top)) := by
  unfold maximalIndices
  apply same_indices
  intro m hm
  apply Bool.eq_iff_iff.mpr
  simp only [List.all_eq_true, decide_eq_true_iff]
  constructor
  · intro h
    rcases better_total_or_eq m top with more | eq | less
    · exact (best m hm more).elim
    · exact eq
    · exact (h top mem less).elim
  · rintro rfl
    exact best

/-- At a selected position, the number of earlier matches is its zero-based rank. -/
private theorem position_at_rank {α : Type} {p : α → Bool} {ms : List α} {i : Nat}
    (bound : i < ms.length) (hit : p ms[i] = true) :
    (ms.findIdxs p)[((ms.take i).filter p).length]? = some i := by
  have split : ms.findIdxs p =
      (ms.take i).findIdxs p ++ i :: (ms.drop (i + 1)).findIdxs p (i + 1) := by
    conv =>
      lhs
      rw [← List.take_append_drop i ms, List.findIdxs_append, List.drop_eq_getElem_cons bound,
        List.findIdxs_cons, hit, ite_eq_left rfl, List.length_take, Nat.min_eq_left bound.le, Nat.zero_add]
  have len : ((ms.take i).findIdxs p).length = ((ms.take i).filter p).length := by
    rw [List.length_findIdxs, List.countP_eq_length_filter]
  rw [split, List.getElem?_append_right len.le, len, Nat.sub_self]
  rfl

private theorem best_at_spec (merits : Slice Merit) (nth : Std.Usize) :
    best_at merits nth ⦃ r =>
      (match r with
      | none =>
          merits.val = [] ∨
          ∃ top, top ∈ merits.val ∧ (∀ m ∈ merits.val, ¬ better m top) ∧
            (merits.val.filter (fun m => decide (m = top))).length ≤ nth.val
      | some idx =>
          ∃ (h : idx.val < merits.val.length),
            ∀ j (hj : j < merits.val.length), ¬ better merits.val[j] merits.val[idx.val]) ∧
      r.map (fun i => i.val) = (maximalIndices merits.val)[nth.val]? ⦄ := by
  unfold best_at
  apply spec_bind (best_of_spec merits)
  intro o ho
  cases o with
  | none =>
      simp only [spec_ok]
      exact ⟨Or.inl ho, by simp [ho, maximalIndices]⟩
  | some top =>
      rcases ho with ⟨hmem, hmax⟩
      have positions := maximal_indices_eq hmem hmax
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
                have hget : merits.val[i.val] = top := hm.symm.trans hmeq
                refine ⟨⟨hilt, fun j hj => ?_⟩, ?_⟩
                · rw [hget]
                  exact hmax _ (List.getElem_mem hj)
                · rw [positions, ← hhit, hseen]
                  exact (position_at_rank (p := fun m => decide (m = top)) hilt (by simp [hget])).symm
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
          refine ⟨Or.inr ⟨top, hmem, hmax, hseen ▸ hsnth⟩, ?_⟩
          rw [positions]
          symm
          apply List.getElem?_eq_none
          rw [List.length_findIdxs, List.countP_eq_length_filter, ← hseen]
          exact hsnth
      · refine ⟨Nat.zero_le _, Nat.le_refl _, Nat.zero_le _, by simp⟩

theorem merit_invariants : MeritInvariants :=
  ⟨merit_new_spec, merit_accessors, is_better_spec, same_merit_spec, best_count_spec,
    fun ms nth => spec_mono (best_at_spec ms nth) (fun _ h => h.1)⟩

theorem best_at_in_order : BestAtInOrder := by
  intro ms nth
  apply spec_mono (best_count_spec ms)
  intro count hc
  have len : count.val = (maximalIndices ms.val).length := by
    by_cases empty : ms.val = []
    · simp [maximalIndices, empty, hc.1 empty]
    · obtain ⟨top, mem, best, _, eq⟩ := hc.2 empty
      rw [maximal_indices_eq mem best, List.length_findIdxs, List.countP_eq_length_filter, eq]
  refine ⟨len, ?_⟩
  apply spec_mono (best_at_spec ms nth)
  rintro r ⟨_, picked⟩
  refine ⟨picked, ?_⟩
  rw [← Option.map_eq_none_iff (f := fun i : Std.Usize => i.val), picked,
    List.getElem?_eq_none_iff, len]

end rules.merit
