import Claims.Table
open Aeneas Aeneas.Std Result WP

namespace rules.table

variable {T : Type}

/-! ## The search -/

/-- The search ends, finds a place, and what is below the key is before that place. -/
theorem below_spec (entries : Slice (Entry T)) (key : U128)
    (sorted : (entries.val.map (fun e => e.key.val)).Pairwise (· ≤ ·)) :
    below entries key ⦃ place => ∃ a b, entries.val = a ++ b ∧ place.val = a.length ∧
      (∀ e ∈ a, e.key.val < key.val) ∧ (∀ e ∈ b, key.val ≤ e.key.val) ⦄ := by
  have mono : ∀ (i j : Nat) (hi : i < entries.val.length) (hj : j < entries.val.length), i ≤ j →
      entries.val[i].key.val ≤ entries.val[j].key.val := by
    intro i j hi hj hij
    rcases Nat.lt_or_eq_of_le hij with h | h
    · have := List.pairwise_iff_getElem.mp sorted i j (by simpa using hi) (by simpa using hj) h
      simpa using this
    · subst h; exact Nat.le_refl _
  unfold below below_loop
  apply loop.spec_decr_nat (measure := fun (low, high) => high.val - low.val)
    (inv := fun (low, high) => low.val ≤ high.val ∧ high.val ≤ entries.val.length ∧
      (∀ i (h : i < entries.val.length), i < low.val → entries.val[i].key.val < key.val) ∧
      (∀ i (h : i < entries.val.length), high.val ≤ i → key.val ≤ entries.val[i].key.val))
  · rintro ⟨low, high⟩ ⟨h1, h2, h3, h4⟩
    unfold below_loop.body
    by_cases h : low < high
    · simp only [h, ite_true]
      step as ⟨i, hi⟩
      step as ⟨i1, hi1⟩
      step as ⟨middle, hm⟩
      have hlt : middle.val < entries.val.length := by scalar_tac
      step as ⟨e, he⟩
      have hkey : e.key.val = entries.val[middle.val].key.val := by simp [he]
      by_cases hk : e.key < key
      · simp only [hk, ite_true]
        step as ⟨low1, hl⟩
        refine ⟨by scalar_tac, h2, ?_, h4, by scalar_tac⟩
        intro i hi' hil
        have := mono i middle.val hi' hlt (by scalar_tac)
        scalar_tac
      · simp only [hk, ite_false, spec_ok]
        refine ⟨by scalar_tac, by scalar_tac, h3, ?_, by scalar_tac⟩
        intro i hi' hil
        have := mono middle.val i hlt hi' hil
        scalar_tac
    · simp only [h, ite_false, spec_ok]
      have hEq : low.val = high.val := by scalar_tac
      refine ⟨entries.val.take low.val, entries.val.drop low.val, by simp, by simp; omega, ?_, ?_⟩
      · intro e he
        obtain ⟨i, hi, rfl⟩ := List.getElem_of_mem he
        simp only [List.length_take] at hi
        simp only [List.getElem_take]
        exact h3 i (by omega) (by omega)
      · intro e he
        obtain ⟨i, hi, rfl⟩ := List.getElem_of_mem he
        simp only [List.length_drop] at hi
        simp only [List.getElem_drop]
        exact h4 _ (by omega) (by omega)
  · refine ⟨by simp, by simp, ?_, ?_⟩ <;> intro i h h' <;> simp at h' <;> omega

/-! ## What a table has, taken apart at a place -/

theorem same_list (t : Table T) : (alloc.vec.Vec.deref t.entries).val = t.entries.val := by
  simp [alloc.vec.Vec.deref, alloc.vec.Vec.val]

theorem Table.Ordered.sorted {t : Table T} (ordered : t.Ordered) :
    ((alloc.vec.Vec.deref t.entries).val.map (fun e => e.key.val)).Pairwise (· ≤ ·) := by
  rw [same_list]
  exact List.Pairwise.imp (fun h => Nat.le_of_lt h) ordered

theorem put_at (a b : List (Entry T)) (x : Entry T) :
    (a ++ b).insertIdx a.length x = a ++ x :: b := by
  induction a with
  | nil => simp
  | cons y a ih => simp [ih]

