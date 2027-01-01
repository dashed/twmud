import Claims.LiveSeats
import Proofs.Admission
open Aeneas Aeneas.Std Result WP

/-! Lift the single-key laws to the two disjoint sets of bodies. All
preservation arguments work with arbitrary names and other players. -/

namespace rules.session.ownership.seats
open admission
open rules.table (answer)

variable {N : Type} {a : Names N} {s : Seats N} {owners : Owners N}

theorem Stable.sound (h : Stable a s owners) : Sound a s.playing :=
  ((one_controller N a).2 _ _ h.played).1

theorem Stable.account (h : Stable a s owners) : AccountsFor s.playing owners :=
  ((one_controller N a).2 _ _ h.played).2.1

theorem Stable.observed (h : Stable a s owners) : Observed a s.playing :=
  ((one_controller N a).2 _ _ h.played).2.2.1

theorem Stable.holds (h : Stable a s owners) {i : Nat} {n : N} {g : Admission}
    (own : owners i = some (n, g)) : Holds a s.playing i (a.key n) := by
  simp [Holds, h.account.1, own]

theorem Stable.unheld (h : Stable a s owners) {n : N} (mem : a.key n ∈ drift s a) :
    ∀ i, ¬ Holds a s.playing i (a.key n) :=
  fun i held => h.separate i _ held mem

theorem Stable.moved (h : Stable a s owners) {i : U64} {n : N} {source : Admission}
    {t : Links N} {d : alloc.vec.Vec N}
    (tracked : History a t (replaceAt owners i (some (n, source))))
    (distinct : (d.val.map a.key).Nodup)
    (keep : ∀ k ∈ d.val.map a.key, k ∈ drift s a)
    (apart : a.key n ∉ d.val.map a.key) :
    Stable a ⟨t, d⟩ (replaceAt owners i (some (n, source))) := by
  refine ⟨tracked, distinct, ?_⟩
  intro j k held mem
  have accounts := ((one_controller N a).2 _ _ tracked).2.1
  by_cases this : j = i.val
  · have eq : a.key n = k := by simpa [Holds, accounts.1, replaceAt, this] using held
    exact apart (eq.symm ▸ mem)
  · refine h.separate j k ?_ (keep k mem)
    simpa [Holds, h.account.1, accounts.1, replaceAt, this] using held

theorem Stable.dropped (h : Stable a s owners) {i : U64} {t : Links N}
    (tracked : History a t (replaceAt owners i none)) :
    Stable a ⟨t, s.adrift⟩ (replaceAt owners i none) ∧
    ∀ n source, owners i.val = some (n, source) → Absent a ⟨t, s.adrift⟩ n := by
  have accounts := ((one_controller N a).2 _ _ tracked).2.1
  have old : ∀ j k, Holds a t j k → j ≠ i.val ∧ Holds a s.playing j k := by
    intro j k held
    by_cases this : j = i.val
    · simp [Holds, accounts.1, replaceAt, this] at held
    · exact ⟨this, by simpa [Holds, accounts.1, h.account.1, replaceAt, this] using held⟩
  refine ⟨⟨tracked, h.distinct, fun j k held => h.separate j k (old j k held).2⟩, ?_⟩
  intro n source own
  refine ⟨h.separate _ _ (h.holds own), ?_⟩
  intro j held
  have before := old j _ held
  exact before.1 (h.sound.unique _ _ _ before.2 (h.holds own))

theorem Stable.extra (h : Stable a s owners) {n : N} {d : alloc.vec.Vec N}
    (absent : Absent a s n) (pushed : d.val = s.adrift.val ++ [n]) :
    Stable a ⟨s.playing, d⟩ owners := by
  have now : drift ⟨s.playing, d⟩ a = drift s a ++ [a.key n] := by simp [drift, pushed]
  refine ⟨h.played, ?_, ?_⟩
  · rw [now, List.nodup_append]
    refine ⟨h.distinct, by simp, ?_⟩
    intro k mem x hx eq
    rw [List.mem_singleton.mp hx] at eq
    exact absent.1 (eq ▸ mem)
  · intro j k held mem
    rw [now, List.mem_append, List.mem_singleton] at mem
    rcases mem with before | rfl
    · exact h.separate j k held before
    · exact absent.2 j held

