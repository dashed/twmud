import Claims.Gold
import Proofs.Seats
open Aeneas Aeneas.Std Result WP

namespace rules.gold
open rules.handles (Birth)
open rules.table (Entry Table answer)
open rules.within (birth_bound birth_key_spec)

/-! ## Each account has a key of its own -/

/-- The key of an account, as a number. -/
def Account.num : Account → Nat
  | .Purse kind birth => (kind.val + 1) * 18446744073709551616 + birth.val
  | .Outside reason => reason.val

theorem byte_bound (b : U8) : b.val < 256 := by
  have := b.hBounds
  simpa [UScalarTy.numBits] using this

theorem is_purse (a : Account) : a.isPurse ↔ 18446744073709551616 ≤ a.num := by
  cases a with
  | Purse kind birth => simp only [Account.isPurse, Account.num, true_iff]; omega
  | Outside reason =>
    have := byte_bound reason
    simp only [Account.isPurse, Account.num, Bool.false_eq_true, false_iff]; omega

theorem num_injective {a b : Account} (h : a.num = b.num) : a = b := by
  cases a with
  | Purse j x =>
    have := birth_bound x
    cases b with
    | Purse k y =>
      have := birth_bound y
      simp only [Account.num] at h
      have hk : j.val = k.val := by omega
      have hb : x.val = y.val := by omega
      rw [UScalar.eq_of_val_eq hk, UScalar.eq_of_val_eq hb]
    | Outside r => have := byte_bound r; simp only [Account.num] at h; omega
  | Outside q =>
    have := byte_bound q
    cases b with
    | Purse k y => simp only [Account.num] at h; omega
    | Outside r => rw [UScalar.eq_of_val_eq (show q.val = r.val from h)]

@[step]
theorem births_spec : BIRTHS ⦃ n => n.val = 18446744073709551616 ⦄ := by
  unfold BIRTHS
  step as ⟨n, hn⟩
  simp [hn, Nat.shiftLeft_eq, U128.size, U128.numBits, UScalarTy.numBits]

theorem wide (b : U8) : (UScalar.cast .U128 b).val = b.val :=
  UScalar.cast_val_mod_pow_greater_numBits_eq .U128 b (by simp)

@[step]
theorem key_spec (a : Account) : a.key ⦃ k => k.val = a.num ⦄ := by
  unfold Account.key
  cases a with
  | Outside reason => simp only [spec_ok]; exact wide reason
  | Purse kind birth =>
    have hk := byte_bound kind
    have hb := birth_bound birth
    simp only []
    step as ⟨i, hi⟩
    step as ⟨i1, hi1⟩
    step as ⟨i2, hi2⟩
    step as ⟨i3, hi3⟩
    step as ⟨i4, hi4⟩
    step as ⟨i5, hi5⟩
    have : i.val = kind.val := by rw [hi]; exact wide kind
    simp only [Account.num]
    rw [hi5, hi3, hi2, hi4, hi1, this]

/-! ## How much may be in an account -/

theorem most_outside : MOST_OUTSIDE.val = 2 ^ 62 := by unfold MOST_OUTSIDE; rfl

@[step]
theorem least_spec (a : Account) : a.least ⦃ n => n.val = a.lowest ⦄ := by
  unfold Account.least
  cases a with
  | Purse kind birth => simp [Account.lowest]
  | Outside reason =>
    simp only []
    step as ⟨m, hm⟩
    · rw [most_outside]; simp [I64.min, I64.numBits]
    · simp [hm, most_outside, Account.lowest]

@[step]
theorem most_spec (a : Account) : a.most ⦃ n => n.val = a.highest ⦄ := by
  unfold Account.most
  cases a with
  | Purse kind birth => simp [Account.highest, MOST]
  | Outside reason => simp [most_outside, Account.highest]

/-! ## What is in an account -/

/-- What the table has. The world outside is there also when the table has nothing for it. -/
def Gold.hold (g : Gold) (a : Account) : Option Int :=
  match g.accounts.has a.num with
  | some n => some n.val
  | none => if a.isPurse then none else some 0

theorem has_spec {g : Gold} (ordered : g.accounts.Ordered) (a : Account) :
    g.has a ⦃ n => n.map (·.val) = g.hold a ⦄ := by
  unfold Gold.has
  step as ⟨k, hk⟩
  apply spec_bind (table.get_gives_what_is_there _ ordered k)
  intro found hf
  rw [hk] at hf
  unfold Gold.hold
  cases found with
  | none => cases a <;> simp [← hf, Account.isPurse]
  | some n => simp [← hf]

/-- Another table that has another entry for one account only. -/
theorem hold_after {g : Gold} {t : Table I64} {a : Account} {n : Option I64}
    (now : ∀ k, t.has k = if k = a.num then n else g.accounts.has k) (x : Account) :
    ({ accounts := t } : Gold).hold x = if x = a then
      (match n with
        | some n => some n.val
        | none => if a.isPurse then none else some 0)
      else g.hold x := by
  unfold Gold.hold
  simp only [now]
  by_cases h : x = a
  · subst h; cases n <;> simp
  · have : x.num ≠ a.num := fun y => h (num_injective y)
    simp [h, this]

theorem it_says {g : Gold} (ordered : g.accounts.Ordered) : Says g g.hold :=
  fun a => answer (has_spec ordered a)

end rules.gold