theorem taken_at (a b : List (Entry T)) (x : Entry T) :
    (a ++ x :: b).eraseIdx a.length = a ++ b := by
  induction a with
  | nil => simp
  | cons y a ih => simp [ih]

@[step]
theorem remove_spec {T : Type} (A : Type) (v : alloc.vec.Vec T) (i : Usize)
    (there : i.val < v.length) :
    alloc.vec.Vec.remove A v i ⦃ x v' => x = v.val[i.val] ∧ v'.val = v.val.eraseIdx i.val ⦄ := by
  have : v.val[i.val]? = some v.val[i.val] := List.getElem?_eq_getElem there
  simp [alloc.vec.Vec.remove, this]

theorem has_append (a b : List (Entry T)) (k : Nat) (above : ∀ e ∈ a, e.key.val ≠ k) :
    (a ++ b).find? (fun e => e.key.val = k) = b.find? (fun e => e.key.val = k) := by
  have : a.find? (fun e => decide (e.key.val = k)) = none := by
    rw [List.find?_eq_none]; intro e he; simpa using above e he
  rw [List.find?_append, this]; rfl

/-- Nothing beyond the place of a key has it, but the entry at the place itself. -/
theorem none_beyond (b : List (Entry T)) (k : Nat) (above : ∀ e ∈ b, k < e.key.val) :
    b.find? (fun e => e.key.val = k) = none := by
  rw [List.find?_eq_none]; intro e he; have := above e he; simp; omega

/-- A key either has an entry, which parts the table, or none, and then there is a gap for it. -/
theorem Table.parted (t : Table T) (ordered : t.Ordered) (key : U128) (a b : List (Entry T))
    (whole : t.entries.val = a ++ b) (low : ∀ e ∈ a, e.key.val < key.val)
    (high : ∀ e ∈ b, key.val ≤ e.key.val) :
    (∃ e c, b = e :: c ∧ e.key = key ∧ t.has key.val = some e.value ∧
      ∀ x ∈ c, key.val < x.key.val) ∨
    ((∀ e ∈ b, key.val < e.key.val) ∧ t.has key.val = none) := by
  have before : ∀ e ∈ a, e.key.val ≠ key.val := fun e he => Nat.ne_of_lt (low e he)
  unfold Table.Ordered Table.keys at ordered
  rw [whole, List.map_append, List.pairwise_append] at ordered
  cases b with
  | nil =>
    right; refine ⟨by simp, ?_⟩
    unfold Table.has; rw [whole, has_append a [] _ before]; rfl
  | cons e c =>
    have after : ∀ x ∈ c, e.key.val < x.key.val := by
      have := ordered.2.1
      simp only [List.map_cons, List.pairwise_cons] at this
      intro x hx; exact this.1 _ (List.mem_map_of_mem hx)
    have first := high e (by simp)
    by_cases h : e.key.val = key.val
    · left
      refine ⟨e, c, rfl, UScalar.eq_of_val_eq h, ?_, fun x hx => by have := after x hx; omega⟩
      unfold Table.has; rw [whole, has_append a _ _ before]; simp [h]
    · right
      have beyond : ∀ x ∈ e :: c, key.val < x.key.val := by
        intro x hx
        rcases List.mem_cons.mp hx with rfl | hx
        · omega
        · have := after x hx; omega
      refine ⟨beyond, ?_⟩
      unfold Table.has; rw [whole, has_append a _ _ before, none_beyond _ _ beyond]; rfl

