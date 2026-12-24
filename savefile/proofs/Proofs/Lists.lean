import Proofs.Texts
open Aeneas Aeneas.Std Result WP

/-! Many of the same, one after the other: what holds of each step holds of all of them. -/

namespace savefile

/-- This writes these bytes and makes `t`. Only if the file would get too long it does not. -/
def Puts {T : Type} (step : write.Writer → Result (core.result.Result Unit write.TooLong × T × write.Writer))
    (t : T) (bytes : List U8) : Prop :=
  ∀ w : write.Writer, w.file.val.length ≤ 16777216 → step w ⦃ x => (x.1 = .Ok () →
    x.2.1 = t ∧ x.2.2.file.val = w.file.val ++ bytes ∧ x.2.2.file.val.length ≤ 16777216) ∧
    (x.1 ≠ .Ok () → 16777216 < w.file.val.length + bytes.length) ⦄

/-- This makes `t` of these bytes, and there is nothing to say of them. -/
def Gets {T : Type} (step : read.Reader → Result (core.result.Result Unit note.Damage × T × read.Reader))
    (t : T) (bytes : List U8) : Prop :=
  ∀ r : read.Reader, r.Has bytes → step r ⦃ x => x.1 = .Ok () ∧ x.2.1 = t ∧ r.After bytes.length x.2.2 ⦄

/-- The bytes of the first `n`. -/
def all (bytes : Nat → List U8) (n : Nat) : List U8 := (List.range n).flatMap bytes

theorem all_next (bytes : Nat → List U8) (n : Nat) : all bytes (n + 1) = all bytes n ++ bytes n := by
  simp [all, List.range_succ]

theorem all_few {bytes : Nat → List U8} {most : Nat} (n : Nat) (h : ∀ k, k < n → (bytes k).length ≤ most) :
    (all bytes n).length ≤ most * n := by
  induction n with
  | zero => simp [all]
  | succ n is =>
    have := is fun k small => h k (by omega)
    have := h n (by omega)
    rw [all_next, List.length_append, Nat.mul_succ]
    omega

theorem all_split (bytes : Nat → List U8) {n count : Nat} (h : n < count) :
    ∃ behind, all bytes count = all bytes n ++ (bytes n ++ behind) := by
  induction count with
  | zero => omega
  | succ count is =>
    rcases Nat.lt_or_ge n count with h' | h'
    · obtain ⟨behind, h⟩ := is h'
      exact ⟨behind ++ bytes count, by rw [all_next, h]; simp⟩
    · obtain rfl : n = count := by omega
      exact ⟨[], by rw [all_next]; simp⟩

