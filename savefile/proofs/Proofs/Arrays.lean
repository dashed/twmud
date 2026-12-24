import Proofs.Lists
open Aeneas Aeneas.Std Result WP

/-! Lists of a length that everybody knows. -/

namespace savefile

/-- The first `k` from `t`, and the others from `s`. -/
def mix {T : Type} (t s : List T) (k : Nat) : List T := t.take k ++ s.drop k

theorem mix_length {T : Type} {t s : List T} {k : Nat} (h : t.length = s.length) :
    (mix t s k).length = s.length := by simp [mix]; omega

theorem mix_at {T : Type} {t s : List T} {k : Nat} (h : k ≤ t.length) (h' : k < s.length)
    (h'' : k < (mix t s k).length) : (mix t s k)[k] = s[k] := by
  simp only [mix]
  rw [List.getElem_append_right (by simp)]
  simp [show min k t.length = k by omega]

theorem mix_set {T : Type} {t s : List T} {k : Nat} (h' : k < s.length)
    (h'' : k < t.length) : (mix t s k).set k t[k] = mix t s (k + 1) := by
  simp only [mix]
  have : (List.take k t).length = k := by simp; omega
  rw [List.set_append, this, List.take_add_one, List.getElem?_eq_getElem h'', List.drop_eq_getElem_cons h']
  simp only [Nat.lt_irrefl, ite_false, Nat.sub_self, List.set_cons_zero, Option.toList_some,
    List.append_assoc, List.singleton_append]

/-- Of numbers, or of what has only numbers. -/
theorem Array.good {T : Type} {n : Usize} {I : pass.Part T} {most : Nat} (g : Good I Any Any fun _ => most)
    (some : 0 < n.val) : Good (Array.Insts.SavefilePassPart n I) (Any (T := Std.Array T n)) Any
      fun _ => most * n.val := by
  refine ⟨fun t r _ fine => ?_, fun t _ => ?_⟩
  · simp only [Array.Insts.SavefilePassPart.pass]
    refine spec_mono (all_safe (fun _ => Any) n ?_ t r trivial fine) fun x h =>
      ⟨h.1, fun h' => ⟨trivial, by have := (h.2 h').2; omega⟩⟩
    intro k l r small _ fine
    simp only [Array.Insts.SavefilePassList.pass_nth]
    refine spec_bind (Array.index_mut_usize_spec l k (by have := l.property; scalar_tac)) ?_
    rintro ⟨x, back⟩ -
    refine spec_bind (g.safe x r trivial fine) ?_
    rintro ⟨result, x', r'⟩ ⟨near, ok'⟩
    exact (spec_ok _).mpr ⟨near, fun h => ⟨trivial, (ok' h).2⟩⟩
  · have long : t.val.length = n.val := t.property
    let new (s : Std.Array T n) (k : Nat) : Std.Array T n :=
      .from (mix t.val s.val k) (by rw [mix_length (long.trans s.property.symm)]; exact s.property)
    have is (s : Std.Array T n) (k : Nat) : (new s k).val = mix t.val s.val k := Array.from_val _ _
    obtain ⟨bytes, few, puts, gets⟩ := all_same (I := Array.Insts.SavefilePassList n I) (From := Any) n
        (fun _ => t) new fun k small => by
      have small' : k.val < t.val.length := by omega
      obtain ⟨bytes, few, writes, reads⟩ := g.same t.val[k.val] trivial
      refine ⟨bytes, few, fun w short => ?_, fun s _ r has => ?_⟩
      · simp only [Array.Insts.SavefilePassList.pass_nth]
        refine spec_bind (Array.index_mut_usize_spec t k (by scalar_tac)) ?_
        rintro ⟨x, back⟩ ⟨hx, hb⟩
        subst hx hb
        refine spec_bind (writes w short) ?_
        rintro ⟨result, x', w'⟩ ⟨h, full⟩
        refine (spec_ok _).mpr ⟨fun h' => ?_, full⟩
        obtain ⟨its, file, short'⟩ := h h'
        refine ⟨?_, file, short'⟩
        dsimp only at its ⊢
        rw [its, Array.eq_iff]
        simp
      · simp only [Array.Insts.SavefilePassList.pass_nth]
        have len : (new s k.val).val.length = n.val := (new s k.val).property
        refine spec_bind (Array.index_mut_usize_spec (new s k.val) k (by scalar_tac)) ?_
        rintro ⟨x, back⟩ ⟨hx, hb⟩
        subst hb
        refine spec_bind (reads x trivial r has) ?_
        rintro ⟨result, x', r'⟩ ⟨h, h', after⟩
        refine (spec_ok _).mpr ⟨h, ?_, after⟩
        dsimp only at h' ⊢
        rw [h', Array.eq_iff]
        simp only [Array.set_val_eq, is]
        exact mix_set (by have := s.property; omega) small'
    refine ⟨bytes, few, puts, fun s _ => ?_⟩
    have first : new s 0 = s := by rw [Array.eq_iff, is]; simp [mix]
    have last : new s n.val = t := by
      rw [Array.eq_iff, is, mix, List.take_of_length_le (by omega), List.drop_of_length_le (by have := s.property; omega)]
      simp
    have := gets s trivial
    rw [first, last] at this
    exact this

end savefile
