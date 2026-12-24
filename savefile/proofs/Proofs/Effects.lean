import Proofs.Several
open Aeneas Aeneas.Std Result WP

/-! The effects: a byte before each says that one more comes, and a 0 ends them. There is no count
that says how many rounds this takes: each round takes something of the file. -/

namespace savefile

/-- No file has more. -/
def Effects.Valid (t : record.Effects) : Prop := t.val.length ≤ 2 ^ 31

theorem Effect.default : ∃ d, record.Effect.Insts.CoreDefaultDefault.default = ok d := by
  unfold record.Effect.Insts.CoreDefaultDefault.default
  exact ⟨_, rfl⟩

theorem Effects.one_safe (t : record.Effects) (n : Usize) (r : read.Reader) (there : n.val ≤ t.val.length)
    (valid : Effects.Valid t) (fine : r.Fine) :
    record.Effects.pass_if_any reading t n r ⦃ x => r.To x.2.2 ∧
      ∀ more, x.1 = .Ok more → x.2.2.left < r.left ∧
        x.2.1.val.length = if more then max t.val.length (n.val + 1) else t.val.length ⦄ := by
  obtain ⟨d, default⟩ := Effect.default
  unfold record.Effects.pass_if_any
  refine spec_bind (Bool.safe _ r trivial fine) ?_
  rintro ⟨result, any, r'⟩ ⟨near, ok'⟩
  dsimp only at near ok'
  cases result with
  | Err e => work_out; simpa using near
  | Ok u =>
    have less := (ok' rfl).2
    work_out
    cases any with
    | false => simpa using ⟨near, less⟩
    | true =>
      simp only [ite_true]
      refine spec_bind (nth_safe Effect.good default trivial t n r' (fun _ _ => trivial) there
        (by unfold Effects.Valid at valid; scalar_tac) (near.fine fine)) ?_
      rintro ⟨result, t', r''⟩ ⟨near', ok'⟩
      dsimp only at near' ok'
      cases result with
      | Err e => work_out; simpa using near.trans near'
      | Ok u =>
        obtain ⟨less', long, -⟩ := ok' rfl
        work_out
        refine (spec_ok _).mpr ⟨near.trans near', fun more is => ?_⟩
        injection is with is
        subst is
        exact ⟨Nat.lt_trans less' less, by simpa using long⟩

/-- Whether there is one more round. -/
def again {E : Type} : core.result.Result Bool E → Nat
  | .Ok true => 1
  | _ => 0

theorem Effects.safe : Safe record.Effects.Insts.SavefilePassPart Effects.Valid := by
  intro t r valid fine
  simp only [record.Effects.Insts.SavefilePassPart.pass, record.Effects.Insts.SavefilePassPart.pass_loop]
  have ends : loop (fun (more, t', r', n) =>
      record.Effects.Insts.SavefilePassPart.pass_loop.body reading more t' r' n) (.Ok true, t, r, 0#usize)
      ⦃ x => r.To x.2.1 ∧ ∀ more, x.2.2 = .Ok more → Effects.Valid x.1 ∧ x.2.1.left < r.left ⦄ := by
    apply loop.spec_decr_nat
      (measure := fun (more, _, r', _) => read.Reader.left r' + again more)
      (inv := fun (more, t', r', n) => r.To r' ∧ ∀ b, more = .Ok b → Effects.Valid t' ∧
        if b then n.val ≤ t'.val.length ∧ r'.left + n.val ≤ r.left else r'.left < r.left)
    · rintro ⟨more, t', r', n⟩ ⟨near, good⟩
      unfold record.Effects.Insts.SavefilePassPart.pass_loop.body
      cases more with
      | Err e => work_out; simpa using near
      | Ok b =>
        obtain ⟨valid', rest⟩ := good b rfl
        cases b with
        | false => work_out; simpa using ⟨near, valid', by simpa using rest⟩
        | true =>
          simp only [ite_true] at rest
          have room : r.left ≤ 2 ^ 31 := fine
          work_out
          simp only [ite_true]
          refine spec_bind (Effects.one_safe t' n r' rest.1 valid' (near.fine fine)) ?_
          rintro ⟨more', t'', r''⟩ ⟨near', ok'⟩
          work_out
          step as ⟨n', hn⟩
          dsimp only at near' ok'
          refine ⟨near.trans near', fun b h => ?_, ?_⟩
          · obtain ⟨less, long⟩ := ok' b h
            have := near'.2
            cases b with
            | false =>
              simp only [Bool.false_eq_true, ite_false] at long ⊢
              exact ⟨by unfold Effects.Valid at valid' ⊢; omega, by omega⟩
            | true =>
              simp only [ite_true] at long ⊢
              exact ⟨by unfold Effects.Valid at valid' ⊢; omega, by omega, by omega⟩
          · have := near'.2
            cases more' with
            | Err e => simp only [again]; omega
            | Ok b =>
              have := (ok' b rfl).1
              cases b <;> simp only [again] <;> omega
    · refine ⟨.refl _, fun b h => ?_⟩
      injection h with h
      subst h
      exact ⟨valid, by simp⟩
  refine spec_bind ends ?_
  rintro ⟨t', r', more⟩ ⟨near, ok'⟩
  dsimp only at near ok'
  cases more with
  | Err e => work_out; simpa using near
  | Ok b => work_out; exact (spec_ok _).mpr ⟨near, fun _ => ok' b rfl⟩

/-- With one more: a 1, and what it is. -/
theorem Effects.one_same (t : record.Effects) (n : Usize) (small : n.val < t.val.length) : ∃ bytes,
    (∀ w : write.Writer, w.file.val.length ≤ 16777216 → record.Effects.pass_if_any writing t n w ⦃ x =>
      ∀ more, x.1 = .Ok more → more = true ∧ x.2.1 = t ∧ x.2.2.file.val = w.file.val ++ bytes ∧
        x.2.2.file.val.length ≤ 16777216 ⦄) ∧
    ∀ now later : record.Effects, now.val = t.val.take n.val → later.val = t.val.take (n.val + 1) →
      ∀ r : read.Reader, r.Has bytes → record.Effects.pass_if_any reading now n r ⦃ x =>
        x.1 = .Ok true ∧ x.2.1 = later ∧ r.After bytes.length x.2.2 ⦄ := by
  obtain ⟨d, default⟩ := Effect.default
  obtain ⟨one, writes, reads⟩ := Bool.same true
  obtain ⟨bytes, puts, gets⟩ := nth_same Effect.good default trivial t n small trivial
  refine ⟨one ++ bytes, fun w short => ?_, fun now later is is' r has => ?_⟩
  · unfold record.Effects.pass_if_any
    have : decide (n < alloc.vec.Vec.len t) = true := by simp; scalar_tac
    simp only [this]
    refine spec_bind (writes w short) ?_
    rintro ⟨result, any, w'⟩ h
    cases result with
    | Err e => work_out; simp
    | Ok u =>
      obtain ⟨its, file, short'⟩ := h rfl
      dsimp only at its file short'
      subst its
      work_out
      simp only [ite_true]
      refine spec_bind (puts w' short') ?_
      rintro ⟨result, t', w''⟩ h
      cases result with
      | Err e => work_out; simp
      | Ok u =>
        obtain ⟨its, file', short''⟩ := h rfl
        dsimp only at its file' short''
        subst its
        work_out
        refine (spec_ok _).mpr fun more h => ?_
        injection h with h
        exact ⟨h.symm, rfl, by rw [file', file]; simp, short''⟩
  · unfold record.Effects.pass_if_any
    refine spec_bind (reads _ trivial r has.first) ?_
    rintro ⟨result, any, r'⟩ ⟨h, h', after⟩
    dsimp only at h h' after
    subst h h'
    work_out
    simp only [ite_true]
    refine spec_bind (gets now later is is' r' (has.next after)) ?_
    rintro ⟨result, t', r''⟩ ⟨h, h', after'⟩
    dsimp only at h h' after'
    subst h h'
    work_out
    exact (spec_ok _).mpr ⟨rfl, rfl, by rw [List.length_append]; exact after.trans after'⟩

/-- After the last: a 0. -/
theorem Effects.end_same (t : record.Effects) (n : Usize) (last : n.val = t.val.length) : ∃ bytes,
    (∀ w : write.Writer, w.file.val.length ≤ 16777216 → record.Effects.pass_if_any writing t n w ⦃ x =>
      ∀ more, x.1 = .Ok more → more = false ∧ x.2.1 = t ∧ x.2.2.file.val = w.file.val ++ bytes ∧
        x.2.2.file.val.length ≤ 16777216 ⦄) ∧
    ∀ r : read.Reader, r.Has bytes → record.Effects.pass_if_any reading t n r ⦃ x =>
        x.1 = .Ok false ∧ x.2.1 = t ∧ r.After bytes.length x.2.2 ⦄ := by
  obtain ⟨bytes, writes, reads⟩ := Bool.same false
  refine ⟨bytes, fun w short => ?_, fun r has => ?_⟩
  · unfold record.Effects.pass_if_any
    have : decide (n < alloc.vec.Vec.len t) = false := by simp; scalar_tac
    simp only [this]
    refine spec_bind (writes w short) ?_
    rintro ⟨result, any, w'⟩ h
    cases result with
    | Err e => work_out; simp
    | Ok u =>
      obtain ⟨its, file, short'⟩ := h rfl
      dsimp only at its file short'
      subst its
      work_out
      simp only [Bool.false_eq_true, ite_false]
      refine (spec_ok _).mpr fun more h => ?_
      injection h with h
      exact ⟨h.symm, rfl, file, short'⟩
  · unfold record.Effects.pass_if_any
    refine spec_bind (reads _ trivial r has) ?_
    rintro ⟨result, any, r'⟩ ⟨h, h', after⟩
    dsimp only at h h' after
    subst h h'
    work_out
    simp only [Bool.false_eq_true, ite_false]
    exact (spec_ok _).mpr ⟨rfl, rfl, after⟩

theorem Effects.same (t : record.Effects) (valid : Effects.Valid t) :
    Same record.Effects.Insts.SavefilePassPart t (fun _ => t) (fun s => s.val = []) := by
  have most : t.val.length ≤ 2 ^ 31 := valid
  have some : ∀ n : Nat, ∃ bytes, ∀ m : Usize, m.val = n → m.val < t.val.length →
      (∀ w : write.Writer, w.file.val.length ≤ 16777216 → record.Effects.pass_if_any writing t m w ⦃ x =>
        ∀ more, x.1 = .Ok more → more = true ∧ x.2.1 = t ∧ x.2.2.file.val = w.file.val ++ bytes ∧
          x.2.2.file.val.length ≤ 16777216 ⦄) ∧
      ∀ now later : record.Effects, now.val = t.val.take n → later.val = t.val.take (n + 1) →
        ∀ r : read.Reader, r.Has bytes → record.Effects.pass_if_any reading now m r ⦃ x =>
          x.1 = .Ok true ∧ x.2.1 = later ∧ r.After bytes.length x.2.2 ⦄ := by
    intro n
    by_cases h : n < t.val.length
    · obtain ⟨m, hm⟩ : ∃ m : Usize, m.val = n :=
        ⟨UScalar.ofNatCore n (by have := t.property; scalar_tac),
          UScalar.ofNatCore_val_eq _⟩
      obtain ⟨bytes, is⟩ := Effects.one_same t m (by omega)
      refine ⟨bytes, fun m' h' _ => ?_⟩
      obtain rfl : m' = m := UScalar.eq_of_val_eq (h'.trans hm.symm)
      rwa [hm] at is
    · exact ⟨[], fun m h' h'' => by omega⟩
  obtain ⟨bytes, is⟩ := Classical.axiomOfChoice some
  obtain ⟨last, puts, gets⟩ := Effects.end_same t (alloc.vec.Vec.len t) (by simp)
  refine ⟨all bytes t.val.length ++ last, fun w short => ?_, fun s empty r has => ?_⟩
  · simp only [record.Effects.Insts.SavefilePassPart.pass, record.Effects.Insts.SavefilePassPart.pass_loop]
    have ends : loop (fun (more, t', w', n) =>
        record.Effects.Insts.SavefilePassPart.pass_loop.body writing more t' w' n) (.Ok true, t, w, 0#usize)
        ⦃ x => ∀ more, x.2.2 = .Ok more → x.1 = t ∧ x.2.1.file.val = w.file.val ++ (all bytes t.val.length ++ last) ∧
          x.2.1.file.val.length ≤ 16777216 ⦄ := by
      apply loop.spec_decr_nat
        (measure := fun (_, _, _, n) => t.val.length + 1 - n.val)
        (inv := fun (more, t', w', n) => ∀ b, more = .Ok b → t' = t ∧ w'.file.val.length ≤ 16777216 ∧
          if b then n.val ≤ t.val.length ∧ w'.file.val = w.file.val ++ all bytes n.val
          else w'.file.val = w.file.val ++ (all bytes t.val.length ++ last))
      · rintro ⟨more, t', w', n⟩ good
        unfold record.Effects.Insts.SavefilePassPart.pass_loop.body
        cases more with
        | Err e => work_out; simp
        | Ok b =>
          obtain ⟨rfl, short', rest⟩ := good b rfl
          cases b with
          | false =>
            simp only [Bool.false_eq_true, ite_false] at rest
            work_out
            exact (spec_ok _).mpr fun _ _ => ⟨rfl, rest, short'⟩
          | true =>
            simp only [ite_true] at rest
            work_out
            simp only [ite_true]
            by_cases small : n.val < t'.val.length
            · refine spec_bind ((is n.val n rfl small).1 w' short') ?_
              rintro ⟨more', t'', w''⟩ ok'
              work_out
              step as ⟨n', hn⟩
              refine ⟨fun b h => ?_, by omega⟩
              obtain ⟨rfl, its, file, short''⟩ := ok' b h
              simp only [ite_true]
              refine ⟨its, short'', by omega, ?_⟩
              dsimp only at file
              rw [file, rest.2, hn, all_next, List.append_assoc]
            · obtain rfl : n = alloc.vec.Vec.len t' := UScalar.eq_of_val_eq (by simp; omega)
              refine spec_bind (puts w' short') ?_
              rintro ⟨more', t'', w''⟩ ok'
              work_out
              step as ⟨n', hn⟩
              refine ⟨fun b h => ?_, by simp at *; omega⟩
              obtain ⟨rfl, its, file, short''⟩ := ok' b h
              simp only [Bool.false_eq_true, ite_false]
              refine ⟨its, short'', ?_⟩
              dsimp only at file
              rw [file, rest.2]
              simp
      · intro b h
        injection h with h
        subst h
        exact ⟨rfl, short, by simp [all]⟩
    refine spec_bind ends ?_
    rintro ⟨t', w', more⟩ ok'
    cases more with
    | Err e => work_out; simp
    | Ok b => work_out; exact (spec_ok _).mpr fun _ => ok' b rfl
  · simp only [record.Effects.Insts.SavefilePassPart.pass, record.Effects.Insts.SavefilePassPart.pass_loop]
    have ends : loop (fun (more, t', r', n) =>
        record.Effects.Insts.SavefilePassPart.pass_loop.body reading more t' r' n) (.Ok true, s, r, 0#usize)
        ⦃ x => (∃ b, x.2.2 = .Ok b) ∧ x.1 = t ∧ r.After (all bytes t.val.length ++ last).length x.2.1 ⦄ := by
      apply loop.spec_decr_nat
        (measure := fun (_, _, _, n) => t.val.length + 1 - n.val)
        (inv := fun (more, t', r', n) => ∃ b, more = .Ok b ∧
          if b then n.val ≤ t.val.length ∧ t'.val = t.val.take n.val ∧ r.After (all bytes n.val).length r'
          else t' = t ∧ r.After (all bytes t.val.length ++ last).length r')
      · rintro ⟨more, t', r', n⟩ ⟨b, rfl, rest⟩
        unfold record.Effects.Insts.SavefilePassPart.pass_loop.body
        cases b with
        | false =>
          simp only [Bool.false_eq_true, ite_false] at rest
          work_out
          exact (spec_ok _).mpr ⟨⟨_, rfl⟩, rest⟩
        | true =>
          simp only [ite_true] at rest
          obtain ⟨there, its, after⟩ := rest
          work_out
          simp only [ite_true]
          by_cases small : n.val < t.val.length
          · obtain ⟨behind, split⟩ := all_split bytes small
            have next : r'.Has (bytes n.val) := by
              rw [split, List.append_assoc, List.append_assoc] at has
              exact (has.next after).first
            obtain ⟨later, hl⟩ : ∃ later : record.Effects, later.val = t.val.take (n.val + 1) :=
              ⟨first t (n.val + 1), first_val _ _⟩
            refine spec_bind ((is n.val n rfl small).2 t' later its hl r' next) ?_
            rintro ⟨more', t'', r''⟩ ⟨h, h', after'⟩
            dsimp only at h h' after'
            subst h h'
            work_out
            step as ⟨n', hn⟩
            refine ⟨⟨true, rfl, ?_⟩, by omega⟩
            simp only [ite_true]
            refine ⟨by omega, by rw [hl, hn], ?_⟩
            rw [hn, all_next, List.length_append]
            exact after.trans after'
          · obtain rfl : n = alloc.vec.Vec.len t := UScalar.eq_of_val_eq (by simp; omega)
            have same' : t' = t := alloc.vec.Vec.ext _ _ (by rw [its]; simp)
            subst same'
            have after : r.After (all bytes t'.val.length).length r' := by simpa using after
            refine spec_bind (gets r' (has.next after)) ?_
            rintro ⟨more', t'', r''⟩ ⟨h, h', after'⟩
            dsimp only at h h' after'
            subst h h'
            work_out
            step as ⟨n', hn⟩
            refine ⟨⟨false, rfl, ?_⟩, by simp at *; omega⟩
            simp only [Bool.false_eq_true, ite_false]
            rw [List.length_append]
            exact after.trans after'
      · refine ⟨true, rfl, ?_⟩
        simp only [ite_true]
        exact ⟨by simp, by simpa using empty, ⟨rfl, rfl, by simp [all]⟩⟩
    refine spec_bind ends ?_
    rintro ⟨t', r', more⟩ ⟨⟨b, h⟩, its, after⟩
    dsimp only at h its after
    subst h its
    work_out
    exact (spec_ok _).mpr ⟨rfl, rfl, after⟩

theorem Effects.good : Good record.Effects.Insts.SavefilePassPart Effects.Valid (fun s => s.val = []) :=
  ⟨Effects.safe, Effects.same⟩

end savefile
