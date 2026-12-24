import Proofs.Table
import Claims.Within
open Aeneas Aeneas.Std Result WP

namespace rules.within
open rules.handles (Birth)
open rules.table (Entry Table answer has_iff_key no_more_than below_spec put_at taken_at remove_spec)

/-! ## Each holder has a key of its own -/

/-- The key of a holder, as a number. -/
def Holder.num : Holder → Nat
  | .Member birth => birth.val
  | .Other kind birth => (kind.val + 1) * 18446744073709551616 + birth.val

theorem birth_bound (b : Birth) : b.val < 18446744073709551616 := by
  have := b.hBounds
  simpa [UScalarTy.numBits] using this

theorem num_injective {a b : Holder} (h : a.num = b.num) : a = b := by
  cases a with
  | Member x =>
    cases b with
    | Member y => rw [UScalar.eq_of_val_eq (show x.val = y.val from h)]
    | Other k y => have := birth_bound x; simp only [Holder.num] at h; omega
  | Other j x =>
    cases b with
    | Member y => have := birth_bound y; simp only [Holder.num] at h; omega
    | Other k y =>
      have := birth_bound x
      have := birth_bound y
      simp only [Holder.num] at h
      have hk : j.val = k.val := by omega
      have hb : x.val = y.val := by omega
      rw [UScalar.eq_of_val_eq hk, UScalar.eq_of_val_eq hb]

@[step]
theorem birth_key_spec (birth : Birth) : birth.key ⦃ k => k.val = birth.val ⦄ := by
  simp only [handles.Birth.key, spec_ok]
  exact UScalar.cast_val_mod_pow_greater_numBits_eq .U128 birth (by simp)

@[step]
theorem births_spec : BIRTHS ⦃ n => n.val = 18446744073709551616 ⦄ := by
  unfold BIRTHS
  step as ⟨n, hn⟩
  simp [hn, Nat.shiftLeft_eq, U128.size, U128.numBits, UScalarTy.numBits]

@[step]
theorem holder_key_spec (h : Holder) : h.key ⦃ k => k.val = h.num ⦄ := by
  unfold Holder.key
  cases h with
  | Member birth => exact birth_key_spec birth
  | Other kind birth =>
    have hk : kind.val < 256 := by have := kind.hBounds; simpa [UScalarTy.numBits] using this
    have hb := birth_bound birth
    simp only []
    step as ⟨i, hi⟩
    step as ⟨i1, hi1⟩
    step as ⟨i2, hi2⟩
    step as ⟨i3, hi3⟩
    step as ⟨i4, hi4⟩
    step as ⟨i5, hi5⟩
    have : i.val = kind.val := by
      rw [hi]; exact UScalar.cast_val_mod_pow_greater_numBits_eq .U128 kind (by simp)
    simp only [Holder.num]
    rw [hi5, hi3, hi2, hi4, hi1, this]

/-! ## Nobody is with themselves

From a member it goes to their holder, to the holder of that one, and so on. This always ends, and that
is why nobody comes to themselves. -/

inductive Ends (holder : Birth → Option Holder) : Birth → Prop where
  | nowhere {a : Birth} : holder a = none → Ends holder a
  | other {a : Birth} {kind : U8} {b : Birth} : holder a = some (.Other kind b) → Ends holder a
  | over {a c : Birth} : holder a = some (.Member c) → Ends holder c → Ends holder a

variable {holder : Birth → Option Holder}