/-- The place of a key, if there is one. -/
theorem Table.place_spec (t : Table T) (ordered : t.Ordered) (key : U128) :
    t.place key ⦃ found => match found with
      | none => t.has key.val = none
      | some place => ∃ a e c, t.entries.val = a ++ e :: c ∧ place.val = a.length ∧ e.key = key ∧
          t.has key.val = some e.value ∧ (∀ x ∈ a, x.key.val < key.val) ∧
          ∀ x ∈ c, key.val < x.key.val ⦄ := by
  unfold Table.place
  apply spec_bind (below_spec _ key ordered.sorted)
  rintro place ⟨a, b, whole, at_, low, high⟩
  rw [same_list] at whole
  rcases t.parted ordered key a b whole low high with ⟨e, c, rfl, hk, has, beyond⟩ | ⟨beyond, has⟩
  · have hlt : place < alloc.vec.Vec.len t.entries := by simp [whole, at_]
    simp only [hlt, ite_true]
    step as ⟨x, hx⟩
    have : x = e := by simp [hx, whole, at_]
    subst this
    simp only [hk, ite_true, spec_ok]
    exact ⟨a, x, c, whole, at_, hk, has, low, beyond⟩
  · by_cases hlt : place < alloc.vec.Vec.len t.entries
    · simp only [hlt, ite_true]
      step as ⟨x, hx⟩
      have mem : x ∈ b := by
        have hl : place.val < (a ++ b).length := by rw [← whole]; scalar_tac
        have : x = (a ++ b)[place.val] := by simp [hx, whole]
        rw [this, List.getElem_append_right (by omega)]
        exact List.getElem_mem _
      have := beyond x mem
      have ne : ¬ x.key = key := by intro h; rw [h] at this; omega
      simp only [ne, ite_false, spec_ok]
      exact has
    · simp only [hlt, ite_false, spec_ok]; exact has

/-! ## The theorems

Each says that the function always answers, which in Rust means that it ends and does not panic, and what
the table has afterwards for every key. -/

theorem new_is_empty : NewIsEmpty T :=
  ⟨_, rfl, by simp [Table.Ordered, Table.keys], by simp [Table.has]⟩

theorem get_gives_what_is_there : GetGivesWhatIsThere T := by
  intro t ordered key
  unfold Table.get
  apply spec_bind (t.place_spec ordered key)
  rintro (_ | place) h
  · simp only [spec_ok]; exact h.symm
  · obtain ⟨a, e, c, whole, at_, -, has, -⟩ := h
    have hlt : place.val < t.entries.length := by simp [whole, at_]
    simp only []
    step as ⟨x, hx⟩
    simp [has, hx, whole, at_]

