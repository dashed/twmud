import Proofs.Accounts
open Aeneas Aeneas.Std Result WP

namespace rules.gold
open rules.table (Entry Table answer has_iff_key one_more fewer)

/-! ## Adding up -/

/-- What is 0 does not count. -/
theorem without_nothing (f : Account → Int) (l : List Account) :
    (l.map f).sum = ((l.filter fun a => f a ≠ 0).map f).sum := by
  induction l with
  | nil => rfl
  | cons a l ih =>
    by_cases h : f a = 0
    · simp [h, ih]
    · simp [h, ih]

/-- Two who go through all that is not 0, each once, get the same. -/
theorem same_sum (f : Account → Int) {l l' : List Account} (once : l.Nodup) (once' : l'.Nodup)
    (all : ∀ a, f a ≠ 0 → a ∈ l) (all' : ∀ a, f a ≠ 0 → a ∈ l') : (l.map f).sum = (l'.map f).sum := by
  rw [without_nothing f l, without_nothing f l']
  apply List.Perm.sum_eq
  apply List.Perm.map
  rw [List.perm_ext_iff_of_nodup (once.filter _) (once'.filter _)]
  intro a
  simp only [List.mem_filter, decide_eq_true_eq]
  exact ⟨fun h => ⟨all' a h.2, h.2⟩, fun h => ⟨all a h.2, h.2⟩⟩

/-- When one account changes, the sum changes by as much. -/
theorem one_changes (f : Account → Int) (a : Account) (n : Int) {l : List Account} (once : l.Nodup)
    (there : a ∈ l) : (l.map fun x => if x = a then n else f x).sum = (l.map f).sum - f a + n := by
  induction l with
  | nil => cases there
  | cons x l ih =>
    have ⟨fresh, once⟩ := List.nodup_cons.mp once
    by_cases h : x = a
    · subst h
      have : (l.map fun y => if y = x then n else f y) = l.map f := by
        apply List.map_congr_left
        intro y hy
        have : y ≠ x := by rintro rfl; exact fresh hy
        simp [this]
      simp only [List.map_cons, List.sum_cons, ite_true, this]; omega
    · have there : a ∈ l := by simpa [Ne.symm h] using there
      simp only [List.map_cons, List.sum_cons, h, ite_false, ih once there]; omega

/-! ## What holds after every step -/

/-- All accounts with something in them, each once, have 0 together. -/
def Nothing (hold : Account → Option Int) : Prop :=
  ∀ all : List Account, all.Nodup → (∀ a n, hold a = some n → n ≠ 0 → a ∈ all) →
    (all.map fun a => (hold a).getD 0).sum = 0

structure Good (g : Gold) (most : Nat) : Prop where
  ordered : g.accounts.Ordered
  fits : g.accounts.entries.length ≤ most
  known : ∀ k ∈ g.accounts.keys, ∃ a : Account, a.num = k
  bounds : ∀ a n, g.hold a = some n → a.lowest ≤ n ∧ n ≤ a.highest
  nothing : Nothing g.hold

theorem Good.more {g : Gold} {most n : Nat} (good : Good g most) : Good g (most + n) :=
  { good with fits := Nat.le_trans good.fits (Nat.le_add_right _ _) }

theorem covers {hold : Account → Option Int} {all : List Account} :
    (∀ a n, hold a = some n → n ≠ 0 → a ∈ all) ↔ ∀ a, (hold a).getD 0 ≠ 0 → a ∈ all := by
  constructor
  · intro h a ha
    cases found : hold a with
    | none => simp [found] at ha
    | some n => exact h a n found (by simpa [found] using ha)
  · intro h a n found hn
    exact h a (by simpa [found] using hn)

/-- What has the same sum in every account has none, too. -/
theorem Nothing.same {hold hold' : Account → Option Int} (nothing : Nothing hold)
    (same : ∀ a, (hold' a).getD 0 = (hold a).getD 0) : Nothing hold' := by
  intro all once cover
  simp only [same]
  exact nothing all once (covers.mpr fun a ha => covers.mp cover a (by rwa [same]))

theorem Nothing.paid {hold : Account → Option Int} (nothing : Nothing hold) {payer payee : Account}
    {has had : Int} (h1 : hold payer = some has) (h2 : hold payee = some had) (other : payer ≠ payee)
    (n : Int) : Nothing (fun a => if a = payer then some (has - n)
      else if a = payee then some (had + n) else hold a) := by
  intro all once cover
  have cover := covers.mp cover
  let more := (payer :: payee :: all).dedup
  have once' : more.Nodup := List.nodup_dedup _
  have old : ∀ a, (hold a).getD 0 ≠ 0 → a ∈ more := by
    intro a ha
    simp only [more, List.mem_dedup, List.mem_cons]
    by_cases x : a = payer
    · exact .inl x
    by_cases y : a = payee
    · exact .inr (.inl y)
    exact .inr (.inr (cover a (by simpa [x, y] using ha)))
  have before := nothing more once' (covers.mpr old)
  have after := one_changes (fun a => (hold a).getD 0) payee (had + n) once' (by simp [more])
  have after := after ▸ one_changes (fun a => if a = payee then had + n else (hold a).getD 0) payer
    (has - n) once' (by simp [more])
  rw [same_sum _ once once' cover (by
    intro a ha
    simp only [more, List.mem_dedup, List.mem_cons]
    exact .inr (.inr (cover a ha)))]
  have same : (more.map fun a => ((if a = payer then some (has - n)
      else if a = payee then some (had + n) else hold a) : Option Int).getD 0) =
      more.map fun a => if a = payer then has - n else if a = payee then had + n else (hold a).getD 0 := by
    apply List.map_congr_left
    intro a _
    by_cases x : a = payer <;> by_cases y : a = payee <;> simp [x, y, Ne.symm other]
  rw [same, after]
  simp only [other, ite_false, h1, h2, before, Option.getD_some]
  omega

theorem Good.it_says {g : Gold} {most : Nat} (good : Good g most) : Says g g.hold :=
  gold.it_says good.ordered

theorem new_is_good : Gold.new ⦃ g => Good g 0 ⦄ := by
  obtain ⟨t, h, ordered, empty⟩ := table.new_is_empty (T := I64)
  unfold Gold.new
  rw [h]
  simp only [bind_ok, spec_ok]
  have none_ : ∀ k, k ∉ t.keys := fun k hk => has_iff_key.mp hk (empty k)
  have length : t.entries.length = 0 := by
    cases hl : t.entries.val with
    | nil => simp [hl]
    | cons e l => exact absurd (by simp [Table.keys, hl]) (none_ e.key.val)
  refine ⟨ordered, by simp [length], fun k hk => absurd hk (none_ k), ?_, ?_⟩
  · intro a n h
    simp only [Gold.hold, empty] at h
    cases a <;> simp_all [Account.isPurse, Account.lowest, Account.highest]
    omega
  · intro all _ _
    have : ∀ a, (Gold.hold { accounts := t } a).getD 0 = 0 := by
      intro a; simp only [Gold.hold, empty]; split <;> rfl
    simp [this]

/-- As long as nothing was written, there is no purse, and the world outside has 0. -/
theorem Good.nobody_yet {g : Gold} (good : Good g 0) (a : Account) :
    g.hold a = if a.isPurse then none else some 0 := by
  have empty : g.accounts.entries.val = [] := List.eq_nil_of_length_eq_zero (Nat.le_zero.mp good.fits)
  have : g.accounts.has a.num = none := by
    by_contra h
    have := has_iff_key.mpr h
    simp [Table.keys, empty] at this
  simp [Gold.hold, this]

/-! ## The steps -/

/-- What is there after one account was written. -/
theorem written {g : Gold} {most : Nat} (good : Good g most) (room : most < Usize.max) {a : Account}
    {k : U128} (hk : k.val = a.num) (n : I64) :
    g.accounts.insert k n ⦃ _ t => t.Ordered ∧ t.entries.length ≤ most + 1 ∧
      (∀ k ∈ t.keys, ∃ a : Account, a.num = k) ∧
      ∀ x, ({ accounts := t } : Gold).hold x = if x = a then some n.val else g.hold x ⦄ := by
  have fits := good.fits
  apply spec_mono (table.insert_changes_one_key _ good.ordered k n (by omega))
  rintro ⟨before, t⟩ ⟨-, ordered, now⟩
  rw [hk] at now
  refine ⟨ordered, ?_, fun k' h => ?_, fun x => hold_after now x⟩
  · refine Nat.le_trans (one_more (t := g.accounts) ordered a.num fun k' h => ?_) (Nat.add_le_add_right fits 1)
    rw [now] at h
    by_cases y : k' = a.num
    · exact .inl y
    · exact .inr (by simpa [y] using h)
  · by_cases y : k' = a.num
    · exact ⟨a, y.symm⟩
    · have := has_iff_key.mp h
      rw [now] at this
      exact good.known k' (has_iff_key.mpr (by simpa [y] using this))

theorem open_spec {g : Gold} {most : Nat} (good : Good g most) (room : most < Usize.max) (a : Account) :
    g.open a ⦃ answer g' => Good g' (most + 1) ∧ match g.hold a with
      | some _ => answer = false ∧ g' = g
      | none => answer = true ∧ g'.hold = fun x => if x = a then some 0 else g.hold x ⦄ := by
  unfold Gold.open
  apply spec_bind (has_spec good.ordered a)
  intro found hf
  cases found with
  | some n =>
    simp only [Option.map_some] at hf
    simp only [core.option.Option.is_some, Option.isSome_some, ite_true, spec_ok, uncurry'_pair, ← hf]
    exact ⟨good.more, trivial, trivial⟩
  | none =>
    simp only [Option.map_none] at hf
    simp only [core.option.Option.is_some, Option.isSome_none, Bool.false_eq_true, ite_false, ← hf]
    step as ⟨k, hk⟩
    apply spec_bind (written good room hk 0#i64)
    rintro ⟨before, t⟩ ⟨ordered, fits, known, now⟩
    refine (spec_ok _).mpr
      ⟨⟨ordered, fits, known, fun x n h => ?_, good.nothing.same fun x => ?_⟩, rfl, funext now⟩
    · rw [now] at h
      by_cases y : x = a
      · simp only [y, ite_true, Option.some.injEq] at h
        cases x <;> simp [← h, Account.lowest, Account.highest]
      · exact good.bounds x n (by simpa [y] using h)
    · rw [now]
      by_cases y : x = a
      · simp [y, ← hf]
      · simp [y]

theorem close_spec {g : Gold} {most : Nat} (good : Good g most) (a : Account) :
    g.close a ⦃ answer g' => Good g' most ∧ match g.hold a with
      | none => answer = .Err .NoPurse ∧ g' = g
      | some n =>
        if n = 0 then answer = .Ok () ∧
          g'.hold = fun x => if x = a ∧ a.isPurse then none else g.hold x
        else answer = .Err .NotEmpty ∧ g' = g ⦄ := by
  unfold Gold.close
  apply spec_bind (has_spec good.ordered a)
  intro found hf
  cases found with
  | none =>
    simp only [Option.map_none] at hf
    simp only [spec_ok, uncurry'_pair, ← hf]
    exact ⟨good, trivial, trivial⟩
  | some n =>
    simp only [Option.map_some] at hf
    simp only [← hf]
    split
    · step as ⟨k, hk⟩
      apply spec_bind (table.remove_changes_one_key _ good.ordered k)
      rintro ⟨before, t⟩ ⟨-, ordered, now⟩
      rw [hk] at now
      have hold : ∀ x, ({ accounts := t } : Gold).hold x = if x = a ∧ a.isPurse then none else g.hold x := by
        intro x
        rw [hold_after now x]
        by_cases y : x = a
        · subst y
          by_cases p : x.isPurse
          · simp [p]
          · simp only [p, ite_true, ← hf]; rfl
        · simp [y]
      have still : ∀ k ∈ t.keys, k ∈ g.accounts.keys := by
        intro k' h
        have := has_iff_key.mp h
        rw [now] at this
        split at this
        · exact absurd rfl this
        · exact has_iff_key.mpr this
      refine (spec_ok _).mpr ⟨⟨ordered, ?_, fun k h => good.known k (still k h), fun x n' h' => ?_,
        good.nothing.same fun x => ?_⟩, (by simp only; exact ⟨trivial, funext hold⟩)⟩
      · exact Nat.le_trans (fewer ordered fun k h => has_iff_key.mp (still k (has_iff_key.mpr h))) good.fits
      · rw [hold] at h'
        by_cases y : x = a ∧ a.isPurse
        · simp [y] at h'
        · exact good.bounds x n' (by simpa [y] using h')
      · rw [hold]
        by_cases y : x = a ∧ a.isPurse
        · rw [y.1, ← hf]; simp only [y.2, and_self, ite_true]; rfl
        · simp [y]
    · next h =>
      have : n.val ≠ 0 := fun x => h (IScalar.eq_of_val_eq x)
      simp only [spec_ok, uncurry'_pair, this, ite_false]
      exact ⟨good, trivial, trivial⟩

end rules.gold
