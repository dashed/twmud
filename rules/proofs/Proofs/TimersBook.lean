import Proofs.Timers
open Aeneas Aeneas.Std Result WP

namespace rules.timers
open rules.table (answer)

variable {T : Type}

/-! ## What a kept book says -/

theorem Timer.first_or_other {one other : Timer} (ne : one ≠ other) :
    one.is_before other ∨ other.is_before one := by
  obtain ⟨d, n⟩ := one
  obtain ⟨d', n'⟩ := other
  have number : n.val = n'.val → n = n' := fun h => UScalar.eq_of_val_eq h
  cases d with
  | Pulse d => cases d' with
    | Pulse d' =>
      have due : d.val = d'.val → d = d' := fun h => UScalar.eq_of_val_eq h
      simp only [Timer.is_before]
      by_contra h
      exact ne (by rw [due (by omega), number (by omega)])
    | Time d' => exact .inl trivial
  | Time d => cases d' with
    | Pulse d' => exact .inr trivial
    | Time d' =>
      have due : d.val = d'.val → d = d' := fun h => IScalar.eq_of_val_eq h
      simp only [Timer.is_before]
      by_contra h
      exact ne (by rw [due (by omega), number (by omega)])

/-- The last step, and what was before it. -/
theorem Book.Kept.last {steps : List (Step T)} {s : Step T} {all : List (Answer T)} {after : Book T}
    (kept : Book.Kept (steps ++ [s]) all after) : ∃ answers answer book, all = answers ++ [answer] ∧
      Book.Kept steps answers book ∧ book.Does s answer after := by
  generalize h : steps ++ [s] = whole at kept
  cases kept with
  | start => simp at h
  | step kept does =>
    obtain ⟨rfl, same⟩ := List.append_inj' h rfl
    cases same
    exact ⟨_, _, _, rfl, kept, does⟩

theorem Book.Kept.length {steps : List (Step T)} {answers : List (Answer T)} {book : Book T}
    (kept : Book.Kept steps answers book) : answers.length = steps.length := by
  induction kept with
  | start => rfl
  | step _ _ ih => simp [ih]

/-- Whoever had a number and waits no more never waits again. -/
theorem Book.Does.stays_away {book after : Book T} {s : Step T} {answer : Answer T}
    (does : book.Does s answer after) {timer : Timer} (old : timer.number.val < book.asked)
    (away : book.waits timer = none) : timer.number.val < after.asked ∧ after.waits timer = none := by
  cases s with
  | ask due what =>
    obtain ⟨new, -, -, number, asked, sets⟩ := does
    refine ⟨by omega, ?_⟩
    rw [sets.2 timer (by rintro rfl; omega)]
    exact away
  | change other what =>
    obtain ⟨-, asked, sets⟩ := does
    refine ⟨by omega, ?_⟩
    by_cases h : timer = other
    · subst h; rw [sets.1, away]; rfl
    · rw [sets.2 timer h]; exact away
  | cancel other =>
    obtain ⟨-, asked, sets⟩ := does
    refine ⟨by omega, ?_⟩
    by_cases h : timer = other
    · subst h; exact sets.1
    · rw [sets.2 timer h]; exact away
  | next pulse now there =>
    obtain ⟨found, -, asked, h⟩ := does
    refine ⟨by omega, ?_⟩
    rcases found with _ | ⟨last, w⟩
    · by_cases c : timer.due.has_come pulse now
      · exact (h.2 timer).1 c
      · rw [(h.2 timer).2 c]; exact away
    · have rest := h.2.2.2.2 timer
      by_cases x : timer = last ∨ timer.due.has_come pulse now ∧ timer.is_before last
      · exact rest.1 x
      · rw [rest.2 (fun y => x (.inl y)) (fun y => x (.inr y))]; exact away

theorem IsFor.more {done : List (Step T × Answer T)} {timer : Timer} {what : T} (is : IsFor done timer what)
    {s : Step T} (same : ∀ other, s ≠ .change timer other) (answer : Answer T) :
    IsFor (done ++ [(s, answer)]) timer what := by
  obtain ⟨before, step, a, later, rfl, named, rest⟩ := is
  refine ⟨before, step, a, later ++ [(s, answer)], by simp, named, fun one h => ?_⟩
  rcases List.mem_append.mp h with h | h
  · exact rest one h
  · obtain rfl := List.mem_singleton.mp h
    exact same