/-- What two tables have elsewhere is the same, when they differ in the entries of one key. -/
theorem elsewhere (t t' : Table T) (a old new c : List (Entry T)) (key : U128)
    (whole : t.entries.val = a ++ (old ++ c)) (whole' : t'.entries.val = a ++ (new ++ c))
    (own : ∀ e ∈ old, e.key = key) (own' : ∀ e ∈ new, e.key = key) (k : Nat) (h : k ≠ key.val) :
    t'.has k = t.has k := by
  have skip : ∀ l : List (Entry T), (∀ e ∈ l, e.key = key) →
      (l ++ c).find? (fun e => e.key.val = k) = c.find? (fun e => e.key.val = k) := by
    intro l hl
    exact has_append l c k (fun e he => by rw [hl e he]; exact fun x => h x.symm)
  unfold Table.has
  have parts : ∀ l, (a ++ l).find? (fun e => decide (e.key.val = k)) =
      (a.find? (fun e => decide (e.key.val = k))).or (l.find? (fun e => decide (e.key.val = k))) :=
    fun l => List.find?_append
  rw [whole, whole', parts, parts, skip _ own, skip _ own']

theorem in_order (a c : List (Entry T)) (x : Entry T)
    (whole : ((a ++ c).map (fun e => e.key.val)).Pairwise (· < ·))
    (low : ∀ e ∈ a, e.key.val < x.key.val) (high : ∀ e ∈ c, x.key.val < e.key.val) :
    ((a ++ x :: c).map (fun e => e.key.val)).Pairwise (· < ·) := by
  simp only [List.map_append, List.map_cons, List.pairwise_append, List.pairwise_cons,
    List.mem_map, List.mem_cons] at whole ⊢
  refine ⟨whole.1, ⟨?_, whole.2.1⟩, ?_⟩
  · rintro _ ⟨e, he, rfl⟩; exact high e he
  · rintro _ ⟨e, he, rfl⟩ _ (rfl | ⟨e', he', rfl⟩)
    · exact low e he
    · exact whole.2.2 _ ⟨e, he, rfl⟩ _ ⟨e', he', rfl⟩

theorem insert_changes_one_key : InsertChangesOneKey T := by
  intro t ordered key value room
  unfold Table.insert
  apply spec_bind (below_spec _ key ordered.sorted)
  rintro place ⟨a, b, whole, at_, low, high⟩
  rw [same_list] at whole
  -- With the old entry of the key out of the way, if there was one, there is a gap for the new one.
  have finish : ∀ (old c : List (Entry T)) (v : alloc.vec.Vec (Entry T)) (before : Option T),
      b = old ++ c → (∀ e ∈ old, e.key = key) → (∀ e ∈ c, key.val < e.key.val) →
      v.val = a ++ c → before = t.has key.val →
      (do let v1 ← alloc.vec.Vec.insert v place ({ key, value } : Entry T)
          ok (before, ({ entries := v1 } : Table T))) ⦃ (before, t') =>
        before = t.has key.val ∧ t'.Ordered ∧
        ∀ k, t'.has k = if k = key.val then some value else t.has k ⦄ := by
    intro old c v before hb own beyond hv hbefore
    have total : t.entries.val.length = a.length + (old.length + c.length) := by simp [whole, hb]
    have fits : v.val.length = a.length + c.length := by simp [hv]
    step as ⟨v1, hv1⟩
    have whole' : v1.val = a ++ ([({ key, value } : Entry T)] ++ c) := by
      rw [hv1, hv, at_]; exact put_at a c _
    refine ⟨hbefore, ?_, fun k => ?_⟩
    · have := ordered
      unfold Table.Ordered Table.keys at this ⊢
      simp only [whole']
      refine in_order a c _ ?_ low beyond
      rw [whole, hb] at this
      exact List.Pairwise.sublist (List.Sublist.map _ (by simp)) this
    · split
      · next h =>
        unfold Table.has
        simp only [whole', h]
        rw [has_append a _ _ (fun x hx => Nat.ne_of_lt (low x hx))]
        simp
      · next h =>
        exact elsewhere t _ a old _ c key (by rw [whole, hb]) whole' own (by simp) k h
  rcases t.parted ordered key a b whole low high with ⟨e, c, rfl, hk, has, beyond⟩ | ⟨beyond, has⟩
  · have hlt : place < alloc.vec.Vec.len t.entries := by simp [whole, at_]
    simp only [hlt, ite_true]
    step as ⟨x, hx⟩
    have : x = e := by simp [hx, whole, at_]
    subst this
    simp only [hk, ite_true]
    step as ⟨y, hy, hv⟩
    obtain ⟨y, v⟩ := y
    simp only [uncurry_apply_pair, bind_ok] at hy hv ⊢
    exact finish [x] c v (some y.value) rfl (by simpa using hk) beyond (by rw [hv, whole, at_, taken_at])
      (by simp [hy, whole, at_, has])
  · by_cases hlt : place < alloc.vec.Vec.len t.entries
    · simp only [hlt, ite_true]
      step as ⟨x, hx⟩
      have mem : x ∈ b := by
        have hl : place.val < (a ++ b).length := by rw [← whole]; scalar_tac
        have : x = (a ++ b)[place.val] := by simp [hx, whole]
        rw [this, List.getElem_append_right (by omega)]
        exact List.getElem_mem _
      have := beyond x mem
      have ne : ¬ x.key = key := by intro h; rw [h] at this; omega
      simp only [ne, ite_false, bind_ok, uncurry_apply_pair]
      exact finish [] b _ _ rfl (by simp) beyond whole has.symm
    · simp only [hlt, ite_false, bind_ok, uncurry_apply_pair]
      exact finish [] b _ _ rfl (by simp) beyond whole has.symm

theorem remove_changes_one_key : RemoveChangesOneKey T := by
  intro t ordered key
  unfold Table.remove
  apply spec_bind (t.place_spec ordered key)
  rintro (_ | place) h
  · simp only [spec_ok_pair]
    refine ⟨h.symm, ordered, fun k => ?_⟩
    split
    · next hk => rw [hk]; exact h
    · rfl
  · obtain ⟨a, e, c, whole, at_, hk, has, low, high⟩ := h
    have hlt : place.val < t.entries.length := by simp [whole, at_]
    simp only []
    step as ⟨x, v, hx, hv⟩
    have whole' : v.val = a ++ ([] ++ c) := by rw [hv, whole, at_, taken_at]; rfl
    refine ⟨by simp [hx, whole, at_, has], ?_, fun k => ?_⟩
    · have := ordered
      unfold Table.Ordered Table.keys at this ⊢
      simp only [whole']
      rw [whole] at this
      exact List.Pairwise.sublist (List.Sublist.map _ (by simp)) this
    · split
      · next h =>
        unfold Table.has
        simp only [whole', h, List.nil_append]
        rw [has_append a c _ (fun x hx => Nat.ne_of_lt (low x hx)), none_beyond c _ high]; rfl
      · next h => exact elsewhere t _ a [e] _ c key whole whole' (by simpa using hk) (by simp) k h

theorem get_mut_changes_one_key : GetMutChangesOneKey T := by
  intro t ordered key
  unfold Table.get_mut
  apply spec_bind (t.place_spec ordered key)
  rintro (_ | place) h
  · have h : t.has key.val = none := h
    simp [h]
  · obtain ⟨a, e, c, whole, at_, hk, has, low, high⟩ := h
    have hlt : place.val < t.entries.length := by simp [whole, at_]
    simp only []
    step as ⟨x, back, hx, hback⟩
    have : x = e := by simp [hx, whole, at_]
    subst this
    refine ⟨has.symm, fun value _ => ?_, fun none => by rw [has] at none; cases none⟩
    have whole' : (back { x with value := value }).val =
        a ++ ([({ x with value := value } : Entry T)] ++ c) := by
      simp [hback, whole, at_]
    refine ⟨?_, fun k => ?_⟩
    · have := ordered
      unfold Table.Ordered Table.keys at this ⊢
      simp only [whole']
      rw [whole] at this
      simpa using this
    · split
      · next h =>
        unfold Table.has
        simp only [whole', h]
        rw [has_append a _ _ (fun x hx => Nat.ne_of_lt (low x hx))]
        simp [hk]
      · next h =>
        exact elsewhere t _ a [x] _ c key whole whole' (by simpa using hk) (by simpa using hk) k h

theorem at_goes_through_all : AtGoesThroughAll T := by
  intro t place
  unfold Table.at
  by_cases hlt : place < alloc.vec.Vec.len t.entries
  · simp only [hlt, ite_true]
    have : place.val < t.entries.length := by scalar_tac
    step as ⟨x, hx⟩
    simp [hx, this]
  · simp only [hlt, ite_false, spec_ok]
    have : t.entries.val.length ≤ place.val := by scalar_tac
    simp [this]

/-- What an entry says is what the table has for its key. -/
theorem Table.Ordered.has_entry {t : Table T} (ordered : t.Ordered) (e : Entry T)
    (h : e ∈ t.entries.val) : t.has e.key.val = some e.value := by
  obtain ⟨a, c, whole⟩ := List.append_of_mem h
  have := ordered
  unfold Table.Ordered Table.keys at this
  rw [whole] at this
  simp only [List.map_append, List.map_cons, List.pairwise_append, List.mem_map, List.mem_cons] at this
  unfold Table.has
  rw [whole, has_append a _ _ ?_]
  · simp
  · intro x hx
    exact Nat.ne_of_lt (this.2.2 _ ⟨x, hx, rfl⟩ _ (Or.inl rfl))

/-- And what the table has is an entry. -/
theorem Table.entry_of_has {t : Table T} {k : Nat} {value : T} (h : t.has k = some value) :
    ∃ e ∈ t.entries.val, e.key.val = k ∧ e.value = value := by
  unfold Table.has at h
  obtain ⟨e, he, rfl⟩ := Option.map_eq_some_iff.mp h
  exact ⟨e, List.mem_of_find?_eq_some he, by simpa using List.find?_some he, rfl⟩

theorem before_is_next_to_it : BeforeIsNextToIt T := by
  intro t ordered key
  unfold Table.before
  apply spec_bind (below_spec _ key ordered.sorted)
  rintro place ⟨a, b, whole, at_, low, high⟩
  rw [same_list] at whole
  by_cases h : place = 0#usize
  · simp only [h, ite_true, spec_ok]
    have : a = [] := by
      have : place.val = 0 := by rw [h]; rfl
      exact List.eq_nil_of_length_eq_zero (by omega)
    subst this
    intro k hk
    cases found : t.has k with
    | none => rfl
    | some value =>
      obtain ⟨e, he, rfl, -⟩ := Table.entry_of_has found
      rw [whole] at he
      have := high e (by simpa using he)
      omega
  · simp only [h, ite_false]
    have : place.val ≠ 0 := by intro x; exact h (UScalar.eq_of_val_eq x)
    have fits : place.val ≤ t.entries.length := by simp [whole, at_]
    step as ⟨i, hi⟩
    step as ⟨e, he⟩
    obtain ⟨a', x, rfl⟩ : ∃ a' x, a = a' ++ [x] := by
      rcases List.eq_nil_or_concat a with rfl | ⟨a', x, rfl⟩
      · simp at at_; omega
      · exact ⟨a', x, by simp⟩
    have : e = x := by
      have : i.val = a'.length := by simp at at_; omega
      simp [he, whole, this]
    subst this
    refine ⟨low e (by simp), ordered.has_entry e (by simp [whole]), ?_⟩
    intro k above below
    cases found : t.has k with
    | none => rfl
    | some value =>
      obtain ⟨y, hy, rfl, -⟩ := Table.entry_of_has found
      have := ordered
      unfold Table.Ordered Table.keys at this
      rw [whole] at hy this
      simp only [List.map_append, List.pairwise_append, List.mem_map, List.mem_append,
        List.mem_singleton] at hy this
      rcases hy with (hy | rfl) | hy
      · have := this.1.2.2 _ ⟨y, hy, rfl⟩ _ ⟨e, by simp, rfl⟩; omega
      · omega
      · have := high y hy; omega

theorem len_counts_all : LenCountsAll T := by
  intro t
  simp [Table.len, Table.keys]

/-! ## For those who use a table -/

/-- What always answers, answers something. -/
theorem answer {α : Type} {m : Result α} {p : α → Prop} (h : m ⦃ r => p r ⦄) :
    ∃ x, m = ok x ∧ p x := by
  induction m using Result.cases with
  | ret r => exact ⟨r, rfl, (spec_ok r).mp h⟩
  | vis e k => exact ((spec_vis e k).mp h).elim
  | div => exact (spec_div.mp h).elim

theorem has_iff_key {t : Table T} {k : Nat} : k ∈ t.keys ↔ t.has k ≠ none := by
  simp only [Table.keys, Table.has, List.mem_map, ne_eq, Option.map_eq_none_iff,
    List.find?_eq_none, not_forall, decide_eq_true_eq, not_not, exists_prop]

/-- A table whose keys are all in a list has no more entries than that. -/
theorem no_more_than {t : Table T} (ordered : t.Ordered) (keys : List Nat)
    (mine : ∀ k, t.has k ≠ none → k ∈ keys) : t.entries.length ≤ keys.length := by
  have nodup : t.keys.Nodup := List.Pairwise.imp (fun h => Nat.ne_of_lt h) ordered
  have := (List.subperm_of_subset nodup fun k hk => mine k (has_iff_key.mp hk)).length_le
  simpa [Table.keys] using this

/-- One key more is at most one entry more. -/
theorem one_more {t t' : Table T} (ordered : t'.Ordered) (key : Nat)
    (mine : ∀ k, t'.has k ≠ none → k = key ∨ t.has k ≠ none) :
    t'.entries.length ≤ t.entries.length + 1 := by
  have := no_more_than ordered (key :: t.keys) fun k hk => by
    rcases mine k hk with rfl | h
    · simp
    · exact List.mem_cons_of_mem _ (has_iff_key.mpr h)
  simpa [Table.keys] using this

/-- What has no other key has no more entries. -/
theorem fewer {t t' : Table T} (ordered : t'.Ordered)
    (mine : ∀ k, t'.has k ≠ none → t.has k ≠ none) : t'.entries.length ≤ t.entries.length := by
  have := no_more_than ordered t.keys fun k hk => has_iff_key.mpr (mine k hk)
  simpa [Table.keys] using this

end rules.table