theorem Leads.trans {a b c : Birth} (h : Leads holder a b) (h' : Leads holder b c) : Leads holder a c := by
  induction h with
  | here => exact h'
  | over at_ _ ih => exact .over at_ (ih h')

theorem Leads.next {a b c : Birth} (h : Leads holder a b) (at_ : holder b = some (.Member c)) :
    Leads holder a c := h.trans (.over at_ (.here c))

/-- Who is with somebody does not come back to themselves. -/
theorem Ends.no_circle {a : Birth} (ends : Ends holder a) :
    ∀ c, holder a = some (.Member c) → ¬ Leads holder c a := by
  induction ends with
  | nowhere h => intro c h'; rw [h] at h'; cases h'
  | other h => intro c h'; rw [h] at h'; cases h'
  | @over a d at_ _ ih =>
    intro c h' leads
    rw [at_] at h'
    cases h'
    cases leads with
    | here => exact ih _ at_ (.here _)
    | over next rest => exact ih _ next (rest.next at_)

/-- Whoever does not come over `m` ends as before, wherever `m` goes. -/
theorem Ends.past {m : Birth} {goal : Option Holder} {a : Birth} (ends : Ends holder a)
    (not : ¬ Leads holder a m) : Ends (fun x => if x = m then goal else holder x) a := by
  induction ends with
  | @nowhere a h =>
    have : a ≠ m := by rintro rfl; exact not (.here _)
    exact .nowhere (by simp [this, h])
  | @other a kind b h =>
    have : a ≠ m := by rintro rfl; exact not (.here _)
    exact .other (kind := kind) (b := b) (by simp [this, h])
  | @over a c at_ _ ih =>
    have : a ≠ m := by rintro rfl; exact not (.here _)
    exact .over (c := c) (by simp [this, at_]) (ih fun h => not (.over at_ h))

/-- When `m` moves to who does not come over `m`, everybody still ends. -/
theorem ends_after {m : Birth} {goal : Option Holder} (ends : ∀ a, Ends holder a)
    (free : ∀ c, goal = some (.Member c) → ¬ Leads holder c m) :
    ∀ a, Ends (fun x => if x = m then goal else holder x) a := by
  have own : Ends (fun x => if x = m then goal else holder x) m := by
    match goal, free with
    | none, _ => exact .nowhere (by simp)
    | some (.Other kind b), _ => exact .other (kind := kind) (b := b) (by simp)
    | some (.Member c), free => exact .over (c := c) (by simp) ((ends c).past (free c rfl))
  intro a
  induction ends a with
  | @nowhere a h =>
    by_cases x : a = m
    · subst x; exact own
    · exact .nowhere (by simp [x, h])
  | @other a kind b h =>
    by_cases x : a = m
    · subst x; exact own
    · exact .other (kind := kind) (b := b) (by simp [x, h])
  | @over a c at_ _ ih =>
    by_cases x : a = m
    · subst x; exact own
    · exact .over (c := c) (by simp [x, at_]) ih

/-! ## The seats -/

abbrev Seat := Entry Birth

/-- Those on these seats whose holder has this key, in their order. -/
def sit (seats : List Seat) (key : Nat) : List Birth :=
  (seats.filter (fun s => s.key.val = key)).map (·.value)

theorem mem_sit {seats : List Seat} {key : Nat} {m : Birth} :
    m ∈ sit seats key ↔ ∃ s ∈ seats, s.value = m ∧ s.key.val = key := by
  simp only [sit, List.mem_map, List.mem_filter, decide_eq_true_eq]
  constructor
  · rintro ⟨s, ⟨h1, h2⟩, h3⟩; exact ⟨s, h1, h3, h2⟩
  · rintro ⟨s, h1, h3, h2⟩; exact ⟨s, ⟨h1, h2⟩, h3⟩

theorem sit_append (a b : List Seat) (key : Nat) : sit (a ++ b) key = sit a key ++ sit b key := by
  simp [sit]

theorem sit_cons (s : Seat) (b : List Seat) (key : Nat) :
    sit (s :: b) key = if s.key.val = key then s.value :: sit b key else sit b key := by
  unfold sit; rw [List.filter_cons]; split <;> simp_all

theorem sit_nobody {seats : List Seat} {key : Nat} (other : ∀ s ∈ seats, s.key.val ≠ key) :
    sit seats key = [] := by
  unfold sit; rw [List.filter_eq_nil_iff.mpr]; · rfl
  intro s hs; simpa using other s hs

/-- A new seat before all that have its key: whoever sits there is the first of them. -/
theorem sit_first {a b : List Seat} {s : Seat} (low : ∀ x ∈ a, x.key.val < s.key.val) (key : Nat) :
    sit (a ++ s :: b) key = if key = s.key.val then s.value :: sit (a ++ b) key else sit (a ++ b) key := by
  rw [sit_append, sit_append, sit_cons]
  by_cases h : key = s.key.val
  · subst h
    rw [sit_nobody (seats := a) fun x hx => Nat.ne_of_lt (low x hx)]
    simp
  · have : ¬ s.key.val = key := fun x => h x.symm
    simp [h, this]

/-- A seat goes: whoever sat there is on no list, and the others are where they were. -/
theorem sit_without {a b : List Seat} {s : Seat} (once : ((a ++ s :: b).map (·.value)).Nodup) (key : Nat) :
    sit (a ++ b) key = (sit (a ++ s :: b) key).filter (· ≠ s.value) := by
  have not : ∀ l : List Seat, (∀ x ∈ l, x.value ≠ s.value) →
      (sit l key).filter (· ≠ s.value) = sit l key := by
    intro l hl
    rw [List.filter_eq_self]
    intro m hm
    obtain ⟨x, hx, rfl, -⟩ := mem_sit.mp hm
    simpa using hl x hx
  rw [List.map_append, List.map_cons, List.nodup_append] at once
  obtain ⟨-, right, apart⟩ := once
  rw [List.nodup_cons] at right
  have ha : ∀ x ∈ a, x.value ≠ s.value := fun x hx =>
    apart _ (List.mem_map_of_mem hx) _ (by simp)
  have hb : ∀ x ∈ b, x.value ≠ s.value := fun x hx h =>
    right.1 (h ▸ List.mem_map_of_mem hx)
  rw [sit_append, sit_append, List.filter_append, not a ha, sit_cons]
  split
  · rw [List.filter_cons]; simp only [ne_eq, not_true_eq_false, decide_false, Bool.false_eq_true, ite_false]
    rw [← not b hb]; simp
  · rw [not b hb]

/-! ## What always holds -/

def Within.hold (w : Within) (m : Birth) : Option Holder := w.holders.has m.val

def Within.list (w : Within) (h : Holder) : List Birth := sit w.seats.val h.num

structure Good (w : Within) (most : Nat) : Prop where
  ordered : w.holders.Ordered
  /-- Every key of the table is the number of a member. -/
  births : ∀ k ∈ w.holders.keys, ∃ m : Birth, m.val = k
  sorted : (w.seats.val.map (fun s => s.key.val)).Pairwise (· ≤ ·)
  once : (w.seats.val.map (·.value)).Nodup
  seated : ∀ m key, m ∈ sit w.seats.val key ↔ ∃ h, w.hold m = some h ∧ h.num = key
  ends : ∀ m, Ends w.hold m
  fits : w.holders.entries.length ≤ most

theorem Good.on_list {w : Within} {most : Nat} (good : Good w most) (m : Birth) (h : Holder) :
    m ∈ w.list h ↔ w.hold m = some h := by
  unfold Within.list
  rw [good.seated]
  constructor
  · rintro ⟨h', at_, same⟩; rw [at_, num_injective same]
  · intro at_; exact ⟨h, at_, rfl⟩

theorem Good.all {w : Within} {most : Nat} (good : Good w most) (m : Birth) :
    m ∈ w.seats.val.map (·.value) ↔ w.hold m ≠ none := by
  constructor
  · intro hm
    obtain ⟨s, hs, rfl⟩ := List.mem_map.mp hm
    obtain ⟨h, at_, -⟩ := (good.seated s.value s.key.val).mp (mem_sit.mpr ⟨s, hs, rfl, rfl⟩)
    rw [at_]; simp
  · intro hm
    obtain ⟨h, at_⟩ := Option.ne_none_iff_exists'.mp hm
    obtain ⟨s, hs, rfl, -⟩ := mem_sit.mp ((good.seated m h.num).mpr ⟨h, at_, rfl⟩)
    exact List.mem_map_of_mem hs

/-- There are as many seats as members with a holder. -/
theorem Good.as_many {w : Within} {most : Nat} (good : Good w most) :
    w.seats.val.length = w.holders.entries.val.length := by
  have keys : w.holders.keys.Nodup := List.Pairwise.imp (fun h => Nat.ne_of_lt h) good.ordered
  have seats : (w.seats.val.map (fun s => s.value.val)).Nodup := by
    have := good.once
    rw [List.Nodup, List.pairwise_map] at this ⊢
    exact this.imp fun ne h => ne (UScalar.eq_of_val_eq h)
  have := ((List.perm_ext_iff_of_nodup seats keys).mpr fun k => ?_).length_eq
  · simpa [Table.keys] using this
  · constructor
    · intro hk
      obtain ⟨s, hs, rfl⟩ := List.mem_map.mp hk
      exact has_iff_key.mpr ((good.all s.value).mp (List.mem_map_of_mem hs))
    · intro hk
      obtain ⟨m, rfl⟩ := good.births k hk
      obtain ⟨s, hs, h⟩ := List.mem_map.mp ((good.all m).mpr (has_iff_key.mp hk))
      exact List.mem_map.mpr ⟨s, hs, by rw [h]⟩

/-! ## The questions -/

theorem same_seats (v : alloc.vec.Vec Seat) : (alloc.vec.Vec.deref v).val = v.val := by
  simp [alloc.vec.Vec.deref, alloc.vec.Vec.val]

/-- Where the seats of a holder begin. -/
theorem begin_spec {v : alloc.vec.Vec Seat} (sorted : (v.val.map (fun s => s.key.val)).Pairwise (· ≤ ·))
    (key : U128) : table.below (alloc.vec.Vec.deref v) key ⦃ place => ∃ a b, v.val = a ++ b ∧
      place.val = a.length ∧ (∀ s ∈ a, s.key.val < key.val) ∧ (∀ s ∈ b, key.val ≤ s.key.val) ∧
      (b.map (fun s => s.key.val)).Pairwise (· ≤ ·) ⦄ := by
  apply spec_mono (below_spec _ key (by rw [same_seats]; exact sorted))
  rintro place ⟨a, b, whole, at_, low, high⟩
  rw [same_seats] at whole
  refine ⟨a, b, whole, at_, low, high, ?_⟩
  rw [whole, List.map_append, List.pairwise_append] at sorted
  exact sorted.2.1

theorem holder_is {w : Within} (ordered : w.holders.Ordered) (m : Birth) :
    w.holder m = ok (w.hold m) := by
  have : w.holder m ⦃ found => found = w.hold m ⦄ := by
    unfold Within.holder
    step as ⟨k, hk⟩
    apply spec_bind (table.get_gives_what_is_there _ ordered k)
    rintro found hf
    rw [hk] at hf
    cases found <;> simp [Within.hold, ← hf]
  obtain ⟨found, h1, h2⟩ := answer this
  rw [h1, h2]

/-- The seats of a holder are one after the other. -/
theorem members_loop_spec (v : alloc.vec.Vec Seat) (key : U128) (a b : List Seat) (whole : v.val = a ++ b)
    (high : ∀ s ∈ b, key.val ≤ s.key.val) (sorted : (b.map (fun s => s.key.val)).Pairwise (· ≤ ·))
    (first : Usize) (at_ : first.val = a.length) :
    Within.members_loop v key first ⦃ last => ∃ c d, b = c ++ d ∧ last.val = a.length + c.length ∧
      (∀ s ∈ c, s.key.val = key.val) ∧ ∀ s ∈ d, s.key.val ≠ key.val ⦄ := by
  unfold Within.members_loop
  apply loop.spec_decr_nat (measure := fun last : Usize => v.val.length - last.val)
    (inv := fun last : Usize => ∃ c d, b = c ++ d ∧ last.val = a.length + c.length ∧
      ∀ s ∈ c, s.key.val = key.val)
  · rintro last ⟨c, d, hb, hlast, own⟩
    unfold Within.members_loop.body
    have total : v.val.length = a.length + (c.length + d.length) := by simp [whole, hb]
    cases d with
    | nil =>
      have : ¬ last < alloc.vec.Vec.len v := by simp at total; scalar_tac
      simp only [this, ite_false, spec_ok]
      exact ⟨c, [], hb, hlast, own, by simp⟩
    | cons s d =>
      have : last < alloc.vec.Vec.len v := by simp at total; scalar_tac
      simp only [this, ite_true]
      step as ⟨x, hx⟩
      have : x = s := by
        obtain ⟨l, hl⟩ : ∃ l, l = a ++ c := ⟨_, rfl⟩
        have whole' : v.val = l ++ s :: d := by rw [whole, hb, hl]; simp
        have at' : last.val = l.length := by rw [hlast, hl, List.length_append]
        simp [hx, whole', at']
      subst this
      by_cases same : x.key = key
      · simp only [same, ite_true]
        step as ⟨next, hnext⟩
        refine ⟨⟨c ++ [x], d, by simp [hb], by simp [hnext, hlast]; omega, ?_⟩, by
          simp at total; omega⟩
        intro s hs
        rcases List.mem_append.mp hs with hs | hs
        · exact own s hs
        · simp at hs; rw [hs, same]
      · simp only [same, ite_false, spec_ok]
        refine ⟨c, x :: d, hb, hlast, own, fun s hs => ?_⟩
        have hx := high x (by simp [hb])
        have ne : x.key.val ≠ key.val := fun h => same (UScalar.eq_of_val_eq h)
        rcases List.mem_cons.mp hs with rfl | hs
        · exact ne
        · rw [hb, List.map_append, List.pairwise_append] at sorted
          have := (List.pairwise_cons.mp sorted.2.1).1 s.key.val (List.mem_map_of_mem hs)
          dsimp only at this
          omega
  · exact ⟨[], b, rfl, by simp [at_], by simp⟩

theorem members_are {w : Within} (sorted : (w.seats.val.map (fun s => s.key.val)).Pairwise (· ≤ ·))
    (h : Holder) :
    w.members h ⦃ found => found.val.map (·.value) = w.list h ⦄ := by
  unfold Within.members
  step as ⟨key, hkey⟩
  apply spec_bind (begin_spec sorted key)
  rintro first ⟨a, b, whole, at_, low, high, rest⟩
  apply spec_bind (members_loop_spec w.seats key a b whole high rest first at_)
  rintro last ⟨c, d, hb, hlast, own, other⟩
  have total : w.seats.val.length = a.length + (c.length + d.length) := by simp [whole, hb]
  step as ⟨found, hfound⟩
  have : found.val = c := by
    rw [hfound, List.slice, whole, hb, at_, hlast, List.drop_left, Nat.add_sub_cancel_left, List.take_left]
  rw [this, Within.list, whole, hb, sit_append, sit_append, ← hkey,
    sit_nobody fun s hs => Nat.ne_of_lt (low s hs), sit_nobody other, List.nil_append, List.append_nil, sit,
    List.filter_eq_self.mpr (by simpa using own)]

theorem first_is {w : Within} {most : Nat} (good : Good w most) (h : Holder) :
    w.first h = ok (w.list h).head? := by
  have : w.first h ⦃ found => found = (w.list h).head? ⦄ := by
    unfold Within.first
    step as ⟨key, hkey⟩
    apply spec_bind (begin_spec good.sorted key)
    rintro place ⟨a, b, whole, at_, low, high, sorted⟩
    have list : w.list h = sit b key.val := by
      unfold Within.list
      rw [whole, sit_append, ← hkey, sit_nobody fun s hs => Nat.ne_of_lt (low s hs)]
      rfl
    rw [list]
    cases b with
    | nil =>
      have : ¬ place < alloc.vec.Vec.len w.seats := by simp at whole; scalar_tac
      simp only [this, ite_false, spec_ok]
      rfl
    | cons s b =>
      have : place < alloc.vec.Vec.len w.seats := by
        have : w.seats.val.length = a.length + (b.length + 1) := by simp [whole]
        scalar_tac
      simp only [this, ite_true]
      step as ⟨x, hx⟩
      have : x = s := by simp [hx, whole, at_]
      subst this
      by_cases same : x.key = key
      · simp only [same, ite_true, spec_ok, sit_cons]
        rfl
      · have ne : x.key.val ≠ key.val := fun h => same (UScalar.eq_of_val_eq h)
        have := high x (by simp)
        simp only [same, ite_false, spec_ok]
        rw [sit_nobody]
        · rfl
        · intro s hs
          rcases List.mem_cons.mp hs with rfl | hs
          · exact ne
          · have := (List.pairwise_cons.mp sorted).1 s.key.val (List.mem_map_of_mem hs)
            dsimp only at this
            omega
  obtain ⟨found, h1, h2⟩ := answer this
  rw [h1, h2]

theorem leads_is {w : Within} {most : Nat} (good : Good w most) (a b : Birth) :
    w.leads_to a b ⦃ leads => leads = true ↔ Leads w.hold a b ⦄ := by
  unfold Within.leads_to
  have loop_ : ∀ a, Ends w.hold a → w.leads_to_loop b a ⦃ leads => leads = true ↔ Leads w.hold a b ⦄ := by
    intro a ends
    have step_ : ∀ a, w.leads_to_loop b a = if a = b then ok true else
        match w.hold a with
        | some (.Member c) => w.leads_to_loop b c
        | _ => ok false := by
      intro a
      unfold Within.leads_to_loop
      conv_lhs => unfold loop
      unfold Within.leads_to_loop.body
      simp only [handles.Birth.number, bind_ok, holder_is good.ordered]
      by_cases x : a = b
      · simp [x]
      · simp only [x, bne_iff_ne, ne_eq, not_false_eq_true, ite_true, ite_false]
        cases w.hold a with
        | none => simp
        | some h => cases h <;> simp
    have stop : ∀ {a}, a ≠ b → (∀ c, w.hold a ≠ some (.Member c)) → ¬ Leads w.hold a b := by
      intro a ne last leads
      cases leads with
      | here => exact ne rfl
      | over at_ _ => exact last _ at_
    induction ends with
    | @nowhere a h =>
      rw [step_]
      by_cases x : a = b
      · subst x; simp [Leads.here]
      · simp [x, h, stop x]
    | @other a kind c h =>
      rw [step_]
      by_cases x : a = b
      · subst x; simp [Leads.here]
      · simp [x, h, stop x]
    | @over a c at_ _ ih =>
      rw [step_]
      by_cases x : a = b
      · subst x; simp [Leads.here]
      · simp only [x, ite_false, at_]
        apply spec_mono ih
        intro leads h
        rw [h]
        refine ⟨.over at_, fun h => ?_⟩
        cases h with
        | here => exact absurd rfl x
        | over at' rest => rw [at_] at at'; cases at'; exact rest
  exact loop_ a (good.ends a)

/-! ## The steps -/

/-- The seat of a member who is with this holder. -/
theorem seat_spec {w : Within} (sorted : (w.seats.val.map (fun s => s.key.val)).Pairwise (· ≤ ·))
    (m : Birth) (h : Holder) (there : m ∈ sit w.seats.val h.num) :
    w.seat m h ⦃ place => ∃ a s b, w.seats.val = a ++ s :: b ∧ place.val = a.length ∧ s.value = m ⦄ := by
  unfold Within.seat
  step as ⟨key, hkey⟩
  apply spec_bind (begin_spec sorted key)
  rintro first ⟨a, b, whole, at_, low, high, -⟩
  have inb : ∃ s ∈ b, s.value = m := by
    obtain ⟨s, hs, hv, hk⟩ := mem_sit.mp there
    rw [whole] at hs
    rcases List.mem_append.mp hs with hs | hs
    · have := low s hs; omega
    · exact ⟨s, hs, hv⟩
  unfold Within.seat_loop
  apply loop.spec_decr_nat (measure := fun at_ : Usize => w.seats.val.length - at_.val)
    (inv := fun at_ : Usize => ∃ c d, w.seats.val = c ++ d ∧ at_.val = c.length ∧ ∃ s ∈ d, s.value = m)
  · rintro place ⟨c, d, hw, hp, s, hs, hv⟩
    unfold Within.seat_loop.body
    cases d with
    | nil => cases hs
    | cons x d =>
      have total : w.seats.val.length = c.length + (d.length + 1) := by simp [hw]
      step as ⟨y, hy⟩
      have : y = x := by simp [hy, hw, hp]
      subst this
      simp only [handles.Birth.number, bind_ok]
      by_cases same : y.value = m
      · simp only [same, bne_self_eq_false, Bool.false_eq_true, ite_false, spec_ok]
        exact ⟨c, y, d, hw, hp, same⟩
      · simp only [bne_iff_ne, ne_eq, same, not_false_eq_true, ite_true]
        step as ⟨next, hnext⟩
        refine ⟨⟨c ++ [y], d, by simp [hw], by simp [hnext, hp], s, ?_, hv⟩, by omega⟩
        rcases List.mem_cons.mp hs with rfl | hs
        · exact absurd hv same
        · exact hs
  · exact ⟨a, b, whole, at_, inb⟩

/-- What a step leaves: the ends of the others, and the lists without the one who moves. -/
structure Taken (w w' : Within) (m : Birth) : Prop where
  hold : ∀ x, w'.hold x = if x = m then none else w.hold x
  sits : ∀ key, sit w'.seats.val key = (sit w.seats.val key).filter (· ≠ m)

theorem Good.after {w w' : Within} {most : Nat} (good : Good w most) {m : Birth} (taken : Taken w w' m)
    (ordered : w'.holders.Ordered) (keys : ∀ k ∈ w'.holders.keys, k ∈ w.holders.keys)
    (sublist : w'.seats.val.Sublist w.seats.val) : Good w' most := by
  have hold : w'.hold = fun x => if x = m then none else w.hold x := funext taken.hold
  refine ⟨ordered, fun k hk => good.births k (keys k hk), ?_, ?_, fun x key => ?_, ?_, ?_⟩
  · exact good.sorted.sublist (sublist.map _)
  · exact good.once.sublist (sublist.map _)
  · rw [taken.sits, List.mem_filter, good.seated, hold]
    by_cases h : x = m <;> simp [h]
  · rw [hold]; exact ends_after good.ends (by simp)
  · refine Nat.le_trans (table.fewer ordered fun k hk => ?_) good.fits
    exact has_iff_key.mp (keys k (has_iff_key.mpr hk))

theorem take_spec {w : Within} {most : Nat} (good : Good w most) (m : Birth) :
    w.take m ⦃ gone w' => gone = w.hold m ∧ Good w' most ∧ Taken w w' m ⦄ := by
  unfold Within.take
  step as ⟨k, hk⟩
  apply spec_bind (table.remove_changes_one_key _ good.ordered k)
  rintro ⟨gone, t⟩ ⟨hg, ordered, now⟩
  rw [hk] at hg now
  have hold : ∀ x : Birth, t.has x.val = if x = m then none else w.hold x := by
    intro x
    rw [now]
    by_cases h : x = m
    · simp [h]
    · have : x.val ≠ m.val := fun h' => h (UScalar.eq_of_val_eq h')
      simp [h, this, Within.hold]
  have keys : ∀ k ∈ t.keys, k ∈ w.holders.keys := by
    intro k hk
    have := has_iff_key.mp hk
    rw [now] at this
    split at this
    · exact absurd rfl this
    · exact has_iff_key.mpr this
  change gone = w.hold m at hg
  cases gone with
  | none =>
    change spec (ok (none, ({ holders := t, seats := w.seats } : Within))) _
    simp only [spec_ok, uncurry'_pair]
    have taken : Taken w { holders := t, seats := w.seats } m := by
      refine ⟨hold, fun key => (List.filter_eq_self.mpr fun x hx => ?_).symm⟩
      obtain ⟨h, at_, -⟩ := (good.seated x key).mp hx
      have : x ≠ m := by rintro rfl; rw [at_] at hg; cases hg
      simpa using this
    exact ⟨hg, good.after taken ordered keys (List.Sublist.refl _), taken⟩
  | some h =>
    have there : m ∈ sit w.seats.val h.num := (good.seated m h.num).mpr ⟨h, hg.symm, rfl⟩
    apply spec_bind (seat_spec (w := { holders := t, seats := w.seats }) good.sorted m h there)
    rintro place ⟨a, s, b, whole, at_, rfl⟩
    dsimp only at whole
    have total : w.seats.val.length = a.length + (b.length + 1) := by simp [whole]
    apply spec_bind (remove_spec alloc.alloc.Global w.seats place (by scalar_tac))
    rintro ⟨x, v⟩ ⟨-, hv⟩
    rw [whole, at_, taken_at] at hv
    change spec (ok (some h, ({ holders := t, seats := v } : Within))) _
    simp only [spec_ok, uncurry'_pair]
    have taken : Taken w { holders := t, seats := v } s.value := by
      refine ⟨hold, fun key => ?_⟩
      have once := good.once
      rw [whole] at once
      simp only [hv, whole]
      exact sit_without once key
    refine ⟨hg, good.after taken ordered keys ?_, taken⟩
    simp only [hv, whole]
    simp

/-- What `put` leaves: the holder of the one who moves, who is the first on their list. -/
structure Moved (w w' : Within) (m : Birth) (h : Holder) : Prop where
  hold : ∀ x, w'.hold x = if x = m then some h else w.hold x
  sits : ∀ key, sit w'.seats.val key =
    if key = h.num then m :: (sit w.seats.val key).filter (· ≠ m) else (sit w.seats.val key).filter (· ≠ m)

/-- The member comes to a holder, and was with nobody before. `p` is what is wanted of the answer `f`. -/
theorem come_spec {w : Within} {most : Nat} (good : Good w most) (room : most < Usize.max) (m : Birth)
    (h : Holder) (nowhere : w.hold m = none) (free : ∀ c, h = .Member c → ¬ Leads w.hold c m)
    {α : Type} (f : Within → α) (p : α → Prop)
    (enough : ∀ w', Good w' (most + 1) → Moved w w' m h → p (f w')) :
    spec (do
      let i ← m.key
      let (_, t) ← w.holders.insert i h
      let key ← h.key
      let place ← table.below (alloc.vec.Vec.deref w.seats) key
      let v ← alloc.vec.Vec.insert w.seats place ({ key, value := m } : Seat)
      ok (f { holders := t, seats := v })) p := by
  have fits := good.fits
  have many := good.as_many
  step as ⟨k, hk⟩
  apply spec_bind (table.insert_changes_one_key _ good.ordered k h (by scalar_tac))
  rintro ⟨before, t⟩ ⟨-, ordered, now⟩
  rw [hk] at now
  step as ⟨key, hkey⟩
  apply spec_bind (begin_spec good.sorted key)
  rintro place ⟨a, b, whole, at_, low, high, -⟩
  have total : w.seats.val.length = a.length + b.length := by simp [whole]
  step as ⟨v, hv⟩
  rw [whole, at_, put_at] at hv
  have hold : ∀ x : Birth, t.has x.val = if x = m then some h else w.hold x := by
    intro x
    rw [now]
    by_cases y : x = m
    · simp [y]
    · have : x.val ≠ m.val := fun h' => y (UScalar.eq_of_val_eq h')
      simp [y, this, Within.hold]
  have absent : ∀ key, m ∉ sit w.seats.val key := by
    intro key hm
    obtain ⟨h, at_, -⟩ := (good.seated m key).mp hm
    rw [nowhere] at at_; cases at_
  have same : ∀ key, (sit w.seats.val key).filter (· ≠ m) = sit w.seats.val key := by
    intro key
    rw [List.filter_eq_self]
    intro x hx
    have : x ≠ m := by rintro rfl; exact absent _ hx
    simpa using this
  have moved : Moved w { holders := t, seats := v } m h := by
    refine ⟨hold, fun k => ?_⟩
    rw [same]
    simp only [hv, whole]
    rw [sit_first (s := ⟨key, m⟩) low, hkey]
  refine enough _ ⟨ordered, ?_, ?_, ?_, fun x k => ?_, ?_, ?_⟩ moved
  · intro k' hk'
    have := has_iff_key.mp hk'
    rw [now] at this
    by_cases y : k' = m.val
    · exact ⟨m, y.symm⟩
    · rw [if_neg y] at this; exact good.births k' (has_iff_key.mpr this)
  · have sorted := good.sorted
    simp only [hv]
    rw [whole, List.map_append, List.pairwise_append] at sorted
    rw [List.map_append, List.map_cons, List.pairwise_append, List.pairwise_cons]
    refine ⟨sorted.1, ⟨?_, sorted.2.1⟩, ?_⟩
    · intro x hx
      obtain ⟨s, hs, rfl⟩ := List.mem_map.mp hx
      exact high s hs
    · intro x hx y hy
      rcases List.mem_cons.mp hy with rfl | hy
      · obtain ⟨s, hs, rfl⟩ := List.mem_map.mp hx
        exact Nat.le_of_lt (low s hs)
      · exact sorted.2.2 x hx y hy
  · have once := good.once
    have out : m ∉ w.seats.val.map (·.value) := by
      rw [good.all, nowhere]; simp
    simp only [hv]
    rw [whole] at once out
    rw [List.map_append, List.map_cons, List.nodup_middle, ← List.map_append, List.nodup_cons]
    exact ⟨out, once⟩
  · rw [moved.sits, same, moved.hold]
    by_cases y : x = m
    · subst y
      by_cases z : k = h.num
      · simp [z]
      · have z' : ¬ h.num = k := fun h' => z h'.symm
        simp [z, z', absent]
    · by_cases z : k = h.num
      · simp only [z, ite_true, List.mem_cons, y, false_or, ite_false]
        exact good.seated x _
      · simp only [z, ite_false, y]
        exact good.seated x k
  · have : (Within.hold { holders := t, seats := v }) = fun x => if x = m then some h else w.hold x :=
      funext hold
    rw [this]
    exact ends_after good.ends fun c hc => free c (Option.some.inj hc)
  · refine Nat.le_trans (table.one_more ordered m.val fun k' hk' => ?_) (Nat.succ_le_succ fits)
    rw [now] at hk'
    by_cases y : k' = m.val
    · exact .inl y
    · rw [if_neg y] at hk'; exact .inr hk'

/-- Whoever leads to `m`, leads there also when `m` is with nobody. -/
theorem leads_without {holder : Birth → Option Holder} {a m : Birth} :
    Leads (fun x => if x = m then none else holder x) a m ↔ Leads holder a m := by
  constructor
  · intro h
    generalize hf : (fun x => if x = m then none else holder x) = f at h
    induction h with
    | here => exact .here _
    | @over a b c at_ _ ih =>
      subst hf
      dsimp only at at_
      split at at_
      · cases at_
      · exact .over at_ (ih rfl)
  · intro h
    induction h with
    | here => exact .here _
    | @over a b c at_ _ ih =>
      by_cases x : a = b
      · subst x; exact .here _
      · exact .over (c := c) (by simp [x, at_]) ih

theorem new_is_good : Within.new ⦃ w => Good w 0 ⦄ := by
  unfold Within.new
  obtain ⟨t, ht, ordered, empty⟩ := table.new_is_empty (T := Holder)
  simp only [ht, bind_ok, spec_ok]
  have nobody : t.keys = [] := List.eq_nil_iff_forall_not_mem.mpr fun k hk => has_iff_key.mp hk (empty k)
  have hold : ∀ m : Birth, Within.hold { holders := t, seats := alloc.vec.Vec.new _ } m = none :=
    fun m => empty m.val
  refine ⟨ordered, by simp [nobody], by simp, by simp, fun m key => ?_, fun m => .nowhere (hold m), ?_⟩
  · simp [hold, sit]
  · simpa [Table.keys] using nobody

theorem Good.says {w : Within} {most : Nat} (good : Good w most) : Says w w.hold w.list :=
  ⟨holder_is good.ordered, fun h => answer (members_are good.sorted h)⟩

end rules.within
