import Proofs.ThingsGoing
open Aeneas Aeneas.Std Result WP

/-! Each function of `Things`, and then any number of steps. -/

namespace rules.things
open rules.handles rules.within
open rules.table (answer)

variable {T : Type} {ONES : U8} {s : Things T ONES} {book : Book T} {most : Nat}

/-! ## The questions -/

theorem takes_one_spec (h : Holder) : takes_one h ONES ⦃ one => one = true ↔ TakesOne ONES h ⦄ := by
  unfold takes_one
  cases h with
  | Member c => simp [TakesOne]
  | Other kind b => simp [TakesOne]

/-- Two places are the same if the code says so. -/
theorem same_place (a b : Holder) :
    within.Holder.Insts.CoreCmpPartialEqHolder.eq a b ⦃ same => same = true ↔ a = b ⦄ := by
  unfold within.Holder.Insts.CoreCmpPartialEqHolder.eq
  cases a <;> cases b <;>
    simp [within.Holder.read_discriminant, handles.Birth.Insts.CoreCmpPartialEqBirth.eq]
  rename_i kind b kind' b'
  by_cases h : kind = kind' <;> simp [h, lift]

theorem refuses_spec (whole : Whole s book most) (h : Holder) :
    s.refuses h ⦃ why => match why with
      | none => ∀ why, ¬ Refuses ONES (Book.finds book) s.within.list h why
      | some why => Refuses ONES (Book.finds book) s.within.list h why ⦄ := by
  unfold Things.refuses
  cases h with
  | Member c =>
    simp only [handles.get_finds whole.keeps, bind_ok]
    cases hc : (book.life c.val).found with
    | none => simpa using Refuses.gone hc
    | some t =>
      simp only [spec_ok]
      intro why no
      cases no with
      | gone none_ => rw [Book.finds, hc] at none_; cases none_
      | taken one _ => obtain ⟨_, _, x, _⟩ := one; cases x
  | Other kind b =>
    simp only [within.first_is whole.good, bind_ok]
    cases hl : s.within.list (.Other kind b) with
    | nil =>
      simp only [List.head?_nil, spec_ok]
      intro why no
      cases no with
      | taken _ full => exact full hl
    | cons x rest =>
      simp only [List.head?_cons]
      apply spec_bind (takes_one_spec (ONES := ONES) (.Other kind b))
      intro one hone
      by_cases y : one = true
      · simp only [y, ite_true, spec_ok]
        exact .taken (hone.mp y) (by rw [hl]; simp)
      · simp only [y, Bool.false_eq_true, ite_false, spec_ok]
        intro why no
        cases no with
        | taken one _ => exact y (hone.mpr one)

/-! ## Something new, and a move -/

theorem not_refused {found : Birth → Option T} {members : Holder → List Birth} {h : Holder}
    (free : ∀ why, ¬ Refuses ONES found members h why) :
    (∀ c, h = .Member c → found c ≠ none) ∧ (TakesOne ONES h → members h = []) :=
  ⟨fun c x y => free .Gone (by subst x; exact .gone y), fun one => by by_contra full; exact free _ (.taken one full)⟩

