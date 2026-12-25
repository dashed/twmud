import Proofs.Things
open Aeneas Aeneas.Std Result WP

/-! What goes with all that is in it, what is handed over, and then any number of steps. -/

namespace rules.things
open rules.handles rules.within
open rules.table (answer)

variable {T : Type} {ONES : U8} {s : Things T ONES} {book : Book T} {most : Nat}

theorem below_len {A : Type} {i : Usize} {v : alloc.vec.Vec A} :
    i < alloc.vec.Vec.len v ↔ i.val < v.val.length := by
  constructor <;> intro h <;> scalar_tac

/-! ## Removing -/

/-- The things that have gone, by their numbers. -/
def births (gone : List (Birth × T)) : List Birth := gone.map (·.1)

theorem births_append (gone : List (Birth × T)) (b : Birth) (value : T) :
    births (gone ++ [(b, value)]) = births gone ++ [b] := by simp [births]

/-- In the middle of a removal. -/
structure Removing (s : Things T ONES) (book : Book T) (most : Nat) (b : Birth) (s' : Things T ONES)
    (gone : List (Birth × T)) (next : Nat) : Prop where
  keeps : Keeps s'.things (((births gone).map handles.Step.remove).foldl Book.step book) most
  going : Going s.within most b s'.within (births gone) next
  values : ∀ one ∈ gone, (book.life one.1.val).found = some one.2

theorem Removing.no_more {b : Birth} {s' : Things T ONES} {gone : List (Birth × T)} {next : Nat}
    (whole : Whole s book most) (removing : Removing s book most b s' gone next) : gone.length ≤ most := by
  have := whole.good.no_more removing.going.once fun x hx => (removing.going.with_ x hx).1
  simpa [births] using this

theorem Removing.goes {b x : Birth} {s' s'' : Things T ONES} {gone : List (Birth × T)} {next : Nat}
    {c : Birth} {rest : List Birth} {value : T}
    (removing : Removing s book most b s' gone next) (at_ : (births gone)[next]? = some c)
    (list : s'.within.list (.Member c) = x :: rest) (there : (book.life x.val).found = some value)
    (keeps : Keeps s''.things
      ((((births gone).map handles.Step.remove).foldl Book.step book).step (.remove x)) most)
    (good : Good s''.within most) (taken : Taken s'.within s''.within x) :
    Removing s book most b s'' (gone ++ [(x, value)]) next := by
  refine ⟨?_, ?_, ?_⟩
  · rw [births_append, List.map_append, List.foldl_append]; exact keeps
  · rw [births_append]; exact (removing.going.goes at_ list good taken).2.2
  · intro one h
    rcases List.mem_append.mp h with h | h
    · exact removing.values one h
    · rw [List.mem_singleton] at h; subst h; exact there

theorem remove_spec (whole : Whole s book most) (room : most < Usize.max) (b : Birth) :
    s.remove b ⦃ gone s' =>
      let out := births gone.val
      (∀ one ∈ gone.val, (book.life one.1.val).found = some one.2) ∧ out.Nodup ∧
      (∀ x, x ∈ out ↔ s.within.hold x ≠ none ∧ Leads s.within.hold x b) ∧
      (s.within.hold b ≠ none → out = b :: out.flatMap fun c => s.within.list (.Member c)) ∧
      Whole s' ((out.map handles.Step.remove).foldl Book.step book) most ∧
      (∀ x, s'.within.hold x = if x ∈ out then none else s.within.hold x) ∧
      ∀ k, s'.within.list k = (s.within.list k).filter (· ∉ out) ⦄ := by
  have inside : ∀ x c, s.within.hold x = some (.Member c) → s.within.hold c ≠ none :=
    fun x c h y => whole.inside x c h ((whole.both c).mpr y)
  unfold Things.remove
  cases there : s.within.hold b with
  | none =>
    -- It is gone, and nothing says that it is in it.
    have unborn := (whole.both b).mpr there
    have nobody : ∀ x, s.within.hold x ≠ none → ¬ Leads s.within.hold x b := by
      intro x hx leads
      induction leads with
      | here => exact hx there
      | over at_ _ ih => exact ih there unborn (inside _ _ at_)
    have same_book := (Book.not_there book b unborn).1
    have nothing : s.goes b (alloc.vec.Vec.new (Birth × T)) ⦃ s1 gone1 => gone1.val = [] ∧
        Keeps s1.things book most ∧ Good s1.within most ∧ s1.within.hold = s.within.hold ∧
        s1.within.list = s.within.list ⦄ := by
      unfold Things.goes
      apply spec_bind (within.take_spec whole.good b)
      rintro ⟨before, w1⟩ ⟨-, good1, taken⟩
      apply spec_bind (handles.remove_does_the_step whole.keeps b)
      rintro ⟨found, h1⟩ ⟨hf, keeps1⟩
      have hf : found = none := hf.trans unborn
      subst hf
      rw [same_book] at keeps1
      simp only [uncurry_apply_pair, spec_ok, uncurry'_pair]
      refine ⟨by simp, keeps1, good1, funext fun x => ?_, funext fun k => ?_⟩
      · rw [taken.hold]
        split
        · next y => subst y; exact there.symm
        · rfl
      · rw [taken_list taken, List.filter_eq_self]
        intro x hx
        have : x ≠ b := by
          rintro rfl
          have := (whole.good.on_list _ _).mp hx
          rw [there] at this; cases this
        simpa using this
    apply spec_bind nothing
    rintro ⟨s1, gone1⟩ ⟨hgone, keeps1, good1, hold1, list1⟩
    have none_ : s1.remove_loop gone1 0#usize = ok (gone1, s1) := by
      unfold Things.remove_loop loop
      unfold Things.remove_loop.body
      have : ¬ (0#usize < alloc.vec.Vec.len gone1) := by rw [below_len, hgone]; simp
      simp [this]
    simp only [uncurry_apply_pair]
    rw [none_]
    simp only [spec_ok, uncurry'_pair, hgone, births, List.map_nil, List.foldl_nil, List.not_mem_nil,
      false_iff, not_and, IsEmpty.forall_iff, implies_true, List.nodup_nil, ite_false, true_and,
      not_false_eq_true, decide_true, List.filter_true, ne_eq, not_true_eq_false]
    exact ⟨nobody, ⟨keeps1, good1, by rw [hold1]; exact whole.both, by rw [hold1]; exact whole.inside,
      by rw [list1]; exact whole.ones⟩, fun x => by rw [hold1], fun k => by rw [list1]⟩
  | some place =>
    obtain ⟨value, hv⟩ : ∃ value, (book.life b.val).found = some value :=
      Option.ne_none_iff_exists'.mp fun x => by rw [(whole.both b).mp x] at there; cases there
    apply spec_bind (goes_spec whole.keeps whole.good b _ (by simp; omega) value hv)
    rintro ⟨s1, gone1⟩ ⟨hgone1, keeps1, good1, taken1⟩
    have hgone1 : gone1.val = [(b, value)] := by simpa using hgone1
    have begins : Removing s book most b s1 gone1.val 0 := by
      rw [hgone1]
      refine ⟨by simpa [births] using keeps1, ?_, by simpa using hv⟩
      exact Going.begins whole.good (by rw [there]; simp) good1 taken1
    unfold Things.remove_loop
    apply loop.spec_decr_nat
      (measure := fun (x : Things T ONES × alloc.vec.Vec (Birth × T) × Usize) =>
        2 * most - (x.2.1.val.length + x.2.2.val))
      (inv := fun (x : Things T ONES × alloc.vec.Vec (Birth × T) × Usize) =>
        Removing s book most b x.1 x.2.1.val x.2.2.val)
    · rintro ⟨s', gone, next⟩ removing
      dsimp only at removing
      have no_more := removing.no_more whole
      have low := removing.going.low
      have len : (births gone.val).length = gone.val.length := by simp [births]
      unfold Things.remove_loop.body
      by_cases more : next < alloc.vec.Vec.len gone
      · have lt := below_len.mp more
        simp only [more, ite_true]
        step as ⟨one, was, hone⟩
        have at_ : (births gone.val)[next.val]? = some one := by
          simp [births, List.getElem?_eq_getElem lt, ← hone]
        simp only [within.first_is removing.going.good, bind_ok]
        cases list : s'.within.list (.Member one) with
        | nil =>
          simp only [List.head?_nil]
          step as ⟨next1, hnext1⟩
          refine ⟨⟨removing.keeps, ?_, removing.values⟩, by omega⟩
          rw [hnext1]
          exact removing.going.turns whole.good at_ list
        | cons x rest =>
          simp only [List.head?_cons]
          have hx : s'.within.hold x = some (.Member one) :=
            (removing.going.good.on_list _ _).mp (by rw [list]; simp)
          have fresh : x ∉ births gone.val := by
            intro h; rw [removing.going.hold, if_pos h] at hx; cases hx
          have held : s.within.hold x ≠ none := by
            rw [removing.going.hold, if_neg fresh] at hx; rw [hx]; simp
          obtain ⟨v, hv'⟩ : ∃ v, (book.life x.val).found = some v :=
            Option.ne_none_iff_exists'.mp fun y => held ((whole.both x).mp y)
          have now := Book.removed_all (births gone.val) book x
          rw [if_neg fresh, hv'] at now
          apply spec_bind (goes_spec removing.keeps removing.going.good x gone (by omega) v now)
          rintro ⟨s2, gone2⟩ ⟨hgone2, keeps2, good2, taken2⟩
          have again := removing.goes at_ list hv' keeps2 good2 taken2
          rw [← hgone2] at again
          have := again.no_more whole
          have longer : gone2.val.length = gone.val.length + 1 := by rw [hgone2]; simp
          simp only [uncurry_apply_pair, spec_ok]
          exact ⟨again, by omega⟩
      · have ge := Nat.le_of_not_lt fun x => more (below_len.mpr x)
        simp only [more, ite_false, spec_ok, uncurry'_pair]
        obtain ⟨order, mem⟩ := removing.going.ends (by omega) whole.good
        have hold := removing.going.hold
        have list := removing.going.list
        refine ⟨removing.values, removing.going.once, mem, fun _ => order,
          ⟨removing.keeps, removing.going.good, fun x => ?_, fun x c hx => ?_, fun k one => ?_⟩, hold, list⟩
        · rw [Book.removed_all, hold]
          split
          · simp
          · exact whole.both x
        · rw [hold] at hx
          split at hx
          · cases hx
          · next out =>
            rw [Book.removed_all, if_neg]
            · exact whole.inside x c hx
            · intro hc
              exact out ((mem x).mpr ⟨by rw [hx]; simp, .over hx ((mem c).mp hc).2⟩)
        · rw [list]
          exact Nat.le_trans (List.length_filter_le _ _) (whole.ones k one)
    · exact begins

/-! ## Handing over -/

theorem is_one_of_spec (h : Holder) (places : Slice Holder) :
    is_one_of h places ⦃ one => one = true ↔ h ∈ places.val ⦄ := by
  unfold is_one_of is_one_of_loop
  apply loop.spec_decr_nat (measure := fun (next : Usize) => places.val.length - next.val)
    (inv := fun (next : Usize) => next.val ≤ places.val.length ∧ h ∉ places.val.take next.val)
  · rintro next ⟨low, before⟩
    unfold is_one_of_loop.body
    by_cases more : next < Slice.len places
    · have lt : next.val < places.val.length := by scalar_tac
      simp only [more, ite_true]
      step as ⟨other, hother⟩
      apply spec_bind (same_place other h)
      intro same hsame
      by_cases y : same = true
      · simp only [y, ite_true, spec_ok, true_iff]
        rw [← hsame.mp y, hother]
        exact List.getElem_mem _
      · simp only [y, Bool.false_eq_true, ite_false]
        step as ⟨next1, hnext1⟩
        refine ⟨by omega, ?_, by omega⟩
        rw [hnext1, List.take_add_one, List.getElem?_eq_getElem lt]
        simp only [Option.toList_some, List.mem_append, List.mem_singleton, not_or]
        refine ⟨before, fun x => y (hsame.mpr ?_)⟩
        rw [hother, x]
    · have : places.val.length ≤ next.val := by scalar_tac
      rw [List.take_of_length_le this] at before
      simp [more, before]
  · simp

theorem is_with_spec (whole : Whole s book most) (h : Holder) (places : Slice Holder) :
    s.is_with h places ⦃ found => found = true ↔ IsWith s.within.hold places.val h ⦄ := by
  unfold Things.is_with
  have turn : ∀ h, s.is_with_loop places h = (do
      let one ← is_one_of h places
      if one then ok true else
        match h with
        | .Member c => match s.within.hold c with
          | some around => s.is_with_loop places around
          | none => ok false
        | .Other _ _ => ok false) := by
    intro h
    unfold Things.is_with_loop
    conv_lhs => unfold loop
    unfold Things.is_with_loop.body
    obtain ⟨one, h1, -⟩ := answer (is_one_of_spec h places)
    simp only [h1, bind_ok, within.holder_is whole.good.ordered]
    cases one with
    | true => simp
    | false =>
      cases h with
      | Member c => cases hc : s.within.hold c <;> simp [hc]
      | Other kind b => simp
  -- Those who are nowhere, or with something that is no thing.
  have last : ∀ h, h ∉ places.val → (∀ c a, h = .Member c → s.within.hold c = some a → False) →
      ¬ IsWith s.within.hold places.val h := by
    intro h no none_ is
    cases is with
    | one one => exact no one
    | over at_ _ => exact none_ _ _ rfl at_
  have other : ∀ kind b, s.is_with_loop places (.Other kind b) ⦃ found => found = true ↔
      IsWith s.within.hold places.val (.Other kind b) ⦄ := by
    intro kind b
    rw [turn]
    apply spec_bind (is_one_of_spec _ places)
    intro one hone
    by_cases y : one = true
    · simp only [y, ite_true, spec_ok, true_iff]; exact .one (hone.mp y)
    · simp only [y, Bool.false_eq_true, ite_false, spec_ok, false_iff]
      exact last _ (fun x => y (hone.mpr x)) (fun _ _ x => by cases x)
  have here_ : ∀ {c a}, s.within.hold c = a →
      (∀ around, a = some around → s.is_with_loop places around ⦃ found => found = true ↔
        IsWith s.within.hold places.val around ⦄) →
      s.is_with_loop places (.Member c) ⦃ found => found = true ↔
        IsWith s.within.hold places.val (.Member c) ⦄ := by
    intro c a at_ next
    rw [turn]
    apply spec_bind (is_one_of_spec _ places)
    intro one hone
    by_cases y : one = true
    · simp only [y, ite_true, spec_ok, true_iff]; exact .one (hone.mp y)
    · have no : Holder.Member c ∉ places.val := fun x => y (hone.mpr x)
      simp only [y, Bool.false_eq_true, ite_false, at_]
      cases a with
      | none =>
        simp only [spec_ok, Bool.false_eq_true, false_iff]
        exact last _ no fun c' a' x hx => by cases x; rw [at_] at hx; cases hx
      | some around =>
        apply spec_mono (next around rfl)
        intro found hf
        rw [hf]
        refine ⟨.over at_, fun is => ?_⟩
        cases is with
        | one one => exact absurd one no
        | over at' rest => rw [at_] at at'; cases at'; exact rest
  have member : ∀ c, s.is_with_loop places (.Member c) ⦃ found => found = true ↔
      IsWith s.within.hold places.val (.Member c) ⦄ := by
    intro c
    induction whole.good.ends c with
    | nowhere at_ => exact here_ at_ (by simp)
    | @other a kind b at_ => exact here_ at_ fun around x => by cases x; exact other kind b
    | over at_ _ ih => exact here_ at_ fun around x => by cases x; exact ih
  cases h with
  | Member c => exact member c
  | Other kind b => exact other kind b

theorem all_go_spec (whole : Whole s book most) (room : most < Usize.max) (places : Slice Holder) (target : Holder)
    (apart : ¬ IsWith s.within.hold places.val target) :
    s.all_go places target ⦃ s' => s'.things = s.things ∧
      ∃ moved next, Passing s.within most places.val target s'.within moved next ∧ places.val.length ≤ next ⦄ := by
  unfold Things.all_go Things.all_go_loop
  -- How many have come: the list of the place where they go gets longer.
  have fits : ∀ {w' moved next}, Passing s.within most places.val target w' moved next →
      (w'.list target).length ≤ most := fun passing =>
    passing.good.no_more (passing.good.nodup target)
      fun b hb => by rw [(passing.good.on_list b target).mp hb]; simp
  apply loop.spec_decr_nat
    (measure := fun (x : Things T ONES × Usize) =>
      (most - (x.1.within.list target).length) + (places.val.length - x.2.val))
    (inv := fun (x : Things T ONES × Usize) => x.1.things = s.things ∧ x.2.val ≤ places.val.length ∧
      ∃ moved, Passing s.within most places.val target x.1.within moved x.2.val)
  · rintro ⟨s', next⟩ ⟨same, low, moved, passing⟩
    dsimp only at same low passing
    unfold Things.all_go_loop.body
    by_cases more : next < Slice.len places
    · have lt : next.val < places.val.length := by scalar_tac
      simp only [more, ite_true]
      step as ⟨k, hk⟩
      have at_ : places.val[next.val]? = some k := by rw [List.getElem?_eq_getElem lt, hk]
      simp only [within.first_is passing.good, bind_ok]
      cases list : s'.within.list k with
      | nil =>
        simp only [List.head?_nil]
        step as ⟨next1, hnext1⟩
        refine ⟨same, by omega, ⟨moved, ?_⟩, by omega⟩
        rw [hnext1]
        exact passing.turns at_ list
      | cons x rest =>
        simp only [List.head?_cons]
        have hx : s'.within.hold x = some k := (passing.good.on_list _ _).mp (by rw [list]; simp)
        have free := passing.free apart (List.mem_of_getElem? at_) hx
        apply spec_bind (within.put_spec passing.good room x target)
        rintro ⟨went, w2⟩ put
        cases went with
        | Err e => obtain ⟨⟨c, hc, leads⟩, -⟩ := put; exact absurd leads (free c hc)
        | Ok before =>
          obtain ⟨-, -, good, go⟩ := put
          have good := passing.good.refit good fun y hy => by
            rw [go.hold] at hy
            split at hy
            · next z => subst z; rw [hx]; simp
            · exact hy
          have again := passing.goes apart at_ list good go
          have most_ := fits again
          have longer : (w2.list target).length = (s'.within.list target).length + 1 := by
            rw [again.there, passing.there]; simp
          simp only [uncurry_apply_pair, spec_ok]
          exact ⟨same, low, ⟨_, again⟩, by omega⟩
    · have ge : places.val.length ≤ next.val := by scalar_tac
      simp only [more, ite_false, spec_ok]
      exact ⟨same, moved, next.val, passing, ge⟩
  · exact ⟨rfl, by simp, [], Passing.begins whole.good places.val target⟩

theorem hand_over_spec (whole : Whole s book most) (room : most < Usize.max) (places : Slice Holder)
    (target : Holder) :
    s.hand_over places target ⦃ given s' => match given with
      | .Err why => s' = s ∧ (Refuses ONES (Book.finds book) s.within.list target why ∨
          why = .Taken ∧ TakesOne ONES target ∨ why = .InItself ∧ IsWith s.within.hold places.val target)
      | .Ok _ => (∀ why, ¬ Refuses ONES (Book.finds book) s.within.list target why) ∧ ¬ TakesOne ONES target ∧
          ¬ IsWith s.within.hold places.val target ∧ Whole s' book most ∧
          ∃ moved next, Passing s.within most places.val target s'.within moved next ∧
            places.val.length ≤ next ⦄ := by
  unfold Things.hand_over
  apply spec_bind (refuses_spec whole target)
  intro why hwhy
  cases why with
  | some why => simpa using Or.inl hwhy
  | none =>
    dsimp only
    apply spec_bind (takes_one_spec (ONES := ONES) target)
    intro one hone
    by_cases y : one = true
    · simp only [y, ite_true, spec_ok, uncurry'_pair, true_and]
      exact .inr (.inl (hone.mp y))
    · have many : ¬ TakesOne ONES target := fun x => y (hone.mpr x)
      simp only [y, Bool.false_eq_true, ite_false]
      apply spec_bind (is_with_spec whole target places)
      intro circle hcircle
      by_cases z : circle = true
      · simp only [z, ite_true, spec_ok, uncurry'_pair, true_and]
        exact .inr (.inr (hcircle.mp z))
      · have apart : ¬ IsWith s.within.hold places.val target := fun x => z (hcircle.mpr x)
        simp only [z, Bool.false_eq_true, ite_false]
        apply spec_bind (all_go_spec whole room places target apart)
        rintro s' ⟨same, moved, next, passing, end_⟩
        simp only [spec_ok, uncurry'_pair]
        obtain ⟨mem, -, -⟩ := passing.ends end_ apart whole.good
        refine ⟨hwhy, many, apart, ⟨same ▸ whole.keeps, passing.good, fun x => ?_, fun x c hx => ?_,
          fun k one => ?_⟩, moved, next, passing, end_⟩
        · rw [whole.both, passing.hold]
          split
          · next gone =>
            obtain ⟨h, -, at_⟩ := (mem x).mp gone
            simp [at_]
          · rfl
        · rw [passing.hold] at hx
          split at hx
          · exact (not_refused hwhy).1 c (Option.some.inj hx)
          · exact whole.inside x c hx
        · have : k ≠ target := by rintro rfl; exact many one
          rw [passing.list k this]
          exact Nat.le_trans (List.length_filter_le _ _) (whole.ones k one)

end rules.things