/-- It was due, and the game said that what it was for then is not there. -/
def ForTheGone (done : List (Step T × Answer T)) (timer : Timer) : Prop :=
  ∃ before p n asked answer later what, done = before ++ (.next p n asked, answer) :: later ∧
    IsFor before timer what ∧ timer.due.has_come p n ∧ asked what = false

theorem ForTheGone.more {done : List (Step T × Answer T)} {timer : Timer} (is : ForTheGone done timer)
    (last : Step T × Answer T) : ForTheGone (done ++ [last]) timer := by
  obtain ⟨before, p, n, asked, answer, later, what, rfl, rest⟩ := is
  exact ⟨before, p, n, asked, answer, later ++ [last], what, by simp, rest⟩

/-- What the book knows of each timer that somebody was told of. -/
structure Book.Knows (steps : List (Step T)) (answers : List (Answer T)) (book : Book T) : Prop where
  asked : ∀ timer, Answer.asked timer ∈ answers → timer.number.val < book.asked
  went : ∀ timer what, Answer.next (some (timer, what)) ∈ answers →
    timer.number.val < book.asked ∧ book.waits timer = none
  waits : ∀ timer, book.waits timer ≠ none → timer.number.val < book.asked
  is_for : ∀ timer what, book.waits timer = some what → IsFor (steps.zip answers) timer what
  /-- Where those are that wait no more. -/
  why : ∀ timer, Answer.asked timer ∈ answers → book.waits timer ≠ none ∨
    (∃ what, Answer.next (some (timer, what)) ∈ answers) ∨ Step.cancel timer ∈ steps ∨
    ForTheGone (steps.zip answers) timer

