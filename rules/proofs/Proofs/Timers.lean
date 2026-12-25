import Proofs.TimersAll
open Aeneas Aeneas.Std Result WP

namespace rules.timers
open rules.table (Table answer one_more fewer)

variable {T : Type}

/-! ## What goes off -/

theorem Timer.not_both {one other : Timer} (h : one.is_before other) : ¬ other.is_before one := by
  obtain ⟨d, n⟩ := one
  obtain ⟨d', n'⟩ := other
  cases d <;> cases d' <;> simp only [Timer.is_before] at h ⊢ <;> first | omega | exact id

/-- What was first is forgotten, as it was for the gone. What comes next is what would have come. -/
theorem Book.Does.after_the_gone {book between after : Book T} {pulse : U64} {now : I64} {there : T → Bool}
    {timer : Timer} {what : T} {found : Option (Timer × T)} (waits : book.waits timer = some what)
    (come : timer.due.has_come pulse now) (gone : there what = false)
    (sets : book.Sets between timer none) (asked : between.asked = book.asked)
    (first : ∀ other, book.waits other ≠ none → other.due.has_come pulse now → other ≠ timer →
      timer.is_before other)
    (does : between.Does (.next pulse now there) (.next found) after) :
    book.Does (.next pulse now there) (.next found) after := by
  obtain ⟨found', h, asked', does⟩ := does
  obtain rfl : found = found' := by injection h
  refine ⟨found, rfl, asked'.trans asked, ?_⟩
  -- Whoever else waits did so before.
  have still : ∀ {other w}, book.waits other = some w → other ≠ timer → between.waits other = some w :=
    fun h ne => (sets.2 _ ne).trans h
  rcases found with _ | ⟨last, w⟩
  · obtain ⟨none_, rest⟩ := does
    refine ⟨fun other g h1 h2 => ?_, fun other => ⟨(rest other).1, fun late => ?_⟩⟩
    · by_cases x : other = timer
      · subst x
        obtain rfl : what = g := by rw [waits] at h1; injection h1
        exact gone
      · exact none_ other g (still h1 x) h2
    · rw [(rest other).2 late, sets.2 other (by rintro rfl; exact late come)]
  · obtain ⟨h1, h2, h3, h4, h5⟩ := does
    have ne : last ≠ timer := by
      rintro rfl
      rw [sets.1] at h1; cases h1
    have before : book.waits last = some w := by rw [← sets.2 last ne]; exact h1
    refine ⟨before, h2, h3, fun other g w1 w2 w3 => ?_, fun other => ⟨(h5 other).1, fun x y => ?_⟩⟩
    · by_cases x : other = timer
      · subst x
        obtain rfl : what = g := by rw [waits] at w1; injection w1
        exact gone
      · exact h4 other g (still w1 x) w2 w3
    · rw [(h5 other).2 x y, sets.2 other]
      rintro rfl
      exact y ⟨come, first last (by rw [before]; simp) h2 ne⟩

/-- What goes off, or that nothing does, with those that are forgotten on the way. -/
theorem next_spec {t : Timers T} {steps : Nat} (sound : t.Sound steps) (pulse : U64) (now : I64)
    (there : T → Bool) : t.next asks pulse now there ⦃ found t' => t'.Sound steps ∧
      t.book.Does (.next pulse now there) (.next found) t'.book ⦄ := by
  unfold Timers.next Timers.next_loop
  apply loop.spec_decr_nat
    (measure := fun u : Timers T => u.pulses.entries.length + u.times.entries.length)
    (inv := fun u : Timers T => u.Sound steps ∧ ∀ found (t' : Timers T),
      u.book.Does (.next pulse now there) (.next found) t'.book →
      t.book.Does (.next pulse now there) (.next found) t'.book)
  · rintro u ⟨sound, goes_on⟩
    unfold Timers.next_loop.body
    apply spec_bind (u.first_spec sound pulse now)
    rintro ⟨found, u'⟩ ⟨sound', asked, h⟩
    have same : u'.book.asked = u.book.asked := by simp [Timers.book, asked]
    rcases found with _ | ⟨timer, what⟩
    · obtain ⟨hbook, none_⟩ := h
      simp only [uncurry_apply_pair, spec_ok]
      refine ⟨sound', goes_on none u' ⟨none, rfl, same, fun other gone waits come => ?_, fun other => ⟨?_, ?_⟩⟩⟩
      · exact absurd come (none_ other (by rw [waits]; simp))
      · intro come
        rw [hbook]
        exact Classical.byContradiction fun x => none_ other x come
      · intro _; rw [hbook]
    · obtain ⟨waits, come, sets, less, first⟩ := h
      simp only [uncurry_apply_pair, bind_ok]
      by_cases here : there what
      · simp only [here, ite_true, spec_ok]
        -- Nothing that is due is before it.
        have none_ : ∀ other, u.book.waits other ≠ none → other.due.has_come pulse now →
            ¬ other.is_before timer := by
          intro other w c before
          by_cases x : other = timer
          · subst x; exact Timer.not_both before before
          · exact Timer.not_both before (first other w c x)
        refine ⟨sound', goes_on (some (timer, what)) u' ⟨_, rfl, same, waits, come, here,
          fun other gone w c before => absurd before (none_ other (by rw [w]; simp) c),
          fun other => ⟨?_, fun ne _ => sets.2 other ne⟩⟩⟩
        intro h
        by_cases x : other = timer
        · rw [x]; exact sets.1
        · rw [sets.2 other x]
          rcases h with h | ⟨c, before⟩
          · exact absurd h x
          · exact Classical.byContradiction fun w => none_ other w c before
      · have gone : there what = false := by simpa using here
        simp only [gone, Bool.false_eq_true, ite_false, spec_ok]
        exact ⟨⟨sound', fun found t' does => goes_on found t'
          (does.after_the_gone waits come gone sets same first)⟩, less⟩
  · exact ⟨sound, fun _ _ h => h⟩

end rules.timers
