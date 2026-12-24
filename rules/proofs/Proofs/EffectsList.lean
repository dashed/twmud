import Proofs.EffectsFlags
open Aeneas Aeneas.Std Result WP
open rules.table (answer remove_spec)

/-! The list of effects: who is where, and what each step does to it. -/

namespace rules.effects

variable {W : Type} (copy : core.marker.Copy W)

/-! ## Lists whose ids are all different -/

/-- To take away what is at a place is to keep all with another id. -/
theorem erase_is_filter {T : Type} (l : List (EffectId × T)) (p : Nat) (there : p < l.length)
    (own : (l.map (fun one => one.1.val)).Pairwise (· > ·)) :
    l.eraseIdx p = l.filter (fun one => one.1.val ≠ l[p].1.val) := by
  induction l generalizing p with
  | nil => simp at there
  | cons x l ih =>
    simp only [List.map_cons, List.pairwise_cons, List.mem_map, forall_exists_index, and_imp,
      forall_apply_eq_imp_iff₂] at own
    cases p with
    | zero =>
      have rest : l.filter (fun one => decide (one.1.val ≠ x.1.val)) = l := by
        rw [List.filter_eq_self]
        intro y hy
        have := own.1 y hy
        simp; omega
      simp only [List.eraseIdx_cons_zero, List.getElem_cons_zero, List.filter_cons, ne_eq,
        not_true_eq_false, decide_false]
      exact rest.symm
    | succ p =>
      have there' : p < l.length := by simpa using there
      have : x.1.val ≠ l[p].1.val := by
        have := own.1 l[p] (List.getElem_mem there'); omega
      simp only [List.eraseIdx_cons_succ, List.getElem_cons_succ, List.filter_cons, ne_eq, this,
        not_false_eq_true, decide_true, ite_true, ih p there' own.2]

/-- To write at a place is to write at the id that is there. -/
theorem set_is_map {T : Type} (l : List (EffectId × T)) (p : Nat) (there : p < l.length) (now : T)
    (own : (l.map (fun one => one.1.val)).Pairwise (· > ·)) :
    l.set p (l[p].1, now) =
      l.map (fun one => if one.1.val = l[p].1.val then (l[p].1, now) else one) := by
  induction l generalizing p with
  | nil => simp at there
  | cons x l ih =>
    simp only [List.map_cons, List.pairwise_cons, List.mem_map, forall_exists_index, and_imp,
      forall_apply_eq_imp_iff₂] at own
    cases p with
    | zero =>
      have rest : l.map (fun one => if one.1.val = x.1.val then (x.1, now) else one) = l := by
        conv => rhs; rw [← List.map_id l]
        apply List.map_congr_left
        intro y hy
        have := own.1 y hy
        have : ¬ y.1.val = x.1.val := by omega
        simp [this]
      simp only [List.set_cons_zero, List.getElem_cons_zero, List.map_cons, ite_true, rest]
    | succ p =>
      have there' : p < l.length := by simpa using there
      have : ¬ x.1.val = l[p].1.val := by
        have := own.1 l[p] (List.getElem_mem there'); omega
      simp only [List.set_cons_succ, List.getElem_cons_succ, List.map_cons, this, ite_false,
        ih p there' own.2]

/-- Whatever keeps some of them, in their order, keeps the order. -/
theorem Effects.Ordered.fewer {e e' : Effects W} (o : e.Ordered) (came : e'.came = e.came)
    (some : e'.list.val.Sublist e.list.val) : e'.Ordered := by
  have ids : e'.ids.Sublist e.ids := some.map _
  exact ⟨o.1.sublist ids, fun id h => came ▸ o.2 id (ids.subset h)⟩

/-- Whatever keeps all ids keeps the order. -/
theorem Effects.Ordered.same {e e' : Effects W} (o : e.Ordered) (came : e'.came = e.came)
    (ids : e'.ids = e.ids) : e'.Ordered := by
  unfold Effects.Ordered
  rw [ids, came]
  exact o

/-! ## Where one is -/

@[step]
theorem Effects.place_spec (e : Effects W) (id : EffectId) :
    e.place copy id ⦃ found => match found with
      | none => id.val ∉ e.ids
      | some p => ∃ there : p.val < e.list.val.length, e.list.val[p.val].1 = id ⦄ := by
  unfold Effects.place
  have search : Effects.place_loop e id 0#usize ⦃ r => r.1 = e.list ∧
      r.2.val ≤ e.list.val.length ∧ (∀ i (h : i < e.list.val.length), i < r.2.val → e.list.val[i].1 ≠ id) ∧
      ∀ there : r.2.val < e.list.val.length, e.list.val[r.2.val].1 = id ⦄ := by
    unfold Effects.place_loop
    apply loop.spec_decr_nat (measure := fun (_, p) => e.list.val.length - p.val)
      (inv := fun (its, p) => its = id ∧ p.val ≤ e.list.val.length ∧
        ∀ i (h : i < e.list.val.length), i < p.val → e.list.val[i].1 ≠ id)
    · rintro ⟨_, p⟩ ⟨rfl, low, before⟩
      rename_i id
      unfold Effects.place_loop.body
      by_cases h : p < alloc.vec.Vec.len e.list
      · simp only [h, ite_true, alloc.vec.Vec.index_slice_index]
        have there : p.val < e.list.val.length := by scalar_tac
        step as ⟨its, one, hone⟩
        have hid : its = e.list.val[p.val].1 := by rw [← hone]
        by_cases other : its = id
        · simp only [other, bne_self_eq_false, Bool.false_eq_true, ite_false, spec_ok]
          exact ⟨trivial, low, before, fun _ => by rw [← hid, other]⟩
        · have : (its != id) = true := by simpa using other
          simp only [this, ite_true]
          step as ⟨next, hnext⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          intro i hi below
          by_cases last : i = p.val
          · subst last; rw [← hid]; exact other
          · exact before i hi (by scalar_tac)
      · simp only [h, ite_false, spec_ok]
        exact ⟨trivial, low, before, fun there => absurd there (by scalar_tac)⟩
    · simp
  apply spec_bind search
  rintro ⟨v, p⟩ ⟨rfl, low, before, at_p⟩
  change spec (if p < alloc.vec.Vec.len e.list then ok (some p) else ok none) _
  dsimp only at low before at_p
  by_cases h : p < alloc.vec.Vec.len e.list
  · have there : p.val < e.list.val.length := by scalar_tac
    simp only [h, ite_true]
    rw [spec_ok]
    exact ⟨there, at_p there⟩
  · simp only [h, ite_false]
    rw [spec_ok]
    intro has
    unfold Effects.ids at has
    obtain ⟨one, hone, is⟩ := List.mem_map.mp has
    obtain ⟨i, hi, rfl⟩ := List.getElem_of_mem hone
    exact before i hi (by scalar_tac) (UScalar.eq_of_val_eq is)

/-- Of all that have this id, the one at its place is the only one. -/
theorem Effects.at_place {e : Effects W} (o : e.Ordered) {p : Nat} (there : p < e.list.val.length)
    {one : EffectId × lasting.Effect W} (has : one ∈ e.list.val)
    (same : one.1.val = e.list.val[p].1.val) : one = e.list.val[p] := by
  obtain ⟨i, hi, rfl⟩ := List.getElem_of_mem has
  have ordered := o.1
  unfold Effects.ids at ordered
  have apart := List.pairwise_iff_getElem.mp ordered
  simp only [List.length_map, List.getElem_map] at apart
  rcases Nat.lt_trichotomy i p with h | h | h
  · have := apart i p hi there h; omega
  · subst h; rfl
  · have := apart p i there hi h; omega

/-! ## What begins -/

@[step]
theorem Effects.begin_spec (e : Effects W) (o : e.Ordered) (room : e.HasRoom) (effect : lasting.Effect W) :
    e.begin copy effect ⦃ r => r.1 = e.came ∧ r.2.Ordered ∧ r.2.came.val = e.came.val + 1 ∧
      r.2.list.val = (r.1, effect) :: e.list.val ∧ r.2.by_hand = e.by_hand ∧
      ∀ flag, r.2.held_down.has flag ↔ e.held_down.has flag ∧ ¬ effect.change.gives flag ⦄ := by
  obtain ⟨few, young⟩ := room
  unfold Effects.begin Effects.put_on
  step as ⟨came, hcame⟩
  step as ⟨one, hone⟩
  step as ⟨given, hgiven⟩
  step as ⟨down, hdown⟩
  step as ⟨v, hv⟩
  have list : v.val = (e.came, effect) :: e.list.val := by simpa using hv
  refine ⟨?_, hcame, list, ?_⟩
  · unfold Effects.Ordered Effects.ids
    rw [list]
    simp only [List.map_cons, List.pairwise_cons, List.mem_cons, forall_eq_or_imp]
    exact ⟨⟨o.2, o.1⟩, by scalar_tac, fun id h => by have := o.2 id h; scalar_tac⟩
  · intro flag
    rw [hdown, hgiven]
    simp [change.Flags.has_none, hone, Array.val_to_slice]

theorem begin_adds_one : BeginAddsOne W := by
  intro copy e o room effect
  apply spec_mono (Effects.begin_spec copy e o room effect)
  rintro ⟨id, e'⟩ ⟨h1, h2, -, h3, h4, h5⟩
  exact ⟨h1, h2, h3, h4, h5⟩

end rules.effects