theorem Book.Kept.knows {steps : List (Step T)} {answers : List (Answer T)} {book : Book T}
    (kept : Book.Kept steps answers book) : book.Knows steps answers := by
  induction kept with
  | start => exact ⟨by simp, by simp, fun _ h => absurd rfl h, fun _ _ h => (by cases h), by simp⟩
  | @step steps answers book s a after kept does ih =>
    have zip : (steps ++ [s]).zip (answers ++ [a]) = steps.zip answers ++ [(s, a)] := by
      rw [List.zip_append kept.length.symm]; rfl
    have grows : book.asked ≤ after.asked := by
      cases s with
      | ask => obtain ⟨_, -, -, -, asked, -⟩ := does; omega
      | change => obtain ⟨-, asked, -⟩ := does; omega
      | cancel => obtain ⟨-, asked, -⟩ := does; omega
      | next => obtain ⟨_, -, asked, -⟩ := does; omega
    have waits : ∀ timer, after.waits timer ≠ none → timer.number.val < after.asked := by
      intro timer h
      by_cases was : book.waits timer = none
      · cases s with
        | ask due what =>
          obtain ⟨new, -, -, number, asked, sets⟩ := does
          by_cases x : timer = new
          · subst x; omega
          · rw [sets.2 timer x] at h; exact absurd was h
        | change other what =>
          obtain ⟨-, -, sets⟩ := does
          by_cases x : timer = other
          · subst x; rw [sets.1, was] at h; exact absurd rfl h
          · rw [sets.2 timer x] at h; exact absurd was h
        | cancel other =>
          obtain ⟨-, -, sets⟩ := does
          by_cases x : timer = other
          · subst x; rw [sets.1] at h; exact absurd rfl h
          · rw [sets.2 timer x] at h; exact absurd was h
        | next pulse now there =>
          obtain ⟨found, -, -, d⟩ := does
          rcases found with _ | ⟨last, w⟩
          · by_cases c : timer.due.has_come pulse now
            · exact absurd ((d.2 timer).1 c) h
            · rw [(d.2 timer).2 c] at h; exact absurd was h
          · have rest := d.2.2.2.2 timer
            by_cases x : timer = last ∨ timer.due.has_come pulse now ∧ timer.is_before last
            · exact absurd (rest.1 x) h
            · rw [rest.2 (fun y => x (.inl y)) (fun y => x (.inr y))] at h; exact absurd was h
      · exact Nat.lt_of_lt_of_le (ih.waits timer was) grows
    have is_for : ∀ timer what, after.waits timer = some what →
        IsFor (steps.zip answers ++ [(s, a)]) timer what := by
      intro timer what h
      cases s with
      | ask due w =>
        obtain ⟨new, rfl, rfl, -, -, sets⟩ := does
        by_cases x : timer = new
        · subst x
          rw [sets.1] at h; cases h
          exact ⟨_, _, _, [], rfl, .inl ⟨rfl, rfl⟩, by simp⟩
        · rw [sets.2 timer x] at h
          exact (ih.is_for timer what h).more (by simp) _
      | change other w =>
        obtain ⟨-, -, sets⟩ := does
        by_cases x : timer = other
        · subst x
          rw [sets.1] at h
          obtain ⟨_, -, rfl⟩ := Option.map_eq_some_iff.mp h
          exact ⟨_, _, _, [], rfl, .inr rfl, by simp⟩
        · rw [sets.2 timer x] at h
          exact (ih.is_for timer what h).more (by simp [Ne.symm x]) _
      | cancel other =>
        obtain ⟨-, -, sets⟩ := does
        by_cases x : timer = other
        · subst x; rw [sets.1] at h; cases h
        · rw [sets.2 timer x] at h
          exact (ih.is_for timer what h).more (by simp) _
      | next pulse now there =>
        obtain ⟨found, -, -, d⟩ := does
        have was : book.waits timer = some what := by
          rcases found with _ | ⟨last, w⟩
          · by_cases c : timer.due.has_come pulse now
            · rw [(d.2 timer).1 c] at h; cases h
            · rw [(d.2 timer).2 c] at h; exact h
          · have rest := d.2.2.2.2 timer
            by_cases x : timer = last ∨ timer.due.has_come pulse now ∧ timer.is_before last
            · rw [rest.1 x] at h; cases h
            · rw [rest.2 (fun y => x (.inl y)) (fun y => x (.inr y))] at h; exact h
        exact (ih.is_for timer what was).more (by simp) _
    refine ⟨?_, ?_, waits, zip ▸ is_for, ?_⟩
    · intro timer h
      rcases List.mem_append.mp h with h | h
      · exact Nat.lt_of_lt_of_le (ih.asked timer h) grows
      · obtain rfl := List.mem_singleton.mp h
        cases s with
        | ask => obtain ⟨_, h, -, number, asked, -⟩ := does; injection h with h; subst h; omega
        | change => obtain ⟨h, -⟩ := does; cases h
        | cancel => obtain ⟨h, -⟩ := does; cases h
        | next => obtain ⟨_, h, -⟩ := does; cases h
    · intro timer what h
      rcases List.mem_append.mp h with h | h
      · obtain ⟨old, away⟩ := ih.went timer what h
        exact does.stays_away old away
      · obtain rfl := List.mem_singleton.mp h
        cases s with
        | ask => obtain ⟨_, h, -⟩ := does; cases h
        | change => obtain ⟨h, -⟩ := does; cases h
        | cancel => obtain ⟨h, -⟩ := does; cases h
        | next =>
          obtain ⟨found, h, asked, d⟩ := does
          injection h with h
          subst h
          refine ⟨?_, (d.2.2.2.2 timer).1 (.inl rfl)⟩
          have := ih.waits timer (by rw [d.1]; simp)
          omega
    · intro timer h
      rcases List.mem_append.mp h with h | h
      · -- Those that somebody was told of before.
        rw [zip]
        rcases ih.why timer h with there | ⟨what, h⟩ | h | gone
        · by_cases now_ : after.waits timer = none
          · cases s with
            | ask due what =>
              obtain ⟨new, -, -, number, asked, sets⟩ := does
              rw [sets.2 timer (by rintro rfl; have := ih.asked _ h; omega)] at now_
              exact absurd now_ there
            | change other what =>
              obtain ⟨-, -, sets⟩ := does
              by_cases x : timer = other
              · subst x
                rw [sets.1] at now_
                exact absurd (Option.map_eq_none_iff.mp now_) there
              · rw [sets.2 timer x] at now_; exact absurd now_ there
            | cancel other =>
              obtain ⟨-, -, sets⟩ := does
              by_cases x : timer = other
              · subst x; exact .inr (.inr (.inl (by simp)))
              · rw [sets.2 timer x] at now_; exact absurd now_ there
            | next pulse now there' =>
              obtain ⟨found, ha, -, d⟩ := does
              obtain ⟨w, hw⟩ := Option.ne_none_iff_exists'.mp there
              rcases found with _ | ⟨last, w'⟩
              · by_cases c : timer.due.has_come pulse now
                · exact .inr (.inr (.inr ⟨_, pulse, now, there', _, [], w, rfl, ih.is_for timer w hw, c, d.1 timer w hw c⟩))
                · rw [(d.2 timer).2 c] at now_; exact absurd now_ there
              · by_cases x : timer = last
                · subst x; subst ha; exact .inr (.inl ⟨w', by simp⟩)
                · by_cases y : timer.due.has_come pulse now ∧ timer.is_before last
                  · exact .inr (.inr (.inr ⟨_, pulse, now, there', _, [], w, rfl, ih.is_for timer w hw, y.1,
                      d.2.2.2.1 timer w hw y.1 y.2⟩))
                  · rw [(d.2.2.2.2 timer).2 x y] at now_; exact absurd now_ there
          · exact .inl now_
        · exact .inr (.inl ⟨what, List.mem_append_left _ h⟩)
        · exact .inr (.inr (.inl (List.mem_append_left _ h)))
        · exact .inr (.inr (.inr (gone.more _)))
      · obtain rfl := List.mem_singleton.mp h
        cases s with
        | ask =>
          obtain ⟨_, h, -, -, -, sets⟩ := does
          injection h with h
          subst h
          exact .inl (by rw [sets.1]; simp)
        | change => obtain ⟨h, -⟩ := does; cases h
        | cancel => obtain ⟨h, -⟩ := does; cases h
        | next => obtain ⟨_, h, -⟩ := does; cases h

/-! ## The code keeps such a book -/

theorem step_does {t : Timers T} {steps : Nat} (sound : t.Sound steps) (room : steps < Usize.max)
    (s : Step T) : t.step s ⦃ answer t' => t'.Sound (steps + 1) ∧ t.book.Does s answer t'.book ⦄ := by
  have later := fun {t' : Timers T} (h : t'.Sound steps) => h.later (Nat.le_succ steps)
  cases s with
  | ask due what =>
    unfold Timers.step
    apply spec_bind (ask_spec sound room due what)
    rintro ⟨timer, t'⟩ h
    simpa using h
  | change timer what =>
    apply spec_mono (change_spec sound timer what)
    rintro ⟨answer, t'⟩ h
    exact ⟨later h.1, h.2⟩
  | cancel timer =>
    unfold Timers.step
    apply spec_bind (cancel_spec sound timer)
    rintro ⟨what, t'⟩ h
    simpa using And.intro (later h.1) h.2
  | next pulse now there =>
    unfold Timers.step
    apply spec_bind (next_spec sound pulse now there)
    rintro ⟨found, t'⟩ h
    simpa using And.intro (later h.1) h.2

theorem run_keeps {t : Timers T} {before : List (Step T)} {told : List (Answer T)}
    (sound : t.Sound before.length) (kept : Book.Kept before told t.book) (steps : List (Step T))
    (room : (before ++ steps).length < Usize.max) :
    t.run steps ⦃ answers t' => t'.Sound (before ++ steps).length ∧
      Book.Kept (before ++ steps) (told ++ answers) t'.book ⦄ := by
  induction steps generalizing t before told with
  | nil => simpa [Timers.run] using And.intro sound kept
  | cons s rest ih =>
    unfold Timers.run
    apply spec_bind (step_does sound (by simp at room; omega) s)
    rintro ⟨answer, t'⟩ ⟨sound', does⟩
    apply spec_bind (ih (before := before ++ [s]) (told := told ++ [answer]) (by simpa using sound')
      (kept.step does) (by simpa using room))
    rintro ⟨answers, t''⟩ h
    simpa using h

/-- All that follows is said of a book that was kept, and of what the code has for it. -/
theorem after_these (T : Type) (steps : List (Step T)) (room : steps.length < Usize.max) :
    ∃ answers t, After steps answers t ∧ t.Sound steps.length ∧ Book.Kept steps answers t.book := by
  obtain ⟨t, h, sound, hbook⟩ := answer (new_is_sound T)
  obtain ⟨⟨answers, t'⟩, h', sound', kept⟩ :=
    answer (run_keeps (before := []) (told := []) sound (hbook ▸ .start) steps (by simpa using room))
  refine ⟨answers, t', ?_, sound', kept⟩
  unfold After
  rw [h, bind_ok, h']

theorem After.kept {steps : List (Step T)} {answers : List (Answer T)} {t : Timers T}
    (after : After steps answers t) (room : steps.length < Usize.max) :
    t.Sound steps.length ∧ Book.Kept steps answers t.book := by
  obtain ⟨answers', t', after', h⟩ := after_these T steps room
  unfold After at after after'
  rw [after] at after'
  obtain ⟨rfl, rfl⟩ : answers = answers' ∧ t = t' := by simpa using after'
  exact h

/-! ## The claims -/

theorem every_step_is_done : EveryStepIsDone T := by
  intro steps room
  obtain ⟨answers, t, after, -⟩ := after_these T steps room
  exact ⟨answers, t, after⟩

theorem the_book_is_kept : TheBookIsKept T := by
  intro steps answers t room after
  obtain ⟨sound, kept⟩ := after.kept room
  refine ⟨t.book, kept, t.all, all_in_order sound, all_that_wait sound, fun place => ?_, ?_⟩
  · obtain ⟨found, h, rfl⟩ := answer (at_spec t place)
    exact h
  · exact answer (len_spec t (Nat.le_trans sound.few (Nat.le_of_lt room)))

theorem each_goes_off_once : EachGoesOffOnce T := by
  intro steps answers t room after
  have kept := (after.kept room).2
  generalize t.book = book at kept
  clear after room t
  induction kept with
  | start => exact .nil
  | @step steps answers book s a after kept does ih =>
    refine List.pairwise_append.mpr ⟨ih, List.pairwise_singleton _ _, ?_⟩
    intro one h other h' timer what what' h1 h2
    obtain rfl := List.mem_singleton.mp h'
    subst h1 h2
    have away := (kept.knows.went timer what h).2
    cases s with
    | ask => obtain ⟨_, h, -⟩ := does; cases h
    | change => obtain ⟨h, -⟩ := does; cases h
    | cancel => obtain ⟨h, -⟩ := does; cases h
    | next =>
      obtain ⟨found, h, -, d⟩ := does
      injection h with h
      subst h
      have d := d.1
      rw [away] at d
      cases d

theorem each_timer_is_new : EachTimerIsNew T := by
  intro steps answers t room after
  have kept := (after.kept room).2
  generalize t.book = book at kept
  clear after room t
  induction kept with
  | start => exact .nil
  | @step steps answers book s a after kept does ih =>
    refine List.pairwise_append.mpr ⟨ih, List.pairwise_singleton _ _, ?_⟩
    intro one h other h' timer h1 h2
    obtain rfl := List.mem_singleton.mp h'
    subst h1 h2
    have old := kept.knows.asked timer h
    cases s with
    | ask => obtain ⟨_, h, -, number, -⟩ := does; injection h with h; subst h; omega
    | change => obtain ⟨h, -⟩ := does; cases h
    | cancel => obtain ⟨h, -⟩ := does; cases h
    | next => obtain ⟨_, h, -⟩ := does; cases h

theorem none_goes_off_that_was_taken_back : NoneGoesOffThatWasTakenBack T := by
  intro before after answers answers' t timer room length did asked what
  have kept := (did.kept room).2
  generalize t.book = book at kept
  clear did room t
  -- Whatever comes after it, the timer does not wait and none of the answers has it.
  suffices h : timer.number.val < book.asked ∧ book.waits timer = none ∧
      Answer.next (some (timer, what)) ∉ answers' from h.2.2
  induction after using List.reverseRecOn generalizing answers' book with
  | nil =>
    obtain ⟨a, x, b, h, was, does⟩ := kept.last
    have : answers'.length = 1 := by
      have := congrArg List.length h
      have := was.length
      simp at *
      omega
    obtain ⟨y, rfl⟩ := List.length_eq_one_iff.mp this
    obtain ⟨rfl, same⟩ := List.append_inj' h rfl
    cases same
    have old := was.knows.asked timer asked
    obtain ⟨rfl, grows, sets⟩ := does
    exact ⟨by omega, sets.1, by simp⟩
  | append_singleton rest s ih =>
    have kept' : Book.Kept ((before ++ .cancel timer :: rest) ++ [s]) (answers ++ answers') book := by
      simpa using kept
    obtain ⟨a, x, b, h, was, does⟩ := kept'.last
    rcases List.eq_nil_or_concat answers' with rfl | ⟨l, y, rfl⟩
    · have := congrArg List.length h
      have := was.length
      simp at *
      omega
    · rw [List.concat_eq_append, ← List.append_assoc] at h
      obtain ⟨rfl, same⟩ := List.append_inj' h rfl
      cases same
      obtain ⟨old, away, none_⟩ := ih l b was
      obtain ⟨old', away'⟩ := does.stays_away old away
      refine ⟨old', away', ?_⟩
      rw [List.concat_eq_append, List.mem_append, List.mem_singleton]
      rintro (h | rfl)
      · exact none_ h
      · cases s with
        | ask => obtain ⟨_, h, -⟩ := does; cases h
        | change => obtain ⟨h, -⟩ := does; cases h
        | cancel => obtain ⟨h, -⟩ := does; cases h
        | next =>
          obtain ⟨found, h, -, d⟩ := does
          injection h with h
          subst h
          have d := d.1
          rw [away] at d
          cases d

theorem none_is_early_or_for_the_gone : NoneIsEarlyOrForTheGone T := by
  intro steps answers t pulse now there timer what room after
  obtain ⟨a, x, b, h, kept, does⟩ := (after.kept room).2.last
  obtain ⟨rfl, same⟩ := List.append_inj' h rfl
  cases same
  obtain ⟨found, h, -, d⟩ := does
  cases h
  exact ⟨d.2.1, kept.knows.is_for timer what d.1, d.2.2.1⟩

theorem none_is_late : NoneIsLate T := by
  intro steps answers t pulse now there timer room after asked come
  obtain ⟨a, x, b, h, kept, does⟩ := (after.kept room).2.last
  obtain ⟨rfl, same⟩ := List.append_inj' h rfl
  cases same
  obtain ⟨found, h, -, d⟩ := does
  cases h
  rcases kept.knows.why timer asked with waits | h | h | gone
  · obtain ⟨w, hw⟩ := Option.ne_none_iff_exists'.mp waits
    exact .inr (.inr ⟨_, pulse, now, there, _, [], w, rfl, kept.knows.is_for timer w hw, come, d.1 timer w hw come⟩)
  · exact .inl h
  · exact .inr (.inl h)
  · exact .inr (.inr (gone.more _))

/-- Whoever waits after a step and did not before has just asked. -/
theorem Book.Does.who_comes {book after : Book T} {s : Step T} {answer : Answer T}
    (does : book.Does s answer after) {timer : Timer} (waits : after.waits timer ≠ none)
    (away : book.waits timer = none) : answer = .asked timer := by
  cases s with
  | ask due what =>
    obtain ⟨new, rfl, -, -, -, sets⟩ := does
    by_cases x : timer = new
    · rw [x]
    · rw [sets.2 timer x] at waits; exact absurd away waits
  | change other what =>
    obtain ⟨-, -, sets⟩ := does
    by_cases x : timer = other
    · subst x; rw [sets.1, away] at waits; exact absurd rfl waits
    · rw [sets.2 timer x] at waits; exact absurd away waits
  | cancel other =>
    obtain ⟨-, -, sets⟩ := does
    by_cases x : timer = other
    · subst x; exact absurd sets.1 waits
    · rw [sets.2 timer x] at waits; exact absurd away waits
  | next pulse now there =>
    obtain ⟨found, -, -, d⟩ := does
    rcases found with _ | ⟨last, w⟩
    · by_cases c : timer.due.has_come pulse now
      · exact absurd ((d.2 timer).1 c) waits
      · rw [(d.2 timer).2 c] at waits; exact absurd away waits
    · have rest := d.2.2.2.2 timer
      by_cases x : timer = last ∨ timer.due.has_come pulse now ∧ timer.is_before last
      · exact absurd (rest.1 x) waits
      · rw [rest.2 (fun y => x (.inl y)) (fun y => x (.inr y))] at waits; exact absurd away waits

/-- Whoever waits after some more steps did so before them, or has asked in between. -/
theorem Book.Kept.earlier {steps more : List (Step T)} {answers answers' : List (Answer T)} {book : Book T}
    (kept : Book.Kept (steps ++ more) (answers ++ answers') book) (length : answers.length = steps.length) :
    ∃ before, Book.Kept steps answers before ∧ ∀ timer, book.waits timer ≠ none →
      before.waits timer ≠ none ∨ Answer.asked timer ∈ answers' := by
  induction more using List.reverseRecOn generalizing answers' book with
  | nil =>
    have := kept.length
    obtain rfl : answers' = [] := List.eq_nil_of_length_eq_zero (by simp at this; omega)
    exact ⟨book, by simpa using kept, fun _ h => .inl h⟩
  | append_singleton rest s ih =>
    rw [← List.append_assoc] at kept
    obtain ⟨a, x, b, h, was, does⟩ := kept.last
    rcases List.eq_nil_or_concat answers' with rfl | ⟨l, y, rfl⟩
    · have := kept.length
      simp at this
      omega
    · rw [List.concat_eq_append, ← List.append_assoc] at h
      obtain ⟨rfl, same⟩ := List.append_inj' h rfl
      cases same
      obtain ⟨before, first, still⟩ := ih was
      refine ⟨before, first, fun timer waits => ?_⟩
      by_cases away : b.waits timer = none
      · exact .inr (by simp [does.who_comes waits away])
      · exact (still timer away).imp_right (by simp; exact .inl)

theorem the_newest_goes_first : TheNewestGoesFirst T := by
  intro steps between answers answers' t pulse now there there' ⟨one, w⟩ ⟨other, w'⟩ room length after
  obtain ⟨a, x, b, h, kept, does'⟩ := (after.kept room).2.last
  obtain ⟨rfl, same⟩ := List.append_inj' h rfl
  cases same
  obtain ⟨found, h, -, d'⟩ := does'
  cases h
  have split : ∀ {α : Type} (l m : List α) (x : α), l ++ x :: m = (l ++ [x]) ++ m := by simp
  rw [split steps, split answers] at kept
  obtain ⟨book, kept, still⟩ := kept.earlier (by simpa using length)
  -- The other one still waited after the first had gone off, or was asked for later.
  refine (still other (by rw [d'.1]; simp)).imp_left fun waits => ?_
  obtain ⟨a, x, b', h, -, does⟩ := kept.last
  obtain ⟨rfl, same⟩ := List.append_inj' h rfl
  cases same
  obtain ⟨found, h, -, d⟩ := does
  cases h
  have rest := d.2.2.2.2 other
  have ne : one ≠ other := by rintro rfl; exact waits (rest.1 (.inl rfl))
  rcases Timer.first_or_other ne with h | h
  · exact h
  · exact absurd (rest.1 (.inr ⟨d'.2.1, h⟩)) waits

theorem anybody_may_ask : AnybodyMayAsk T := by
  intro t F inst f there same pulse now
  unfold Timers.next Timers.next_loop
  congr 1
  funext u
  unfold Timers.next_loop.body
  simp only [same]

end rules.timers
