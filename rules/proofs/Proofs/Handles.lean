import Proofs.Table
import Claims.Handles
open Aeneas Aeneas.Std Result WP

namespace rules.handles
open rules.table (answer has_iff_key one_more fewer)

variable {T : Type}

/-! ## The book -/

/-- Numbers from the next one on are nobody's. -/
def Book.Sound (book : Book T) : Prop := ∀ b, book.next ≤ b → book.life b = .unborn

theorem Book.Sound.step {book : Book T} (sound : book.Sound) (s : Step T) : (book.step s).Sound := by
  intro b hb
  cases s with
  | insert thing =>
    unfold Book.step at hb ⊢
    dsimp only at hb ⊢
    split at hb
    · next h => rw [if_pos h]; exact sound b hb
    · next h =>
      rw [if_neg h]
      dsimp only at hb ⊢
      rw [if_neg (by omega)]
      exact sound b (by omega)
  | change birth thing =>
    simp only [Book.step] at hb ⊢
    rw [sound b hb]; split <;> rfl
  | remove birth =>
    simp only [Book.step] at hb ⊢
    rw [sound b hb]; split <;> rfl

theorem Book.next_grows (book : Book T) (s : Step T) : book.next ≤ (book.step s).next := by
  cases s <;> simp only [Book.step] <;> first | (split <;> simp) | simp

theorem Book.next_grows_all (steps : List (Step T)) (book : Book T) :
    book.next ≤ (steps.foldl Book.step book).next := by
  induction steps generalizing book with
  | nil => simp
  | cons s rest ih => exact Nat.le_trans (book.next_grows s) (ih _)

theorem Book.sound_all (steps : List (Step T)) (book : Book T) (sound : book.Sound) :
    (steps.foldl Book.step book).Sound := by
  induction steps generalizing book with
  | nil => exact sound
  | cons s rest ih => exact ih _ (sound.step s)

theorem Book.gone_stays (book : Book T) (sound : book.Sound) (s : Step T) (b : Nat)
    (gone : book.life b = .gone) : (book.step s).life b = .gone := by
  cases s with
  | insert thing =>
    simp only [Book.step]
    split
    · exact gone
    · have : b ≠ book.next := by rintro rfl; rw [sound _ (Nat.le_refl _)] at gone; cases gone
      simp [this, gone]
  | change birth thing => simp only [Book.step]; rw [gone]; split <;> rfl
  | remove birth => simp only [Book.step]; rw [gone]; split <;> rfl

theorem Book.gone_stays_all (steps : List (Step T)) (book : Book T) (sound : book.Sound) (b : Nat)
    (gone : book.life b = .gone) : (steps.foldl Book.step book).life b = .gone := by
  induction steps generalizing book with
  | nil => exact gone
  | cons s rest ih => exact ih _ (sound.step s) (book.gone_stays sound s b gone)

