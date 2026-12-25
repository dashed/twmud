import Proofs.ThingsPlaces
open Aeneas Aeneas.Std Result WP

/-! What holds in the middle of a removal and of a handing over: here only the lists, without the code. -/

namespace rules.things
open rules.handles rules.within

variable {w w' w'' : Within} {most : Nat}

/-- Who has just gone is on no list, and the others are where they were. -/
theorem filter_more (l out : List Birth) (x : Birth) :
    (l.filter (· ∉ out)).filter (· ≠ x) = l.filter (· ∉ out ++ [x]) := by
  rw [List.filter_filter]
  apply List.filter_congr
  intro y _
  by_cases h : y = x <;> by_cases h' : y ∈ out <;> simp [h, h']

theorem on_one_list (good : Good w most) {x : Birth} {h k : Holder} (one : x ∈ w.list h) (ne : k ≠ h) :
    x ∉ w.list k := by
  intro two
  have := (good.on_list x h).mp one
  rw [(good.on_list x k).mp two] at this
  exact ne (Option.some.inj this)

/-! ## A removal -/

/-- `out` are those who have gone, `b` first, and the ones in all before `next` are among them. -/
structure Going (w : Within) (most : Nat) (b : Birth) (w' : Within) (out : List Birth) (next : Nat) :
    Prop where
  good : Good w' most
  hold : ∀ x, w'.hold x = if x ∈ out then none else w.hold x
  list : ∀ k, w'.list k = (w.list k).filter (· ∉ out)
  once : out.Nodup
  with_ : ∀ x ∈ out, w.hold x ≠ none ∧ Leads w.hold x b
  low : next ≤ out.length
  order : b :: (out.take (next + 1)).flatMap (fun c => w.list (.Member c)) =
    out ++ (match out[next]? with
      | some c => w'.list (.Member c)
      | none => [])

theorem Going.begins (good : Good w most) {b : Birth} (there : w.hold b ≠ none) (good' : Good w' most)
    (taken : Taken w w' b) : Going w most b w' [b] 0 := by
  have list : ∀ k, w'.list k = (w.list k).filter (· ∉ [b]) := by
    intro k; rw [taken_list taken]; simp
  refine ⟨good', fun x => ?_, list, by simp, ?_, by simp, ?_⟩
  · rw [taken.hold]; simp
  · intro x hx
    rw [List.mem_singleton] at hx
    subst hx
    exact ⟨there, .here _⟩
  · have own : b ∉ w.list (.Member b) := fun h =>
      (good.ends b).no_circle b ((good.on_list _ _).mp h) (.here b)
    simp only [Nat.zero_add, List.take_succ_cons, List.take_zero, List.flatMap_cons, List.flatMap_nil,
      List.append_nil, List.getElem?_cons_zero, list]
    rw [List.filter_eq_self.mpr]
    · rfl
    · intro x hx
      have : x ≠ b := by rintro rfl; exact own hx
      simpa using this

/-- The first one that is still in the one at `next` goes. -/
theorem Going.goes {b : Birth} {out : List Birth} {next : Nat} (going : Going w most b w' out next)
    {c x : Birth} (at_ : out[next]? = some c) {rest : List Birth}
    (list : w'.list (.Member c) = x :: rest) (good'' : Good w'' most) (taken : Taken w' w'' x) :
    w'.hold x ≠ none ∧ x ∉ out ∧ Going w most b w'' (out ++ [x]) next := by
  have here' : w'.hold x = some (.Member c) := (going.good.on_list _ _).mp (by rw [list]; simp)
  have fresh : x ∉ out := by
    intro h; rw [going.hold, if_pos h] at here'; cases here'
  have here_ : w.hold x = some (.Member c) := by rw [going.hold, if_neg fresh] at here'; exact here'
  have lt : next < out.length := by
    rcases Nat.lt_or_ge next out.length with h | h
    · exact h
    · rw [List.getElem?_eq_none h] at at_; cases at_
  have hc : c ∈ out := List.mem_of_getElem? at_
  refine ⟨by rw [here']; simp, fresh, good'', fun y => ?_, fun k => ?_, ?_, ?_, ?_, ?_⟩
  · rw [taken.hold, going.hold]
    by_cases h : y = x <;> simp [h]
  · rw [taken_list taken, going.list, filter_more]
  · rw [List.nodup_append]
    refine ⟨going.once, by simp, ?_⟩
    intro y hy z hz
    rw [List.mem_singleton] at hz
    subst hz
    rintro rfl
    exact fresh hy
  · intro y hy
    rcases List.mem_append.mp hy with hy | hy
    · exact going.with_ y hy
    · rw [List.mem_singleton] at hy
      subst hy
      exact ⟨by rw [here_]; simp, .over here_ (going.with_ c hc).2⟩
  · have := going.low; simp; omega
  · have order := going.order
    rw [at_] at order
    simp only [list] at order
    have once := going.good.nodup (.Member c)
    rw [list, List.nodup_cons] at once
    have left : w''.list (.Member c) = rest := by
      rw [taken_list taken, list, List.filter_cons]
      simp only [ne_eq, not_true_eq_false, decide_false, Bool.false_eq_true, ite_false]
      rw [List.filter_eq_self]
      intro y hy
      have : y ≠ x := by rintro rfl; exact once.1 hy
      simpa using this
    rw [List.take_append_of_le_length (by omega), List.getElem?_append_left lt, at_, order]
    simp [left]

/-- Nothing more is in the one at `next`. -/
theorem Going.turns (good : Good w most) {b : Birth} {out : List Birth} {next : Nat}
    (going : Going w most b w' out next) {c : Birth} (at_ : out[next]? = some c)
    (list : w'.list (.Member c) = []) : Going w most b w' out (next + 1) := by
  have lt : next < out.length := by
    rcases Nat.lt_or_ge next out.length with h | h
    · exact h
    · rw [List.getElem?_eq_none h] at at_; cases at_
  have order := going.order
  rw [at_] at order
  simp only [list, List.append_nil] at order
  refine { going with low := lt, order := ?_ }
  rcases Nat.lt_or_ge (next + 1) out.length with h | h
  · obtain ⟨d, hd⟩ : ∃ d, out[next + 1]? = some d := ⟨_, List.getElem?_eq_getElem h⟩
    have all : w'.list (.Member d) = w.list (.Member d) := by
      rw [going.list, List.filter_eq_self]
      intro x hx
      suffices x ∉ out by simpa using this
      intro gone
      have here_ : w.hold x = some (.Member d) := (good.on_list _ _).mp hx
      have hd' : d ∈ out := List.mem_of_getElem? hd
      rw [← order] at gone
      rcases List.mem_cons.mp gone with rfl | gone
      · exact (good.ends x).no_circle d here_ (going.with_ d hd').2
      · obtain ⟨e, he, hx'⟩ := List.mem_flatMap.mp gone
        have := (good.on_list _ _).mp hx'
        rw [here_] at this
        cases this
        obtain ⟨i, hi, hie⟩ := List.mem_iff_getElem.mp he
        rw [List.getElem_take] at hie
        have hi' : i < next + 1 := by rw [List.length_take] at hi; omega
        have hde : out[next + 1] = d := by
          rw [List.getElem?_eq_getElem h] at hd; exact Option.some.inj hd
        have := (List.Nodup.getElem_inj_iff going.once (hi := by omega) (hj := h)).mp (hie.trans hde.symm)
        omega
    rw [hd]
    simp only [all]
    rw [List.take_add_one, hd, List.flatMap_append, ← List.cons_append, order]
    simp
  · rw [List.getElem?_eq_none h]
    simp only [List.append_nil]
    rw [List.take_of_length_le (by omega)]
    rw [List.take_of_length_le (by omega)] at order
    exact order

/-- Nobody is left to look into. -/
theorem Going.ends {b : Birth} {out : List Birth} {next : Nat} (going : Going w most b w' out next)
    (end_ : out.length ≤ next) (good : Good w most) :
    out = b :: out.flatMap (fun c => w.list (.Member c)) ∧
      ∀ x, x ∈ out ↔ w.hold x ≠ none ∧ Leads w.hold x b := by
  have order := going.order
  rw [List.getElem?_eq_none end_, List.take_of_length_le (by omega)] at order
  simp only [List.append_nil] at order
  refine ⟨order.symm, fun x => ⟨going.with_ x, ?_⟩⟩
  rintro ⟨-, leads⟩
  induction leads with
  | here => rw [← order]; simp
  | @over a b' c at_ _ ih =>
    rw [← order]
    exact List.mem_cons_of_mem _ (List.mem_flatMap.mpr ⟨c, ih going order, (good.on_list _ _).mpr at_⟩)

/-! ## A handing over -/

/-- `moved` are those who have come, one after the other, and nobody is left in the places before `next`. -/
structure Passing (w : Within) (most : Nat) (places : List Holder) (target : Holder) (w' : Within)
    (moved : List Birth) (next : Nat) : Prop where
  good : Good w' most
  hold : ∀ x, w'.hold x = if x ∈ moved then some target else w.hold x
  there : w'.list target = moved.reverse ++ w.list target
  list : ∀ k, k ≠ target → w'.list k = (w.list k).filter (· ∉ moved)
  from_ : ∀ x ∈ moved, ∃ h ∈ places, w.hold x = some h
  empty : ∀ k ∈ places.take next, w'.list k = []
  order : places.Nodup → moved ++ (places.drop next).flatMap w'.list = places.flatMap w.list

theorem Passing.begins (good : Good w most) (places : List Holder) (target : Holder) :
    Passing w most places target w [] 0 :=
  ⟨good, by simp, by simp, by simp, by simp, by simp, by simp⟩

variable {places : List Holder} {target : Holder} {moved : List Birth} {next : Nat}

/-- Where they go is not in one of those who go. -/
theorem Passing.free (passing : Passing w most places target w' moved next) (apart : ¬ IsWith w.hold places target)
    {k : Holder} (hk : k ∈ places) {x : Birth} (at_ : w'.hold x = some k) :
    ∀ c, target = .Member c → ¬ Leads w'.hold c x := by
  rintro c rfl leads
  have ne : k ≠ .Member c := by rintro rfl; exact apart (.one hk)
  have hx : x ∉ moved := by
    intro h; rw [passing.hold, if_pos h] at at_; exact ne (Option.some.inj at_).symm
  rw [passing.hold, if_neg hx] at at_
  have : Leads w.hold c x := by
    refine leads_unmoved (moved := moved) (fun y hy => by rw [passing.hold, if_neg hy]) leads ?_
    intro m hm h
    obtain ⟨h', one, at'⟩ := passing.from_ m h
    exact apart (IsWith.leads hm at' one)
  exact apart (IsWith.leads this at_ hk)

theorem Passing.goes (passing : Passing w most places target w' moved next)
    (apart : ¬ IsWith w.hold places target) {k : Holder} (at_ : places[next]? = some k) {x : Birth}
    {rest : List Birth} (list : w'.list k = x :: rest) (good'' : Good w'' most) (go : Moved w' w'' x target) :
    Passing w most places target w'' (moved ++ [x]) next := by
  have hk : k ∈ places := List.mem_of_getElem? at_
  have ne : k ≠ target := by rintro rfl; exact apart (.one hk)
  have here' : w'.hold x = some k := (passing.good.on_list _ _).mp (by rw [list]; simp)
  have fresh : x ∉ moved := by
    intro h; rw [passing.hold, if_pos h] at here'; exact ne (Option.some.inj here').symm
  have not_there : ∀ {k'}, k' ≠ k → (w'.list k').filter (· ≠ x) = w'.list k' := by
    intro k' hk'
    rw [List.filter_eq_self]
    intro y hy
    have : y ≠ x := by
      rintro rfl
      exact on_one_list passing.good (h := k) (by rw [list]; simp) hk' hy
    simpa using this
  refine ⟨good'', fun y => ?_, ?_, fun k' hk' => ?_, ?_, fun k' hk' => ?_, fun nodup => ?_⟩
  · rw [go.hold, passing.hold]
    by_cases h : y = x <;> simp [h]
  · rw [moved_list go, if_pos rfl, not_there (Ne.symm ne), passing.there]; simp
  · rw [moved_list go, if_neg hk', passing.list k' hk', filter_more]
  · intro y hy
    rcases List.mem_append.mp hy with hy | hy
    · exact passing.from_ y hy
    · rw [List.mem_singleton] at hy
      subst hy
      rw [passing.hold, if_neg fresh] at here'
      exact ⟨k, hk, here'⟩
  · have : k' ≠ target := by rintro rfl; exact apart (.one (List.mem_of_mem_take hk'))
    rw [moved_list go, if_neg this, passing.empty k' hk']; rfl
  · have order := passing.order nodup
    obtain ⟨lt, hlt⟩ := List.getElem?_eq_some_iff.mp at_
    rw [List.drop_eq_getElem_cons lt, hlt, List.flatMap_cons] at order ⊢
    rw [list] at order
    have once := passing.good.nodup k
    rw [list, List.nodup_cons] at once
    have own : w''.list k = rest := by
      rw [moved_list go, if_neg ne, list, List.filter_cons]
      simp only [ne_eq, not_true_eq_false, decide_false, Bool.false_eq_true, ite_false]
      rw [List.filter_eq_self]
      intro y hy
      have : y ≠ x := by rintro rfl; exact once.1 hy
      simpa using this
    have others : (places.drop (next + 1)).flatMap w''.list =
        (places.drop (next + 1)).flatMap w'.list := by
      apply List.flatMap_congr
      intro d hd
      have hdk : d ≠ k := by
        rintro rfl
        obtain ⟨i, hi, hid⟩ := List.mem_iff_getElem.mp hd
        rw [List.getElem_drop] at hid
        rw [List.length_drop] at hi
        have := (List.Nodup.getElem_inj_iff nodup (hi := by omega) (hj := lt)).mp (hid.trans hlt.symm)
        omega
      have hdt : d ≠ target := by rintro rfl; exact apart (.one (List.mem_of_mem_drop hd))
      rw [moved_list go, if_neg hdt, not_there hdk]
    rw [own, others, ← order]
    simp

theorem Passing.turns (passing : Passing w most places target w' moved next) {k : Holder}
    (at_ : places[next]? = some k) (list : w'.list k = []) :
    Passing w most places target w' moved (next + 1) := by
  obtain ⟨lt, hlt⟩ := List.getElem?_eq_some_iff.mp at_
  refine { passing with empty := fun k' hk' => ?_, order := fun nodup => ?_ }
  · rw [List.take_add_one, at_] at hk'
    rcases List.mem_append.mp hk' with h | h
    · exact passing.empty k' h
    · simp at h; rw [h, list]
  · have order := passing.order nodup
    rwa [List.drop_eq_getElem_cons lt, hlt, List.flatMap_cons, list, List.nil_append] at order

/-- All places have been gone through. -/
theorem Passing.ends (passing : Passing w most places target w' moved next) (end_ : places.length ≤ next)
    (apart : ¬ IsWith w.hold places target) (good : Good w most) :
    (∀ x, x ∈ moved ↔ ∃ h ∈ places, w.hold x = some h) ∧
      (∀ k, k ≠ target → w'.list k = if k ∈ places then [] else w.list k) ∧
      (places.Nodup → w'.list target = (places.flatMap w.list).reverse ++ w.list target) := by
  have all := List.take_of_length_le end_
  have mem : ∀ x, x ∈ moved ↔ ∃ h ∈ places, w.hold x = some h := by
    refine fun x => ⟨passing.from_ x, ?_⟩
    rintro ⟨h, one, at_⟩
    have empty := passing.empty h (by rw [all]; exact one)
    have : h ≠ target := by rintro rfl; exact apart (.one one)
    rw [passing.list h this] at empty
    by_contra no
    have : x ∈ (w.list h).filter (· ∉ moved) :=
      List.mem_filter.mpr ⟨(good.on_list _ _).mpr at_, by simpa using no⟩
    rw [empty] at this
    cases this
  refine ⟨mem, fun k hk => ?_, fun nodup => ?_⟩
  · split
    · next one => exact passing.empty k (by rw [all]; exact one)
    · next no =>
      rw [passing.list k hk, List.filter_eq_self]
      intro x hx
      have at_ := (good.on_list _ _).mp hx
      suffices x ∉ moved by simpa using this
      intro h
      obtain ⟨h', one, at'⟩ := (mem x).mp h
      rw [at_] at at'
      cases at'
      exact no one
  · have order := passing.order nodup
    rw [List.drop_of_length_le end_] at order
    simp only [List.flatMap_nil, List.append_nil] at order
    rw [passing.there, order]

end rules.things
