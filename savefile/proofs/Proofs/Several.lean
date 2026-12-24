import Proofs.Records
open Aeneas Aeneas.Std Result WP

/-! A `Vec`, which a file makes as long as it says, one after the other. -/

namespace savefile
section
variable {T : Type} {I : pass.Part T} {D : core.default.Default T} {V From : T → Prop} {most : T → Nat} {d : T}

/-- One more is there, if there was none for this number. -/
theorem grown_spec (default : D.default = ok d) (v : alloc.vec.Vec T) (n : Usize)
    (room : v.val.length < Usize.max) :
    (if n = alloc.vec.Vec.len v then do
        let t ← D.default
        alloc.vec.Vec.push v t
      else ok v) ⦃ w => w.val = if n.val = v.val.length then v.val ++ [d] else v.val ⦄ := by
  by_cases h : n = alloc.vec.Vec.len v
  · have : n.val = v.val.length := by rw [h]; simp
    simp only [h, ite_true, default]
    work_out
    refine spec_mono (alloc.vec.Vec.push_spec v d room) fun w hw => ?_
    rw [hw]
    simp
  · have : n.val ≠ v.val.length := fun is => h (UScalar.eq_of_val_eq (by simp [is]))
    simp only [h, ite_false]
    exact (spec_ok _).mpr (by simp [this])

theorem nth_safe (g : Good I V From most) (default : D.default = ok d) (first : V d) (v : alloc.vec.Vec T)
    (n : Usize) (r : read.Reader) (valid : ∀ x ∈ v.val, V x) (there : n.val ≤ v.val.length)
    (room : v.val.length < Usize.max) (fine : r.Fine) :
    alloc.vec.Vec.Insts.SavefilePassList.pass_nth I D reading v n r ⦃ x => r.To x.2.2 ∧
      (x.1 = .Ok () → x.2.2.left < r.left ∧ x.2.1.val.length = max v.val.length (n.val + 1) ∧
        ∀ y ∈ x.2.1.val, V y) ⦄ := by
  unfold alloc.vec.Vec.Insts.SavefilePassList.pass_nth
  refine spec_bind (grown_spec default v n room) ?_
  intro w hw
  have long : w.val.length = max v.val.length (n.val + 1) := by rw [hw]; split <;> simp <;> omega
  have valid' : ∀ x ∈ w.val, V x := by
    rw [hw]
    split
    · intro x hx
      rcases List.mem_append.mp hx with hx | hx
      · exact valid x hx
      · rw [List.mem_singleton.mp hx]; exact first
    · exact valid
  rw [alloc.vec.Vec.index_mut_slice_index]
  refine spec_bind (alloc.vec.Vec.index_mut_usize_spec w n (by scalar_tac)) ?_
  rintro ⟨x, back⟩ ⟨hx, hb⟩
  subst hx hb
  refine spec_bind (g.safe _ r (valid' _ (List.getElem_mem _)) fine) ?_
  rintro ⟨result, x', r'⟩ ⟨near, ok'⟩
  refine (spec_ok _).mpr ⟨near, fun h => ⟨(ok' h).2, by simpa using long, fun y hy => ?_⟩⟩
  simp only [alloc.vec.Vec.set_val_eq] at hy
  rcases List.mem_or_eq_of_mem_set hy with hy | hy
  · exact valid' y hy
  · rw [hy]; exact (ok' h).1

theorem nth_same (g : Good I V From most) (default : D.default = ok d) (start : From d) (t : alloc.vec.Vec T)
    (n : Usize) (small : n.val < t.val.length) (valid : V t.val[n.val]) : ∃ bytes, bytes.length ≤ most t.val[n.val] ∧
    Puts (alloc.vec.Vec.Insts.SavefilePassList.pass_nth I D writing t n) t bytes ∧
    ∀ now later : alloc.vec.Vec T, now.val = t.val.take n.val → later.val = t.val.take (n.val + 1) →
      Gets (alloc.vec.Vec.Insts.SavefilePassList.pass_nth I D reading now n) later bytes := by
  obtain ⟨bytes, few, writes, reads⟩ := g.same _ valid
  refine ⟨bytes, few, fun w short => ?_, fun now later is is' r has => ?_⟩
  · unfold alloc.vec.Vec.Insts.SavefilePassList.pass_nth
    have : n ≠ alloc.vec.Vec.len t := fun h => by rw [h] at small; simp at small
    simp only [this, ite_false]
    work_out
    rw [alloc.vec.Vec.index_mut_slice_index]
    refine spec_bind (alloc.vec.Vec.index_mut_usize_spec t n (by scalar_tac)) ?_
    rintro ⟨x, back⟩ ⟨hx, hb⟩
    subst hx hb
    refine spec_bind (writes w short) ?_
    rintro ⟨result, x', w'⟩ ⟨h, full⟩
    refine (spec_ok _).mpr ⟨fun h' => ?_, full⟩
    obtain ⟨its, file, short'⟩ := h h'
    refine ⟨?_, file, short'⟩
    dsimp only at its ⊢
    rw [its]
    apply alloc.vec.Vec.ext
    simp
  · unfold alloc.vec.Vec.Insts.SavefilePassList.pass_nth
    have long : now.val.length = n.val := by rw [is]; simp; omega
    refine spec_bind (grown_spec default now n (by scalar_tac)) ?_
    intro w hw
    rw [ite_eq_left long.symm] at hw
    rw [alloc.vec.Vec.index_mut_slice_index]
    refine spec_bind (alloc.vec.Vec.index_mut_usize_spec w n (by
      have := congrArg List.length hw
      simp at this
      scalar_tac)) ?_
    rintro ⟨x, back⟩ ⟨hx, hb⟩
    have : x = d := by rw [hx]; simp only [hw]; simp [long]
    subst hb this
    refine spec_bind (reads _ start r has) ?_
    rintro ⟨result, x', r'⟩ ⟨h, h', after⟩
    refine (spec_ok _).mpr ⟨h, ?_, after⟩
    dsimp only at h' ⊢
    rw [h']
    apply alloc.vec.Vec.ext
    rw [alloc.vec.Vec.set_val_eq, hw, is', List.set_append, is, List.take_add_one,
      List.getElem?_eq_getElem small]
    simp [show min n.val t.val.length = n.val by omega]
end

/-- The first `n` of them. -/
def first {T : Type} (t : alloc.vec.Vec T) (n : Nat) : alloc.vec.Vec T :=
  .from (t.val.take n) (by have := t.property; simp only [List.length_take]; omega)

@[simp] theorem first_val {T : Type} (t : alloc.vec.Vec T) (n : Nat) : (first t n).val = t.val.take n := by
  simp [first]

theorem first_none {T : Type} {s : alloc.vec.Vec T} (h : s.val = []) (t : alloc.vec.Vec T) : s = first t 0 :=
  alloc.vec.Vec.ext _ _ (by simp [h])

theorem first_all {T : Type} (t : alloc.vec.Vec T) {n : Nat} (h : t.val.length ≤ n) : first t n = t :=
  alloc.vec.Vec.ext _ _ (by simp [h])

end savefile