/-- Whoever has a number keeps it, with what is made of them, or is gone. -/
theorem Book.here_or_gone (steps : List (Step T)) (book : Book T) (sound : book.Sound) (birth : Birth)
    (thing : T) (here : book.life birth.val = .here thing) :
    (steps.foldl Book.step book).life birth.val = .here (last birth thing steps) ∨
      (steps.foldl Book.step book).life birth.val = .gone := by
  induction steps generalizing book thing with
  | nil => exact .inl here
  | cons s rest ih =>
    simp only [List.foldl_cons]
    cases s with
    | insert other =>
      refine ih _ (sound.step _) thing ?_
      simp only [Book.step]
      split
      · exact here
      · have : birth.val ≠ book.next := by
          intro h; rw [sound _ (Nat.le_of_eq h.symm)] at here; cases here
        simp [this, here]
    | change b new =>
      by_cases h : b = birth
      · subst h
        have := ih (book.step (.change b new)) (sound.step _) new (by simp [Book.step, here, Life.changed])
        simpa [last] using this
      · have h' : birth.val ≠ b.val := fun x => h (UScalar.eq_of_val_eq x.symm)
        have := ih (book.step (.change b new)) (sound.step _) thing (by simp [Book.step, h', here])
        simpa [last, h] using this
    | remove b =>
      by_cases h : b = birth
      · subst h
        exact .inr (Book.gone_stays_all rest _ (sound.step _) _ (by simp [Book.step, here, Life.removed]))
      · have h' : birth.val ≠ b.val := fun x => h (UScalar.eq_of_val_eq x.symm)
        have := ih (book.step (.remove b)) (sound.step _) thing (by simp [Book.step, h', here])
        simpa [last] using this

/-! ## The code keeps such a book -/

/-- The code has what the book says, and at most so many things. -/
structure Keeps (h : Handles T) (book : Book T) (most : Nat) : Prop where
  ordered : h.things.Ordered
  next : h.next.val = book.next
  sound : book.Sound
  same : ∀ b, h.things.has b = (book.life b).found
  fits : h.things.entries.length ≤ most

/-- The key of a number is that number. -/
@[step]
theorem key_spec (birth : Birth) : birth.key ⦃ k => k.val = birth.val ⦄ := by
  simp only [Birth.key, spec_ok]
  exact UScalar.cast_val_mod_pow_greater_numBits_eq .U128 birth (by simp)

theorem never : core.num.U64.MAX.val = NEVER := by
  simp [NEVER, U64.rMax]

theorem at_most_never (n : U64) : n.val ≤ NEVER := by
  have := n.hBounds
  simp only [NEVER]
  scalar_tac

theorem limited_keeps_a_book (T : Type) (in_all : U64) :
    Handles.limited T in_all ⦃ h => Keeps h (Book.empty T in_all.val) 0 ⦄ := by
  unfold Handles.limited
  obtain ⟨t, ht, ordered, empty⟩ := table.new_is_empty (T := T)
  simp only [ht, bind_ok]
  step as ⟨i, hi⟩
  · rw [never]; exact at_most_never in_all
  refine ⟨ordered, ?_, fun _ _ => rfl, fun b => by simp [empty, Book.empty, Life.found], ?_⟩
  · simp only [Book.empty, NEVER, hi, U64.rMax]
  · have none : t.keys = [] := List.eq_nil_iff_forall_not_mem.mpr fun k hk => has_iff_key.mp hk (empty k)
    simpa [table.Table.keys] using none

/-- `insert` gives the next number, which nobody ever had, or the thing itself when none is left. -/
theorem insert_does_the_step {h : Handles T} {book : Book T} {most : Nat} (keeps : Keeps h book most)
    (thing : T) (room : most < Usize.max) :
    h.insert thing ⦃ given h' => Keeps h' (book.step (.insert thing)) (most + 1) ∧
      match given with
      | .Ok birth => birth.val = book.next ∧ book.next ≠ NEVER
      | .Err back => back = thing ∧ book.next = NEVER ∧ h' = h ⦄ := by
  unfold Handles.insert
  by_cases full : h.next = core.num.U64.MAX
  · have none : book.next = NEVER := by rw [← keeps.next, full, never]
    rw [if_pos full]
    simp only [spec_ok, uncurry'_pair, Book.step, none, ite_true, and_self, and_true]
    exact ⟨keeps.ordered, by rw [keeps.next, none], keeps.sound, keeps.same,
      Nat.le_succ_of_le keeps.fits⟩
  · have left : book.next ≠ NEVER := by
      rw [← keeps.next, ← never]; exact fun x => full (UScalar.eq_of_val_eq x)
    rw [if_neg full]
    step as ⟨k, hk⟩
    have fits := keeps.fits
    apply spec_bind (table.insert_changes_one_key h.things keeps.ordered k thing (by scalar_tac))
    rintro ⟨before, t⟩ ⟨-, ordered, now⟩
    have := keeps.next
    step as ⟨n, hn⟩
    · have := at_most_never h.next
      have : NEVER = U64.max := by simp [NEVER, U64.max, U64.numBits, UScalarTy.numBits]
      have : (1#u64).val = 1 := rfl
      omega
    refine ⟨⟨ordered, ?_, keeps.sound.step _, fun b => ?_, ?_⟩, keeps.next, left⟩
    · simp [Book.step, left, hn, this]
    · simp only [now, hk, keeps.next, Book.step, left, ite_false]
      split
      · rfl
      · exact keeps.same b
    · refine Nat.le_trans (one_more ordered k.val ?_) (Nat.succ_le_succ fits)
      intro b there
      rw [now] at there
      by_cases x : b = k.val
      · exact .inl x
      · rw [if_neg x] at there; exact .inr there

/-- `get` finds what the book has for the number. -/
theorem get_finds {h : Handles T} {book : Book T} {most : Nat} (keeps : Keeps h book most)
    (birth : Birth) : h.get birth = ok (book.life birth.val).found := by
  have : h.get birth ⦃ found => found = (book.life birth.val).found ⦄ := by
    unfold Handles.get
    step as ⟨k, hk⟩
    apply spec_mono (table.get_gives_what_is_there _ keeps.ordered k)
    intro found hf
    rw [hf, hk, keeps.same]
  obtain ⟨found, h1, h2⟩ := answer this
  rw [h1, h2]

/-- What is written through `get_mut` is written to that thing, and to no other. -/
theorem get_mut_spec {h : Handles T} {book : Book T} {most : Nat} (keeps : Keeps h book most)
    (birth : Birth) :
    h.get_mut birth ⦃ found back => found = (book.life birth.val).found ∧
      (∀ thing, (book.life birth.val).found ≠ none →
        Keeps (back (some thing)) (book.step (.change birth thing)) most) ∧
      ((book.life birth.val).found = none → back none = h) ⦄ := by
  unfold Handles.get_mut
  step as ⟨k, hk⟩
  apply spec_bind (table.get_mut_changes_one_key _ keeps.ordered k)
  rintro ⟨found, back⟩ ⟨hf, write, nothing⟩
  rw [hk] at hf write nothing
  rw [keeps.same] at hf write nothing
  change spec (ok (found, fun o => ({ things := back o, next := h.next } : Handles T))) _
  simp only [spec_ok, uncurry'_pair]
  refine ⟨hf, fun thing there => ?_, fun none => by rw [nothing none]⟩
  obtain ⟨ordered, now⟩ := write thing there
  refine ⟨ordered, keeps.next, keeps.sound.step _, fun b => ?_, ?_⟩
  · dsimp only [Book.step]
    rw [now]
    split
    · next x =>
      subst x
      cases hl : book.life birth.val with
      | here t => rfl
      | _ => rw [hl] at there; exact absurd rfl there
    · exact keeps.same b
  · refine Nat.le_trans (fewer ordered fun b there' => ?_) keeps.fits
    rw [now] at there'
    split at there'
    · next x => rw [x, keeps.same]; exact there
    · exact there'

/-- `remove` gives the thing of the number, and that number finds nothing from then on. -/
theorem remove_does_the_step {h : Handles T} {book : Book T} {most : Nat} (keeps : Keeps h book most)
    (birth : Birth) :
    h.remove birth ⦃ gone h' => gone = (book.life birth.val).found ∧
      Keeps h' (book.step (.remove birth)) most ⦄ := by
  unfold Handles.remove
  step as ⟨k, hk⟩
  apply spec_bind (table.remove_changes_one_key _ keeps.ordered k)
  rintro ⟨gone, t⟩ ⟨hg, ordered, now⟩
  rw [hk] at hg now
  change spec (ok (gone, ({ things := t, next := h.next } : Handles T))) _
  simp only [spec_ok, uncurry'_pair]
  refine ⟨by rw [hg, keeps.same], ordered, keeps.next, keeps.sound.step _, fun b => ?_, ?_⟩
  · dsimp only [Book.step]
    rw [now]
    split
    · cases book.life b <;> rfl
    · exact keeps.same b
  · refine Nat.le_trans (fewer ordered fun b there => ?_) keeps.fits
    rw [now] at there
    split at there
    · exact absurd rfl there
    · exact there

/-! ## Any number of steps -/

theorem step_is_done {h : Handles T} {book : Book T} {most : Nat} (keeps : Keeps h book most)
    (room : most < Usize.max) (s : Step T) :
    h.step s ⦃ h' => Keeps h' (book.step s) (most + 1) ⦄ := by
  have more {h : Handles T} {book : Book T} (k : Keeps h book most) : Keeps h book (most + 1) :=
    ⟨k.ordered, k.next, k.sound, k.same, Nat.le_succ_of_le k.fits⟩
  cases s with
  | insert thing =>
    unfold Handles.step
    apply spec_bind (insert_does_the_step keeps thing room)
    rintro ⟨given, h'⟩ ⟨k, -⟩
    simpa using k
  | change birth thing =>
    unfold Handles.step
    apply spec_bind (get_mut_spec keeps birth)
    rintro ⟨found, back⟩ ⟨hf, write, nothing⟩
    cases hl : (book.life birth.val).found with
    | none =>
      rw [hl] at hf
      subst hf
      change spec (ok (back none)) _
      rw [spec_ok, nothing hl]
      have same : book.step (.change birth thing) = book := by
        simp only [Book.step]
        congr 1
        funext b
        split
        · next x => subst x; cases h : book.life birth.val <;> simp_all [Life.changed, Life.found]
        · rfl
      rw [same]; exact more keeps
    | some t =>
      rw [hl] at hf
      subst hf
      change spec (ok (back (some thing))) _
      rw [spec_ok]
      exact more (write thing (by rw [hl]; simp))
  | remove birth =>
    unfold Handles.step
    apply spec_bind (remove_does_the_step keeps birth)
    rintro ⟨gone, h'⟩ ⟨-, k⟩
    simpa using more k

theorem run_is_done (steps : List (Step T)) {h : Handles T} {book : Book T} {most : Nat}
    (keeps : Keeps h book most) (room : most + steps.length ≤ Usize.max) :
    h.run steps ⦃ h' => Keeps h' (steps.foldl Book.step book) (most + steps.length) ⦄ := by
  induction steps generalizing h book most with
  | nil => simpa [Handles.run] using keeps
  | cons s rest ih =>
    simp only [List.length_cons] at room ⊢
    unfold Handles.run
    apply spec_bind (step_is_done keeps (by omega) s)
    intro h' k
    have := ih k (by omega)
    rwa [show most + (rest.length + 1) = most + 1 + rest.length by omega]

/-- What the code has after some steps. -/
theorem kept {steps : List (Step T)} {h h' : Handles T} {book : Book T} {most : Nat}
    (keeps : Keeps h book most) (room : most + steps.length ≤ Usize.max)
    (ran : h.run steps = ok h') : Keeps h' (steps.foldl Book.step book) (most + steps.length) := by
  have := run_is_done steps keeps room
  rw [ran] at this
  exact (spec_ok h').mp this

theorem begun (T : Type) (in_all : U64) (steps : List (Step T)) (room : steps.length < Usize.max) :
    (do let h ← Handles.limited T in_all; h.run steps) ⦃ h =>
      Keeps h (steps.foldl Book.step (Book.empty T in_all.val)) steps.length ⦄ := by
  apply spec_bind (limited_keeps_a_book T in_all)
  intro h k
  simpa using run_is_done steps k (by omega)

theorem After.keeps {in_all : U64} {steps : List (Step T)} {h : Handles T}
    (after : After T in_all steps h) (room : steps.length < Usize.max) :
    Keeps h (steps.foldl Book.step (Book.empty T in_all.val)) steps.length := by
  have := begun T in_all steps room
  rw [after] at this
  exact (spec_ok h).mp this

/-! ## The claims -/

theorem every_step_is_done : EveryStepIsDone T := by
  intro in_all steps room
  obtain ⟨h, ran, -⟩ := answer (begun T in_all steps room)
  exact ⟨h, ran⟩

theorem what_is_there_is_found : WhatIsThereIsFound T := by
  intro in_all steps h room after birth
  exact get_finds (after.keeps room) birth

/-- Just after it came, the book has it. -/
theorem came {h h' : Handles T} {book : Book T} {most : Nat} (keeps : Keeps h book most)
    (room : most < Usize.max) {thing : T} {birth : Birth} (did : h.insert thing = ok (.Ok birth, h')) :
    Keeps h' (book.step (.insert thing)) (most + 1) ∧ birth.val = book.next ∧
      (book.step (.insert thing)).next = book.next + 1 ∧
      (book.step (.insert thing)).life birth.val = .here thing := by
  have := insert_does_the_step keeps thing room
  rw [did] at this
  obtain ⟨k, hb, left⟩ := (spec_ok _).mp this
  exact ⟨k, hb, by simp [Book.step, left], by simp [Book.step, left, hb]⟩

theorem nothing_else_is_reached : NothingElseIsReached T := by
  intro in_all before after thing h birth h' h'' room begin_ did ran
  simp only [List.length_append, List.length_cons] at room
  obtain ⟨k, -, -, here⟩ := came (begin_.keeps (by omega)) (by omega) did
  have k' := kept k (by omega) ran
  rw [get_finds k' birth]
  rcases Book.here_or_gone after _ k.sound birth thing here with x | x <;> rw [x]
  · exact .inl rfl
  · exact .inr rfl

theorem what_is_gone_stays_gone : WhatIsGoneStaysGone T := by
  intro in_all before between after thing h birth h1 h2 h3 room begin_ did ran gone ran'
  simp only [List.length_append, List.length_cons] at room
  obtain ⟨k, -, -, here⟩ := came (begin_.keeps (by omega)) (by omega) did
  have k2 := kept k (by omega) ran
  have k3 := kept k2 (by omega) ran'
  rw [get_finds k2 birth] at gone
  rw [get_finds k3 birth]
  rcases Book.here_or_gone between _ k.sound birth thing here with x | x
  · rw [x] at gone; simp [Life.found] at gone
  · rw [Book.gone_stays_all after _ k2.sound _ x]; rfl

theorem what_is_taken_is_gone : WhatIsTakenIsGone T := by
  intro in_all steps h birth room after
  have k := after.keeps room
  obtain ⟨⟨taken, h'⟩, did, what⟩ := answer (remove_does_the_step k birth)
  obtain ⟨rfl, k'⟩ := what
  refine ⟨_, h', get_finds k birth, did, ?_⟩
  rw [get_finds k' birth]
  simp only [Book.step, ite_true]
  cases (List.foldl Book.step (Book.empty T in_all.val) steps).life birth.val <;> rfl

theorem handles_are_in_order : HandlesAreInOrder T := by
  intro in_all before between one other h first h' h'' second h3 room begin_ did ran did'
  simp only [List.length_append, List.length_cons] at room
  obtain ⟨k, hf, hn, -⟩ := came (begin_.keeps (by omega)) (by omega) did
  have k' := kept k (by omega) ran
  obtain ⟨-, hs, -⟩ := came k' (by omega) did'
  have := Book.next_grows_all between _ |>.trans (Nat.le_of_eq hs.symm)
  omega

theorem only_what_is_meant_goes : OnlyWhatIsMeantGoes T := by
  intro in_all steps h birth other thing h' room after ne did
  have k := after.keeps room
  have ne : other.val ≠ birth.val := fun x => ne (UScalar.eq_of_val_eq x)
  have rest (s : Step T) (did : h.step s = ok h') (same : ∀ book : Book T,
      (book.step s).life other.val = book.life other.val) : h'.get other = h.get other := by
    have k' := step_is_done k room s
    rw [did] at k'
    rw [get_finds k other, get_finds ((spec_ok h').mp k') other, same]
  rcases did with did | did
  · exact rest _ did fun book => by simp [Book.step, ne]
  · exact rest _ did fun book => by simp [Book.step, ne]

theorem only_the_end_refuses : OnlyTheEndRefuses T := by
  intro in_all steps h thing room after
  have k := after.keeps room
  have : h.left ⦃ left => left.val = NEVER - h.next.val ⦄ := by
    unfold Handles.left
    step as ⟨left, hl⟩
    · rw [never]; exact at_most_never _
    · simp [hl, NEVER, U64.rMax]
  obtain ⟨left, hl, is⟩ := answer this
  refine ⟨left, hl, ?_⟩
  have most := at_most_never h.next
  obtain ⟨⟨given, h'⟩, did, k', what⟩ := answer (insert_does_the_step k thing room)
  have next := k.next
  cases given with
  | Ok birth =>
    obtain ⟨-, x⟩ := what
    rw [if_neg (by omega)]
    exact ⟨birth, h', did⟩
  | Err back =>
    obtain ⟨rfl, x, rfl⟩ := what
    rw [if_pos (by omega)]
    exact did

/-- The number that an entry has for a key. -/
def numbered (e : table.Entry T) : Birth × T := (UScalar.cast .U64 e.key, e.value)

theorem numbered_val {h : Handles T} {book : Book T} {most : Nat} (keeps : Keeps h book most)
    {e : table.Entry T} (there : e ∈ h.things.entries.val) : (numbered e).1.val = e.key.val := by
  have has := keeps.ordered.has_entry e there
  have : e.key.val < h.next.val := by
    rw [keeps.next]
    rcases Nat.lt_or_ge e.key.val book.next with x | x
    · exact x
    · rw [keeps.same, keeps.sound _ x] at has; cases has
  have := h.next.hBounds
  simp only [numbered, UScalar.cast_val_eq]
  exact Nat.mod_eq_of_lt (by omega)

/-- `before` finds the one next to it, among those that the table has. -/
theorem before_spec {h : Handles T} {book : Book T} {most : Nat} (k : Keeps h book most) (birth : Birth) :
    h.before birth ⦃ found => match found with
      | none => ∀ one ∈ h.things.entries.val.map numbered, birth.val ≤ one.1.val
      | some last => last.val < birth.val ∧ last ∈ (h.things.entries.val.map numbered).map (·.1) ∧
          ∀ one ∈ h.things.entries.val.map numbered, one.1.val < birth.val → one.1.val ≤ last.val ⦄ := by
  have val {e : table.Entry T} := numbered_val k (e := e)
  unfold Handles.before
  step as ⟨key, hkey⟩
  apply spec_bind (table.before_is_next_to_it h.things k.ordered key)
  intro found what
  have nothing {e : table.Entry T} (he : e ∈ h.things.entries.val) : h.things.has e.key.val ≠ none := by
    rw [k.ordered.has_entry e he]; simp
  cases found with
  | none =>
    simp only [spec_ok, List.mem_map]
    rintro _ ⟨e, he, rfl⟩
    rw [val he, ← hkey]
    by_contra x
    exact nothing he (what _ (by omega))
  | some last =>
    obtain ⟨below, has, between⟩ := what
    obtain ⟨last', there, hk, hv⟩ := table.Table.entry_of_has has
    have same : (numbered last').1 = UScalar.cast .U64 last.key := by
      simp only [numbered]; rw [UScalar.eq_of_val_eq hk]
    have hlast : (UScalar.cast .U64 last.key : Birth).val = last.key.val := by
      rw [← same, val there, hk]
    simp only [lift, bind_ok, spec_ok, List.mem_map]
    refine ⟨by omega, ⟨_, ⟨last', there, rfl⟩, same⟩, ?_⟩
    rintro _ ⟨e, he, rfl⟩ x
    rw [val he] at x ⊢
    by_contra y
    exact nothing he (between _ (by omega) (by omega))

/-- Those that `at` gives, one after the other. -/
theorem goes_through {h : Handles T} {book : Book T} {most : Nat} (k : Keeps h book most) :
    ∃ all : List (Birth × T), all.Pairwise (fun a b => a.1.val < b.1.val) ∧
      (∀ birth thing, (birth, thing) ∈ all ↔ h.get birth = ok (some thing)) ∧
      (∀ place, h.at place = ok all[place.val]?) ∧ (∃ n, h.len = ok n ∧ n.val = all.length) ∧
      all = h.things.entries.val.map numbered := by
  have val {e : table.Entry T} := numbered_val k (e := e)
  refine ⟨h.things.entries.val.map numbered, ?_, ?_, ?_, ?_, ?_⟩
  · have := k.ordered
    unfold table.Table.Ordered table.Table.keys at this
    rw [List.pairwise_map] at this ⊢
    exact this.imp_of_mem fun ha hb x => by rwa [val ha, val hb]
  · intro birth thing
    rw [get_finds k birth, ← k.same, List.mem_map]
    constructor
    · rintro ⟨e, he, x⟩
      have hv := val he
      rw [x] at hv
      have := k.ordered.has_entry e he
      rw [← hv] at this
      rw [this]
      cases x; rfl
    · intro x
      obtain ⟨e, he, hk, hv⟩ := table.Table.entry_of_has (Result.ok_injective x)
      refine ⟨e, he, Prod.ext (UScalar.eq_of_val_eq ?_) hv⟩
      rw [val he, hk]
  · intro place
    have : h.at place ⦃ found => found = (h.things.entries.val.map numbered)[place.val]? ⦄ := by
      unfold Handles.at
      apply spec_bind (table.at_goes_through_all h.things place)
      rintro found rfl
      rw [List.getElem?_map]
      cases h.things.entries.val[place.val]? with
      | none => simp
      | some e => simp [numbered, lift]
    obtain ⟨found, h1, h2⟩ := answer this
    rw [h1, h2]
  · obtain ⟨n, h1, h2⟩ := answer (table.len_counts_all h.things)
    exact ⟨n, h1, by simpa [table.Table.keys] using h2⟩
  · rfl

theorem all_are_gone_through : AllAreGoneThrough T := by
  intro in_all steps h room after
  have k := after.keeps room
  obtain ⟨all, order, there, at_, len, rfl⟩ := goes_through k
  exact ⟨_, order, there, at_, len, fun birth => answer (before_spec k birth)⟩

end rules.handles