/-- Indexing, removal and replacement refer to the very same element. -/
theorem split_at (xs : List N) (i : Nat) (lt : i < xs.length) :
    ∃ left right, xs = left ++ xs[i] :: right ∧ i = left.length := by
  refine ⟨xs.take i, xs.drop (i + 1), ?_, ?_⟩
  · rw [← List.drop_eq_getElem_cons lt, List.take_append_drop]
  · simp [Nat.min_eq_left (Nat.le_of_lt lt)]

theorem remove_at (l r : List N) (x : N) :
    (l ++ x :: r).eraseIdx l.length = l ++ r := by
  induction l with
  | nil => simp
  | cons y l ih => simp [ih]

theorem replace_at (l r : List N) (x y : N) :
    (l ++ x :: r).set l.length y = l ++ y :: r := by
  induction l with
  | nil => simp
  | cons z l ih => simp [ih]

theorem Stable.without (h : Stable a s owners) {l r : List N} {x : N}
    (whole : s.adrift.val = l ++ x :: r) :
    ((l ++ r).map a.key).Nodup ∧
    (∀ k ∈ (l ++ r).map a.key, k ∈ drift s a) ∧ a.key x ∉ (l ++ r).map a.key := by
  have before := h.distinct
  rw [drift, whole, List.map_append, List.map_cons, List.nodup_append, List.nodup_cons] at before
  rw [List.map_append]
  refine ⟨List.nodup_append.mpr ⟨before.1, before.2.1.2, ?_⟩, ?_, ?_⟩
  · exact fun k hk j hj => before.2.2 k hk j (List.mem_cons_of_mem _ hj)
  · intro k hk
    rw [drift, whole, List.map_append, List.map_cons]
    exact List.mem_append.mpr ((List.mem_append.mp hk).imp_right (List.mem_cons_of_mem _))
  · intro mem
    rcases List.mem_append.mp mem with left | right
    · exact before.2.2 _ left _ (by simp) rfl
    · exact before.2.1.1 right

theorem Stable.renamed (h : Stable a s owners) {l r : List N} {x y : N}
    {d : alloc.vec.Vec N} {used : Bool} (whole : s.adrift.val = l ++ x :: r)
    (allowed : Target a s x y used) (written : d.val = l ++ y :: r) :
    Stable a ⟨s.playing, d⟩ owners := by
  obtain ⟨once, keep, gone⟩ := h.without whole
  have free : a.key y ∉ (l ++ r).map a.key ∧ ∀ j, ¬ Holds a s.playing j (a.key y) := by
    rcases allowed with same | ⟨_, absent⟩
    · rw [← same]
      exact ⟨gone, h.unheld (by simp [drift, whole])⟩
    · exact ⟨fun mem => absent.1 (keep _ mem), absent.2⟩
  rw [List.map_append, List.nodup_append] at once
  rw [List.map_append] at keep free
  refine ⟨h.played, ?_, ?_⟩
  · simp only [drift, written, List.map_append, List.map_cons, List.nodup_append, List.nodup_cons]
    refine ⟨once.1, ⟨fun mem => free.1 (List.mem_append_right _ mem), once.2.1⟩, ?_⟩
    intro k hk j hj
    rcases List.mem_cons.mp hj with rfl | rest
    · exact fun eq => free.1 (List.mem_append_left _ (eq ▸ hk))
    · exact once.2.2 _ hk _ rest
  · intro j k held mem
    simp only [drift, written, List.map_append, List.map_cons, List.mem_append, List.mem_cons] at mem
    rcases mem with first | rfl | last
    · exact h.separate j _ held (keep _ (List.mem_append_left _ first))
    · exact free.2 j held
    · exact h.separate j _ held (keep _ (List.mem_append_right _ last))

end rules.session.ownership.seats
