import Proofs.ThingsSteps
open Aeneas Aeneas.Std Result WP

/-! The claims of `Claims/Things.lean`. -/

namespace rules.things
open rules.handles rules.within
open rules.table (answer)

variable {T : Type} {ONES : U8} {s : Things T ONES} {book : Book T} {most : Nat}

/-! ## Any number of steps -/

/-- What one step makes of the thing with this number, as long as it is there. -/
def made (b : Birth) (value : T) (one : Step T) : T :=
  match one with
  | .change x new => if x = b then new else value
  | _ => value

/-- What a step does to the book, as steps of its own. -/
def Does (b : Birth) (one : Step T) (acts : List (handles.Step T)) : Prop :=
  ∀ value, handles.last b value acts = made b value one

theorem removing_changes_nothing (gone : List Birth) (b : Birth) (value : T) :
    handles.last b value (gone.map handles.Step.remove) = value := by
  induction gone with
  | nil => rfl
  | cons g rest ih => simpa [handles.last] using ih

theorem step_is_done (whole : Whole s book most) (room : most < Usize.max) (one : Step T) :
    s.step one ⦃ s' => ∃ acts : List (handles.Step T),
      Whole s' (acts.foldl Book.step book) (most + 1) ∧ ∀ b, Does b one acts ⦄ := by
  have still : ∀ b, (∀ value : T, made b value one = value) → Does b one [] := fun b h value => (h value).symm
  cases one with
  | add value place =>
    unfold Things.step
    apply spec_bind (add_spec whole room value place)
    rintro ⟨given, s'⟩ what
    simp only [uncurry_apply_pair, spec_ok]
    cases given with
    | Err why =>
      obtain ⟨rfl, -⟩ := what
      exact ⟨[], whole.more, fun b => still b fun _ => rfl⟩
    | Ok b =>
      obtain ⟨-, -, -, whole', -⟩ := what
      exact ⟨[.insert value], whole', fun _ _ => rfl⟩
  | change b value =>
    unfold Things.step Things.get_mut
    obtain ⟨⟨found, back⟩, h1, hf, write, nothing⟩ := answer (handles.get_mut_spec whole.keeps b)
    simp only [h1, bind_ok]
    have hf : found = (book.life b.val).found := hf
    cases there : (book.life b.val).found with
    | none =>
      rw [there] at hf
      subst hf
      simp only [uncurry_apply_pair, bind_ok, spec_ok]
      have same : back none = s.things := nothing there
      refine ⟨[.change b value], ?_, fun b' v => by simp [handles.last, made]⟩
      rw [same, List.foldl_cons, List.foldl_nil, (Book.not_there book b there).2 value]
      exact whole.more
    | some old =>
      rw [there] at hf
      subst hf
      simp only [uncurry_apply_pair, bind_ok, spec_ok]
      have keeps := write value (by rw [there]; simp)
      have life : ∀ x : Birth, ((book.step (.change b value)).life x.val).found = none ↔
          (book.life x.val).found = none := by
        intro x
        simp only [Book.step]
        split
        · cases h : book.life x.val <;> simp [Life.changed, Life.found]
        · rfl
      refine ⟨[.change b value], Whole.more ⟨keeps, whole.good, fun x => ?_, fun x c hx => ?_, whole.ones⟩, ?_⟩
      · exact (life x).trans (whole.both x)
      · exact fun h => whole.inside x c hx ((life c).mp h)
      · intro b' v; simp [handles.last, made]
  | put b place =>
    unfold Things.step
    apply spec_bind (put_spec whole room b place)
    rintro ⟨given, s'⟩ what
    simp only [uncurry_apply_pair, spec_ok]
    refine ⟨[], ?_, fun b => still b fun _ => rfl⟩
    cases given with
    | Err why => obtain ⟨rfl, -⟩ := what; exact whole.more
    | Ok before => exact what.2.2.2.1.more
  | remove b =>
    unfold Things.step
    apply spec_bind (remove_spec whole room b)
    rintro ⟨gone, s'⟩ ⟨-, -, -, -, whole', -, -⟩
    simp only [uncurry_apply_pair, spec_ok]
    exact ⟨_, whole'.more, fun b value => removing_changes_nothing _ b value⟩
  | hand_over places target =>
    unfold Things.step
    apply spec_bind (hand_over_spec whole room places target)
    rintro ⟨given, s'⟩ what
    simp only [uncurry_apply_pair, spec_ok]
    refine ⟨[], ?_, fun b => still b fun _ => rfl⟩
    cases given with
    | Err why => obtain ⟨rfl, -⟩ := what; exact whole.more
    | Ok _ => exact what.2.2.2.1.more