/-- `Good n` is said of the list when `n` have been read. Each takes something of the file. -/
theorem all_safe {L : Type} {I : pass.List L} (Good : Nat → L → Prop) (count : Usize)
    (step : ∀ (n : Usize) l r, n.val < count.val → Good n.val l → read.Reader.Fine r →
      I.pass_nth reading l n r ⦃ x => r.To x.2.2 ∧
        (x.1 = .Ok () → Good (n.val + 1) x.2.1 ∧ x.2.2.left < r.left) ⦄)
    (l : L) (r : read.Reader) (start : Good 0 l) (fine : r.Fine) :
    pass.pass_all I reading l count r ⦃ x => r.To x.2.2 ∧
      (x.1 = .Ok () → Good count.val x.2.1 ∧ x.2.2.left + count.val ≤ r.left) ⦄ := by
  unfold pass.pass_all pass.pass_all_loop
  apply loop.spec_decr_nat (measure := fun (_, _, _, n) => count.val - n.val)
    (inv := fun (l', r', so_far, n) => n.val ≤ count.val ∧ r.To r' ∧ (so_far = .Ok () → Good n.val l' ∧
      r'.left + n.val ≤ r.left))
  · rintro ⟨l', r', so_far, n⟩ ⟨there, near, good⟩
    dsimp only
    unfold pass.pass_all_loop.body
    by_cases h : n < count
    · cases so_far with
      | Err e =>
        simp only [h, ite_true, core.result.Result.is_ok]
        work_out
        simpa using near
      | Ok u =>
        simp only [h, ite_true, core.result.Result.is_ok]
        work_out
        refine spec_bind (step n l' r' (by scalar_tac) (good rfl).1 (near.fine fine)) ?_
        rintro ⟨so_far', l'', r''⟩ ⟨near', good'⟩
        work_out
        step as ⟨n', hn⟩
        refine ⟨by scalar_tac, near.trans near', fun h => ?_, by scalar_tac⟩
        rw [hn]
        have := (good rfl).2
        have := (good' h).2
        exact ⟨(good' h).1, by dsimp only at this; omega⟩
    · simp only [h, ite_false]
      have : n.val = count.val := by scalar_tac
      refine (spec_ok _).mpr ⟨near, fun h => ?_⟩
      rw [← this]
      exact good h
  · exact ⟨by simp, .refl _, fun _ => ⟨by simpa using start, by simp⟩⟩

/-- The writer makes `old n` of `old 0` with `n` of them, and the reader `new s n` of `new s 0`, whatever
`s` was there before. -/
theorem all_same {L S : Type} {I : pass.List L} {From : S → Prop} {most : Nat} (count : Usize) (old : Nat → L)
    (new : S → Nat → L)
    (step : ∀ n : Usize, n.val < count.val → ∃ bytes, bytes.length ≤ most ∧
      Puts (I.pass_nth writing (old n.val) n) (old (n.val + 1)) bytes ∧
      ∀ s, From s → Gets (I.pass_nth reading (new s n.val) n) (new s (n.val + 1)) bytes) :
    ∃ bytes, bytes.length ≤ most * count.val ∧
      Puts (pass.pass_all I writing (old 0) count) (old count.val) bytes ∧
      ∀ s, From s → Gets (pass.pass_all I reading (new s 0) count) (new s count.val) bytes := by
  have some : ∀ n : Nat, ∃ bytes, bytes.length ≤ most ∧ ∀ m : Usize, m.val = n → m.val < count.val →
      Puts (I.pass_nth writing (old n) m) (old (n + 1)) bytes ∧
      ∀ s, From s → Gets (I.pass_nth reading (new s n) m) (new s (n + 1)) bytes := by
    intro n
    by_cases h : n < count.val
    · obtain ⟨m, hm⟩ : ∃ m : Usize, m.val = n := ⟨UScalar.ofNatCore n (Nat.lt_trans h count.hBounds), UScalar.ofNatCore_val_eq _⟩
      obtain ⟨bytes, few, is⟩ := step m (by omega)
      refine ⟨bytes, few, fun m' h' _ => ?_⟩
      obtain rfl : m' = m := UScalar.eq_of_val_eq (h'.trans hm.symm)
      rwa [hm] at is
    · exact ⟨[], by simp, fun m h' h'' => by omega⟩
  obtain ⟨bytes, is⟩ := Classical.axiomOfChoice some
  have few := all_few count.val fun k _ => (is k).1
  replace is := fun n => (is n).2
  refine ⟨all bytes count.val, few, fun w short => ?_, fun s start r has => ?_⟩
  · unfold pass.pass_all pass.pass_all_loop
    apply loop.spec_decr_nat (measure := fun (_, _, _, n) => count.val - n.val)
      (inv := fun (l', w', so_far, n) => n.val ≤ count.val ∧ (so_far = .Ok () → l' = old n.val ∧
        w'.file.val = w.file.val ++ all bytes n.val ∧ w'.file.val.length ≤ 16777216) ∧
        (so_far ≠ .Ok () → 16777216 < w.file.val.length + (all bytes count.val).length))
    · rintro ⟨l', w', so_far, n⟩ ⟨there, good, full⟩
      dsimp only
      unfold pass.pass_all_loop.body
      by_cases h : n < count
      · cases so_far with
        | Err e =>
          simp only [h, ite_true, core.result.Result.is_ok]
          work_out
          exact (spec_ok _).mpr ⟨by simp, full⟩
        | Ok u =>
          obtain ⟨rfl, file, short'⟩ := good rfl
          simp only [h, ite_true, core.result.Result.is_ok]
          work_out
          refine spec_bind ((is n.val n rfl (by scalar_tac)).1 w' short') ?_
          rintro ⟨so_far', l'', w''⟩ ⟨good', full'⟩
          work_out
          step as ⟨n', hn⟩
          refine ⟨by scalar_tac, fun h => ?_, fun h => ?_, by scalar_tac⟩
          · obtain ⟨its, file', short''⟩ := good' h
            rw [hn]
            exact ⟨its, by rw [file', file, all_next]; simp, short''⟩
          · have := full' h
            obtain ⟨behind, split⟩ := all_split bytes (show n.val < count.val by scalar_tac)
            rw [file, List.length_append] at this
            rw [split, List.length_append, List.length_append]
            omega
      · simp only [h, ite_false]
        have : n.val = count.val := by scalar_tac
        refine (spec_ok _).mpr ⟨fun h => ?_, full⟩
        rw [← this]
        exact good h
    · exact ⟨by simp, fun _ => ⟨by simp, by simp [all], short⟩, by simp⟩
  · unfold pass.pass_all pass.pass_all_loop
    apply loop.spec_decr_nat (measure := fun (_, _, _, n) => count.val - n.val)
      (inv := fun (l', r', so_far, n) => n.val ≤ count.val ∧ so_far = .Ok () ∧ l' = new s n.val ∧
        r.After (all bytes n.val).length r')
    · rintro ⟨l', r', so_far, n⟩ ⟨there, rfl, rfl, after⟩
      dsimp only
      unfold pass.pass_all_loop.body
      by_cases h : n < count
      · simp only [h, ite_true, core.result.Result.is_ok]
        work_out
        obtain ⟨behind, split⟩ := all_split bytes (show n.val < count.val by scalar_tac)
        rw [split] at has
        refine spec_bind ((is n.val n rfl (by scalar_tac)).2 s start r' (has.next after).first) ?_
        rintro ⟨so_far', l'', r''⟩ ⟨rfl, rfl, after'⟩
        work_out
        step as ⟨n', hn⟩
        refine ⟨by scalar_tac, by rw [hn], ?_, by scalar_tac⟩
        rw [hn, all_next, List.length_append]
        exact after.trans after'
      · simp only [h, ite_false]
        have : n.val = count.val := by scalar_tac
        refine (spec_ok _).mpr ⟨rfl, ?_⟩
        rw [← this]
        exact ⟨rfl, after⟩
    · exact ⟨by simp, rfl, by simp, ⟨rfl, rfl, by simp [all]⟩⟩

end savefile