theorem add_spec (whole : Whole s book most) (room : most < Usize.max) (value : T) (h : Holder) :
    s.add value h ⦃ given s' => match given with
      | .Err why => s' = s ∧ (Refuses ONES (Book.finds book) s.within.list h why ∨
          why = .Full ∧ (∀ why, ¬ Refuses ONES (Book.finds book) s.within.list h why) ∧
            book.next = handles.NEVER)
      | .Ok b => (∀ why, ¬ Refuses ONES (Book.finds book) s.within.list h why) ∧ b.val = book.next ∧
          book.next ≠ handles.NEVER ∧ Whole s' (book.step (.insert value)) (most + 1) ∧
          Moved s.within s'.within b h ⦄ := by
  unfold Things.add
  apply spec_bind (refuses_spec whole h)
  intro why hwhy
  cases why with
  | some why => simpa using Or.inl hwhy
  | none =>
    simp only []
    apply spec_bind (handles.insert_does_the_step whole.keeps value room)
    rintro ⟨given, things⟩ ⟨keeps, what⟩
    cases given with
    | Err back =>
      obtain ⟨-, full, same⟩ := what
      have same : things = s.things := same
      subst same
      simp only [uncurry_apply_pair, spec_ok, uncurry'_pair, true_and]
      exact .inr ⟨hwhy, full⟩
    | Ok b =>
      obtain ⟨hb, left⟩ := what
      obtain ⟨inside, ones⟩ := not_refused hwhy
      have unborn : (book.life b.val).found = none := by
        rw [whole.keeps.sound _ (Nat.le_of_eq hb.symm)]; rfl
      have nowhere : s.within.hold b = none := (whole.both b).mp unborn
      have free : ∀ c, h = .Member c → ¬ Leads s.within.hold c b := by
        intro c hc leads
        have : ∀ {x y}, Leads s.within.hold x y → (book.life y.val).found = none →
            (book.life x.val).found ≠ none → False := by
          intro x y l
          induction l with
          | here => exact fun gone there => there gone
          | over at_ _ ih => exact fun gone _ => ih gone (whole.inside _ _ at_)
        exact this leads unborn (inside c hc)
      simp only [uncurry_apply_pair]
      apply spec_bind (within.put_spec whole.good room b h)
      rintro ⟨went, w'⟩ put
      cases went with
      | Err e => obtain ⟨⟨c, hc, leads⟩, -⟩ := put; exact absurd leads (free c hc)
      | Ok before =>
        obtain ⟨-, -, good, moved⟩ := put
        simp only [uncurry_apply_pair, spec_ok, uncurry'_pair]
        have life : ∀ x : Birth, ((book.step (.insert value)).life x.val).found =
            if x = b then some value else (book.life x.val).found := by
          intro x
          simp only [Book.step, left, ite_false]
          by_cases y : x = b
          · subst y; simp [hb, Life.found]
          · have : x.val ≠ book.next := fun z => y (UScalar.eq_of_val_eq (z.trans hb.symm))
            simp [y, this]
        refine ⟨hwhy, hb, left, ⟨keeps, good, fun x => ?_, fun x c at_ => ?_, fun k one => ?_⟩, moved⟩
        · rw [life, moved.hold]
          by_cases y : x = b
          · simp [y]
          · simp only [y, ite_false]; exact whole.both x
        · rw [life]
          split
          · simp
          · rw [moved.hold] at at_
            split at at_
            · exact inside c (Option.some.inj at_)
            · exact whole.inside x c at_
        · dsimp only
          rw [moved_list moved]
          split
          · next y => subst y; rw [ones one]; simp
          · exact Nat.le_trans (List.length_filter_le _ _) (whole.ones k one)

theorem put_spec (whole : Whole s book most) (room : most < Usize.max) (b : Birth) (h : Holder) :
    s.put b h ⦃ given s' => match given with
      | .Err why => s' = s ∧ (why = .Gone ∧ s.within.hold b = none ∨
          s.within.hold b ≠ none ∧ s.within.hold b ≠ some h ∧
            Refuses ONES (Book.finds book) s.within.list h why ∨
          why = .InItself ∧ ∃ c, h = .Member c ∧ Leads s.within.hold c b)
      | .Ok before => s.within.hold b = some before ∧
          (before = h ∨ ∀ why, ¬ Refuses ONES (Book.finds book) s.within.list h why) ∧
          (∀ c, h = .Member c → ¬ Leads s.within.hold c b) ∧
          Whole s' book most ∧ Moved s.within s'.within b h ⦄ := by
  unfold Things.put
  simp only [within.holder_is whole.good.ordered, bind_ok]
  cases at_ : s.within.hold b with
  | none => simp
  | some before =>
    simp only []
    -- What is left once the place takes the thing.
    have go : (before = h ∨ ∀ why, ¬ Refuses ONES (Book.finds book) s.within.list h why) →
        (do
          let (r, w) ← s.within.put b h
          match r with
          | core.result.Result.Ok _ => ok (core.result.Result.Ok before, { s with within := w })
          | core.result.Result.Err _ =>
            ok (core.result.Result.Err Refused.InItself, { s with within := w })) ⦃ given s' =>
          match given with
          | .Err why => s' = s ∧ (why = .Gone ∧ some before = none ∨
              some before ≠ none ∧ some before ≠ some h ∧
                Refuses ONES (Book.finds book) s.within.list h why ∨
              why = .InItself ∧ ∃ c, h = .Member c ∧ Leads s.within.hold c b)
          | .Ok was => some before = some was ∧
              (was = h ∨ ∀ why, ¬ Refuses ONES (Book.finds book) s.within.list h why) ∧
              (∀ c, h = .Member c → ¬ Leads s.within.hold c b) ∧
              Whole s' book most ∧ Moved s.within s'.within b h ⦄ := by
      intro takes
      apply spec_bind (within.put_spec whole.good room b h)
      rintro ⟨went, w'⟩ put
      cases went with
      | Err e =>
        obtain ⟨circle, same⟩ := put
        have same : w' = s.within := same
        subst same
        simp only [uncurry_apply_pair, spec_ok, uncurry'_pair, true_and]
        exact .inr (.inr circle)
      | Ok was =>
        obtain ⟨-, free, good, moved⟩ := put
        simp only [uncurry_apply_pair, spec_ok, uncurry'_pair]
        have still : ∀ x, w'.hold x = none ↔ s.within.hold x = none := by
          intro x; rw [moved.hold]
          split
          · next y => subst y; simp [at_]
          · rfl
        refine ⟨trivial, takes, free, ⟨whole.keeps, ?_, fun x => ?_, fun x c hx => ?_, fun k one => ?_⟩, moved⟩
        · exact whole.good.refit good fun x hx y => hx ((still x).mpr y)
        · rw [still]; exact whole.both x
        · rw [moved.hold] at hx
          split at hx
          · have hc := Option.some.inj hx
            rcases takes with same | takes
            · exact whole.inside b c (by rw [at_, same, hc])
            · exact (not_refused takes).1 c hc
          · exact whole.inside x c hx
        · dsimp only
          rw [moved_list moved]
          split
          · next y =>
            subst y
            have : (s.within.list k).filter (· ≠ b) = [] := by
              rcases takes with same | takes
              · have hb : b ∈ s.within.list k := (whole.good.on_list _ _).mpr (by rw [at_, same])
                have := whole.ones k one
                match hl : s.within.list k with
                | [] => rfl
                | [x] => rw [hl] at hb; simp at hb; simp [hb]
                | x :: y :: rest => rw [hl] at this; simp at this
              · rw [(not_refused takes).2 one]; rfl
            rw [this]; simp
          · exact Nat.le_trans (List.length_filter_le _ _) (whole.ones k one)
    apply spec_bind (same_place before h)
    intro same hsame
    apply spec_bind (Pₘ := fun why => match why with
      | none => before = h ∨ ∀ why, ¬ Refuses ONES (Book.finds book) s.within.list h why
      | some why => before ≠ h ∧ Refuses ONES (Book.finds book) s.within.list h why)
    · by_cases y : same = true
      · simp only [y, ite_true, spec_ok]
        exact .inl (hsame.mp y)
      · simp only [y, Bool.false_eq_true, ite_false]
        apply spec_mono (refuses_spec whole h)
        intro why hwhy
        cases why with
        | none => exact .inr hwhy
        | some why => exact ⟨fun x => y (hsame.mpr x), hwhy⟩
    · intro why hwhy
      cases why with
      | none => exact go hwhy
      | some why =>
        simp only [spec_ok, uncurry'_pair, true_and]
        exact .inr (.inl ⟨by simp, by simpa using hwhy.1, hwhy.2⟩)

/-- One thing goes, and what it was is written down. -/
theorem goes_spec {s' : Things T ONES} {w' : Nat} (keeps : Keeps s'.things book w')
    (good : Good s'.within most) (b : Birth) (gone : alloc.vec.Vec (Birth × T))
    (room : gone.val.length < Usize.max) (value : T) (there : (book.life b.val).found = some value) :
    s'.goes b gone ⦃ s'' gone' => gone'.val = gone.val ++ [(b, value)] ∧
      Keeps s''.things (book.step (.remove b)) w' ∧ Good s''.within most ∧ Taken s'.within s''.within b ⦄ := by
  unfold Things.goes
  apply spec_bind (within.take_spec good b)
  rintro ⟨before, w1⟩ ⟨-, good1, taken⟩
  apply spec_bind (handles.remove_does_the_step keeps b)
  rintro ⟨found, h1⟩ ⟨hf, keeps1⟩
  have hf : found = some value := hf.trans there
  subst hf
  simp only [uncurry_apply_pair]
  step as ⟨gone1, hgone1⟩
  exact ⟨hgone1, keeps1, good1, taken⟩

end rules.things