theorem run_is_done (steps : List (Step T)) (whole : Whole s book most) (room : most + steps.length ≤ Usize.max) :
    s.run steps ⦃ s' => ∃ acts : List (handles.Step T),
      Whole s' (acts.foldl Book.step book) (most + steps.length) ∧
        ∀ b value, handles.last b value acts = steps.foldl (made b) value ⦄ := by
  induction steps generalizing s book most with
  | nil => simpa [Things.run] using ⟨[], whole, fun _ _ => rfl⟩
  | cons one rest ih =>
    simp only [List.length_cons] at room ⊢
    unfold Things.run
    apply spec_bind (step_is_done whole (by omega) one)
    rintro s1 ⟨acts, whole1, did⟩
    apply spec_mono (ih whole1 (by omega))
    rintro s2 ⟨acts', whole2, did'⟩
    refine ⟨acts ++ acts', ?_, fun b value => ?_⟩
    · rw [List.foldl_append, show most + (rest.length + 1) = most + 1 + rest.length by omega]; exact whole2
    · have : handles.last b value (acts ++ acts') = handles.last b (handles.last b value acts) acts' := by
        simp [handles.last, List.foldl_append]
      rw [this, did, did', List.foldl_cons]

/-- What it has after some steps. -/
theorem kept {steps : List (Step T)} {s' : Things T ONES} (whole : Whole s book most)
    (room : most + steps.length ≤ Usize.max) (ran : s.run steps = ok s') :
    ∃ acts : List (handles.Step T), Whole s' (acts.foldl Book.step book) (most + steps.length) ∧
      ∀ b value, handles.last b value acts = steps.foldl (made b) value := by
  have := run_is_done steps whole room
  rw [ran] at this
  exact (spec_ok s').mp this

theorem begun (steps : List (Step T)) (room : steps.length < Usize.max) :
    (do let s ← Things.new T ONES; s.run steps) ⦃ s => ∃ book, Whole s book steps.length ⦄ := by
  apply spec_bind (new_is_whole T ONES)
  intro s whole
  apply spec_mono (run_is_done steps whole (by omega))
  rintro s' ⟨acts, whole', -⟩
  exact ⟨_, by simpa using whole'⟩

theorem After.whole {steps : List (Step T)} (after : After steps s) (room : steps.length < Usize.max) :
    ∃ book, Whole s book steps.length := by
  have := begun (ONES := ONES) steps room
  rw [after] at this
  exact (spec_ok s).mp this

/-! ## The claims -/

theorem every_step_is_done : EveryStepIsDone T := by
  intro ONES steps room
  obtain ⟨s, ran, -⟩ := answer (begun steps room)
  exact ⟨s, ran⟩

theorem each_is_in_one_place : EachIsInOnePlace T := by
  intro ONES steps s room after
  obtain ⟨book, whole⟩ := after.whole room
  exact ⟨_, _, _, whole.says, whole.both, whole.good.nodup, whole.good.on_list⟩

theorem what_it_is_in_is_there : WhatItIsInIsThere T := by
  intro ONES steps s found place members room after told b c at_
  obtain ⟨book, whole⟩ := after.whole room
  obtain ⟨rfl, rfl, rfl⟩ := whole.said told
  exact ⟨whole.inside b c at_, (whole.good.ends b).no_circle c at_⟩

theorem one_in_a_slot : OneInASlot T := by
  intro ONES steps s found place members room after told
  obtain ⟨book, whole⟩ := after.whole room
  obtain ⟨rfl, rfl, rfl⟩ := whole.said told
  exact whole.ones

theorem what_is_added_is_first : WhatIsAddedIsFirst T := by
  intro ONES steps s found place members room after told value h
  obtain ⟨book, whole⟩ := after.whole room
  obtain ⟨rfl, rfl, rfl⟩ := whole.said told
  obtain ⟨⟨given, s'⟩, did, what⟩ := answer (add_spec whole room value h)
  cases given with
  | Err why =>
    obtain ⟨same, why_⟩ := what
    have same : s' = s := same
    subst same
    exact .inl ⟨why, did, why_.imp_right fun x => ⟨x.1, x.2.1⟩⟩
  | Ok b =>
    obtain ⟨free, hb, left, whole', moved⟩ := what
    refine .inr ⟨free, b, s', did, ?_, fun x there => ?_, ?_⟩
    · rw [Book.finds, whole.keeps.sound _ (Nat.le_of_eq hb.symm)]; rfl
    · rw [hb]; exact Book.old whole.keeps.sound there
    · have unborn : s.within.hold b = none :=
        (whole.both b).mp (by rw [whole.keeps.sound _ (Nat.le_of_eq hb.symm)]; rfl)
      have h1 : Book.finds (book.step (.insert value)) = fun x => if x = b then some value else Book.finds book x := by
        funext x
        simp only [Book.finds, Book.step, left, ite_false]
        by_cases y : x = b
        · subst y; simp [hb, Life.found]
        · have : x.val ≠ book.next := fun z => y (UScalar.eq_of_val_eq (z.trans hb.symm))
          simp [y, this]
      have h2 : s'.within.list = fun k => if k = h then b :: s.within.list k else s.within.list k := by
        funext k
        have : (s.within.list k).filter (· ≠ b) = s.within.list k := by
          rw [List.filter_eq_self]
          intro x hx
          have : x ≠ b := by
            rintro rfl
            have := (whole.good.on_list _ _).mp hx
            rw [unborn] at this; cases this
          simpa using this
        rw [moved_list moved, this]
      have told' := whole'.says
      rwa [h1, show s'.within.hold = _ from funext moved.hold, h2] at told'

theorem what_is_put_is_first : WhatIsPutIsFirst T := by
  intro ONES steps s found place members room after told b h
  obtain ⟨book, whole⟩ := after.whole room
  obtain ⟨rfl, rfl, rfl⟩ := whole.said told
  obtain ⟨⟨given, s'⟩, did, what⟩ := answer (put_spec whole room b h)
  cases given with
  | Err why =>
    obtain ⟨same, why_⟩ := what
    have same : s' = s := same
    subst same
    exact .inl ⟨why, did, why_⟩
  | Ok before =>
    obtain ⟨at_, takes, free, whole', moved⟩ := what
    refine .inr ⟨before, s', did, at_, takes, free, ?_⟩
    have told' := whole'.says
    rwa [show s'.within.hold = _ from funext moved.hold,
      show s'.within.list = _ from funext (moved_list moved)] at told'

theorem what_is_in_it_goes_too : WhatIsInItGoesToo T := by
  intro ONES steps s found place members room after told b
  obtain ⟨book, whole⟩ := after.whole room
  obtain ⟨rfl, rfl, rfl⟩ := whole.said told
  obtain ⟨⟨gone, s'⟩, did, values, once, mem, order, whole', hold, list⟩ := answer (remove_spec whole room b)
  have there : ∀ x : Birth, Book.finds book x ≠ none ↔ s.within.hold x ≠ none := fun x => not_congr (whole.both x)
  refine ⟨gone, s', did, values, once, fun x => ?_, fun x => order ((there b).mp x), ?_⟩
  · rw [there]; exact mem x
  · have told' := whole'.says
    rwa [show Book.finds _ = _ from funext (Book.removed_all (births gone.val) book),
      show s'.within.hold = _ from funext hold, show s'.within.list = _ from funext list] at told'

theorem all_are_handed_over : AllAreHandedOver T := by
  intro ONES steps s found place members room after told places target nodup
  obtain ⟨book, whole⟩ := after.whole room
  obtain ⟨rfl, rfl, rfl⟩ := whole.said told
  obtain ⟨⟨given, s'⟩, did, what⟩ := answer (hand_over_spec whole room places target)
  cases given with
  | Err why =>
    obtain ⟨same, why_⟩ := what
    have same : s' = s := same
    subst same
    exact .inl ⟨why, did, why_⟩
  | Ok _ =>
    obtain ⟨free, many, apart, whole', moved, next, passing, end_⟩ := what
    obtain ⟨mem, others, there⟩ := passing.ends end_ apart whole.good
    refine .inr ⟨s', did, free, many, apart, ?_⟩
    have h1 : s'.within.hold = fun x => match s.within.hold x with
        | some h => if h ∈ places.val then some target else some h
        | none => none := by
      funext x
      rw [passing.hold]
      cases at_ : s.within.hold x with
      | none =>
        have : x ∉ moved := fun y => by
          obtain ⟨h, -, at'⟩ := (mem x).mp y
          rw [at_] at at'; cases at'
        simp [this]
      | some h =>
        have : x ∈ moved ↔ h ∈ places.val := by
          rw [mem, at_]
          exact ⟨fun ⟨h', one, y⟩ => by cases y; exact one, fun one => ⟨h, one, rfl⟩⟩
        by_cases y : h ∈ places.val <;> simp [this, y]
    have h2 : s'.within.list = fun k => if k = target then (places.val.flatMap s.within.list).reverse ++ s.within.list target
        else if k ∈ places.val then [] else s.within.list k := by
      funext k
      by_cases y : k = target
      · subst y; simp [there nodup]
      · simp [y, others k y]
    have told' := whole'.says
    rwa [h1, h2] at told'

/-! ## The numbers -/

/-- Just after it came, the book has it. -/
theorem came {value : T} {h : Holder} {b : Birth} {s' : Things T ONES} (whole : Whole s book most)
    (room : most < Usize.max) (did : s.add value h = ok (.Ok b, s')) :
    ∃ book', Whole s' book' (most + 1) ∧ b.val < book'.next ∧ book'.life b.val = .here value := by
  have := add_spec whole room value h
  rw [did] at this
  obtain ⟨-, hb, left, whole', -⟩ := (spec_ok _).mp this
  exact ⟨_, whole', by simp [Book.step, left, hb], by simp [Book.step, left, hb]⟩

theorem a_number_finds_its_thing : ANumberFindsItsThing T := by
  intro ONES before after value h s s' s'' b room begin_ did ran
  simp only [List.length_append, List.length_cons] at room
  obtain ⟨book, whole⟩ := begin_.whole (by omega)
  obtain ⟨book', whole', -, here_⟩ := came whole (by omega) did
  obtain ⟨acts, whole'', did_⟩ := kept whole' (by omega) ran
  rw [whole''.says.get b, Book.finds]
  rcases Book.here_or_gone acts _ whole'.keeps.sound b value here_ with x | x
  · rw [x, did_]; exact .inr rfl
  · rw [x]; exact .inl rfl

theorem what_is_gone_stays_gone : WhatIsGoneStaysGone T := by
  intro ONES before between after value h s s1 s2 s3 b room begin_ did ran gone ran'
  simp only [List.length_append, List.length_cons] at room
  obtain ⟨book, whole⟩ := begin_.whole (by omega)
  obtain ⟨book1, whole1, old, -⟩ := came whole (by omega) did
  obtain ⟨acts, whole2, -⟩ := kept whole1 (by omega) ran
  obtain ⟨acts', whole3, -⟩ := kept whole2 (by omega) ran'
  rw [whole2.says.get b] at gone
  rw [whole3.says.get b, Book.finds]
  exact congrArg ok (Book.none_stays_all acts' _ b.val (Nat.lt_of_lt_of_le old (Book.next_grows_all acts book1))
    (Result.ok_injective gone))

/-! ## Going through them -/

theorem before_is (whole : Whole s book most) (b : Birth) :
    ∃ found, s.before b = ok found ∧ match found with
      | none => ∀ x : Birth, Book.finds book x ≠ none → b.val ≤ x.val
      | some last => last.val < b.val ∧ Book.finds book last ≠ none ∧
          ∀ x : Birth, Book.finds book x ≠ none → x.val < b.val → x.val ≤ last.val := by
  obtain ⟨found, did, what⟩ := answer (handles.before_spec whole.keeps b)
  have all : ∀ x : Birth, Book.finds book x ≠ none →
      ∃ one ∈ s.things.things.entries.val.map handles.numbered, one.1 = x := by
    intro x hx
    obtain ⟨value, hv⟩ := Option.ne_none_iff_exists'.mp hx
    rw [Book.finds, ← whole.keeps.same] at hv
    obtain ⟨e, he, hk, -⟩ := table.Table.entry_of_has hv
    exact ⟨_, List.mem_map_of_mem he, UScalar.eq_of_val_eq (by rw [handles.numbered_val whole.keeps he, hk])⟩
  refine ⟨found, by unfold Things.before; exact did, ?_⟩
  cases found with
  | none =>
    intro x hx
    obtain ⟨one, h1, rfl⟩ := all x hx
    exact what one h1
  | some last =>
    obtain ⟨below, there, between⟩ := what
    refine ⟨below, ?_, fun x hx => ?_⟩
    · obtain ⟨one, h1, rfl⟩ := List.mem_map.mp there
      obtain ⟨e, he, rfl⟩ := List.mem_map.mp h1
      rw [Book.finds, handles.numbered_val whole.keeps he, ← whole.keeps.same, whole.keeps.ordered.has_entry e he]
      simp
    · obtain ⟨one, h1, rfl⟩ := all x hx
      exact between one h1

theorem walk_is {at_ : Birth} {met : List Birth} {now : List (Step T)} {s' : Things T ONES}
    (walk : Walk s at_ met now s') : ∀ {book most}, Whole s book most → most + now.length ≤ Usize.max →
      at_.val < book.next →
        (∃ acts : List (handles.Step T), Whole s' (acts.foldl Book.step book) (most + now.length)) ∧
        (at_ :: met).Pairwise (fun a b => b.val < a.val) ∧ (∀ b ∈ met, Book.finds book b ≠ none) ∧
        ∀ b : Birth, b.val < at_.val → Book.finds book b ≠ none → s'.get b ≠ ok none → b ∈ met := by
  induction walk with
  | @done s at_ ends =>
    intro book most whole _ _
    refine ⟨⟨[], by simpa using whole⟩, by simp, by simp, fun b lt there _ => ?_⟩
    obtain ⟨found, h1, what⟩ := before_is whole at_
    rw [ends] at h1
    have h1 := Result.ok_injective h1
    subst h1
    have := what b there
    omega
  | @next s s1 s' at_ b met now rest finds ran _ ih =>
    intro book most whole room old
    simp only [List.length_append] at room ⊢
    obtain ⟨found, h1, what⟩ := before_is whole at_
    rw [finds] at h1
    have h1 := Result.ok_injective h1
    subst h1
    obtain ⟨below, there, between⟩ := what
    obtain ⟨acts, whole1, -⟩ := kept whole (by omega) ran
    have grows := Book.next_grows_all acts book
    obtain ⟨⟨acts', whole'⟩, order, met_, rest_⟩ := ih whole1 (by omega) (by omega)
    -- Who is gone at the next one, was gone before or goes for good.
    have back : ∀ x : Birth, x.val < book.next → Book.finds (acts.foldl Book.step book) x ≠ none →
        Book.finds book x ≠ none := fun x lt h h' => h (Book.none_stays_all acts book x.val lt h')
    have lower : ∀ x ∈ met, x.val < b.val := (List.pairwise_cons.mp order).1
    refine ⟨⟨acts ++ acts', ?_⟩, ?_, ?_, fun x lt hx hx' => ?_⟩
    · rw [List.foldl_append, ← Nat.add_assoc]; exact whole'
    · refine List.pairwise_cons.mpr ⟨fun x hx => ?_, order⟩
      rcases List.mem_cons.mp hx with rfl | hx
      · exact below
      · have := lower x hx; omega
    · intro x hx
      rcases List.mem_cons.mp hx with rfl | hx
      · exact there
      · exact back x (by have := lower x hx; omega) (met_ x hx)
    · have := between x hx lt
      rcases Nat.lt_or_ge x.val b.val with less | ge
      · refine List.mem_cons_of_mem _ (rest_ x less (fun h => hx' ?_) hx')
        rw [whole'.says.get x]
        exact congrArg ok (Book.none_stays_all acts' _ x.val (by omega) h)
      · rw [UScalar.eq_of_val_eq (show x.val = b.val by omega)]; simp

theorem whoever_stays_is_met : WhoeverStaysIsMet T := by
  intro ONES steps s s' at_ met now room after there walk
  simp only [List.length_append] at room
  obtain ⟨book, whole⟩ := after.whole (by omega)
  have get : ∀ {b}, s.get b ≠ ok none ↔ Book.finds book b ≠ none := by
    intro b; rw [whole.says.get b]; exact not_congr ⟨fun h => Result.ok_injective h, fun h => by rw [h]⟩
  have old := Book.old whole.keeps.sound (get.mp there)
  obtain ⟨-, order, met_, rest⟩ := walk_is walk whole (by omega) old
  exact ⟨order, fun b hb => get.mpr (met_ b hb), fun b lt hb => rest b lt (get.mp hb)⟩

theorem all_are_gone_through : AllAreGoneThrough T := by
  intro ONES steps s found place members room after told
  obtain ⟨book, whole⟩ := after.whole room
  obtain ⟨rfl, rfl, rfl⟩ := whole.said told
  obtain ⟨all, order, there, at_, len, same⟩ := handles.goes_through whole.keeps
  refine ⟨fun h => ?_, all, order, fun b value => ?_, at_, len, ?_⟩
  · unfold Things.first; exact within.first_is whole.good h
  · rw [there, handles.get_finds whole.keeps b]
    exact ⟨fun h => Result.ok_injective h, congrArg ok⟩
  · subst same
    unfold Things.is_empty handles.Handles.is_empty table.Table.is_empty
    simp [alloc.vec.Vec.is_empty]
    exact Bool.eq_iff_iff.mpr (by simp)

end rules.things
