import Proofs.TimersSteps
open Aeneas Aeneas.Std Result WP

/-! The code that looks at one timer only when the game wants the next one: if what that was for is gone,
nothing goes off, and whatever else is due is late. -/

namespace rules.timers
open rules.table (answer)

theorem one_look_only_is_noticed : ¬ NoneIsLate Nat := by
  intro claim
  obtain ⟨t, new_, sound, empty⟩ := answer (new_is_sound Nat)
  obtain ⟨⟨one, t1⟩, asks1, sound1, x, h, due1, number1, asked1, sets1⟩ :=
    answer (ask_spec sound (by scalar_tac) (.Pulse 0#u64) 7)
  cases h
  obtain ⟨⟨other, t2⟩, asks2, sound2, x, h, due2, number2, -, sets2⟩ :=
    answer (ask_spec sound1 (by scalar_tac) (.Pulse 0#u64) 8)
  cases h
  have ne : one ≠ other := by rintro rfl; omega
  have come : ∀ timer : Timer, timer.due = .Pulse 0#u64 → timer.due.has_come 0#u64 0#i64 := by
    intro timer h; simp [h, Due.has_come]
  obtain ⟨⟨found, t3⟩, first, -, -, h⟩ := answer (t2.first_spec sound2 0#u64 0#i64)
  -- What was asked for last is looked at first.
  have : found = some (other, 8) := by
    rcases found with _ | ⟨timer, what⟩
    · exact absurd (come other due2) (h.2 other (by rw [sets2.1]; simp))
    · obtain ⟨waits, -, -, -, before⟩ := h
      by_cases is : timer = other
      · subst is; rw [sets2.1] at waits; cases waits; rfl
      · have := before other (by rw [sets2.1]; simp) (come other due2) (Ne.symm is)
        by_cases is' : timer = one
        · subst is'
          simp [Timer.is_before, due1, due2] at this
          omega
        · rw [sets2.2 timer is, sets1.2 timer is', empty] at waits
          cases waits
  subst this
  have next_ : t2.next asks 0#u64 0#i64 (fun what => what == 7) = ok (none, t3) := by
    simp [Timers.next, first]
  have := claim [.ask (.Pulse 0#u64) 7, .ask (.Pulse 0#u64) 8] [.asked one, .asked other] t3 0#u64 0#i64
    (fun what => what == 7) one (by simp; scalar_tac)
    (by simp [After, new_, Timers.run, Timers.step, asks1, asks2, next_]) (by simp) (come one due1)
  rcases this with ⟨_, h⟩ | h | ⟨before, p, n, asked, _, later, what, whole, is_for, -, no⟩
  · simp at h
  · simp at h
  · rcases before with _ | ⟨x, _ | ⟨y, _ | ⟨z, rest⟩⟩⟩
    · simp at whole
    · simp at whole
    · simp only [List.zip_cons_cons, List.zip_nil_right, List.cons_append, List.nil_append, List.cons.injEq,
        Prod.mk.injEq, Step.next.injEq] at whole
      obtain ⟨rfl, rfl, ⟨⟨-, -, rfl⟩, -⟩, -⟩ := whole
      -- It was for 7 all the time, and 7 is there.
      obtain ⟨before, step, told, _, whole, named, -⟩ := is_for
      rcases before with _ | ⟨x, _ | ⟨y, rest⟩⟩
      · simp only [List.nil_append, List.cons.injEq, Prod.mk.injEq] at whole
        obtain ⟨⟨rfl, rfl⟩, -⟩ := whole
        rcases named with ⟨h, -⟩ | h
        · injection h with _ h
          subst h
          simp at no
        · cases h
      · simp only [List.cons_append, List.nil_append, List.cons.injEq, Prod.mk.injEq] at whole
        obtain ⟨-, ⟨rfl, rfl⟩, -⟩ := whole
        rcases named with ⟨-, h⟩ | h
        · injection h with h
          exact ne h.symm
        · cases h
      · simp at whole
    · simp at whole

end rules.timers
