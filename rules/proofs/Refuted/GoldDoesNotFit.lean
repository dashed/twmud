import Claims.GoldModel
import Proofs.Purses
open Aeneas Aeneas.Std Result WP

/-! The code that does not look whether it fits into the purse. So somebody has more than an `int` of the
C++ server holds, where they would be in debt. -/

namespace rules.gold
open rules.table (answer)

private def much : U32 := 4294967295#u32

/-- Somebody with nothing gets that much from outside. -/
private theorem pays {g : Gold} {most : Nat} (good : Good g most) (room : most + 1 < Usize.max)
    (payer payee : Account) (outside : payer = .Outside 0#u8) (purse : payee.isPurse)
    (has : g.hold payer = some 0) (had : g.hold payee = some 0) :
    g.pay payer payee much ⦃ res g' => res = .Ok () ∧ g'.accounts.Ordered ∧ g'.hold payee = some 4294967295 ⦄ := by
  unfold Gold.pay
  apply spec_bind (has_spec good.ordered payer)
  intro found hf
  rw [has] at hf
  cases found with
  | none => simp at hf
  | some n =>
    have hn : n.val = 0 := by simpa using hf
    apply spec_bind (has_spec good.ordered payee)
    intro found' hf'
    rw [had] at hf'
    cases found' with
    | none => simp at hf'
    | some n' =>
      have hn' : n'.val = 0 := by simpa using hf'
      simp only
      step as ⟨paid, hpaid⟩
      have hpaid : paid.val = 4294967295 := by rw [hpaid]; rfl
      step as ⟨i, hi⟩
      step as ⟨i1, hi1⟩
      have : payer.lowest = -2 ^ 62 := by rw [outside]; rfl
      have h : ¬ i < i1 := by scalar_tac
      simp only [h, ite_false]
      step as ⟨k, hk⟩
      step as ⟨k', hk'⟩
      have other : payer ≠ payee := by rintro rfl; simp [outside, Account.isPurse] at purse
      have h : ¬ k = k' := fun same => other (num_injective (by rw [← hk, ← hk', same]))
      simp only [h, ite_false]
      apply spec_bind (written good (by omega) hk i)
      rintro ⟨-, t⟩ ⟨ordered, fits', -, now⟩
      step as ⟨i4, hi4⟩
      apply spec_bind (table.insert_changes_one_key _ ordered k' i4 (by omega))
      rintro ⟨-, t'⟩ ⟨-, ordered', now'⟩
      rw [hk'] at now'
      refine (spec_ok _).mpr ⟨rfl, ordered', ?_⟩
      rw [hold_after (g := { accounts := t }) now' payee]
      simp [hi4, hn', hpaid]

theorem a_purse_too_small_is_noticed : ¬ NobodyHasLessThanNothing := by
  intro claim
  let payer := Account.Outside 0#u8
  let payee := Account.Purse 0#u8 0#u64
  obtain ⟨g, new, good⟩ := answer new_is_good
  have before := good.nobody_yet
  obtain ⟨⟨r, g1⟩, opened, good1, what⟩ := answer (open_spec good (by scalar_tac) payee)
  simp only [before, payee, Account.isPurse, ite_true] at what
  have has : g1.hold payer = some 0 := by simp [what.2, before, payer, Account.isPurse]
  have had : g1.hold payee = some 0 := by simp [what.2, payee]
  obtain ⟨⟨r', g2⟩, paid, _, ordered, hold⟩ :=
    answer (pays good1 (by scalar_tac) payer payee rfl rfl has had)
  have after : After [.open payee, .pay payer payee much] g2 := by
    simp [After, new, Gold.run, Gold.step, opened, paid]
  have := (claim _ g2 _ (by simp [Few]; scalar_tac) after (it_says ordered) payee _ hold).2
  simp [payee, Account.highest] at this

theorem a_purse_too_small_is_not_in_the_model : ¬ EachStepIsOneOfTheModel := by
  intro claim
  let p : Purse := (0#u8, 0#u64)
  let payer : Account := .Outside 0#u8
  obtain ⟨g0, hnew, good0⟩ := answer new_is_good
  have hbefore := good0.nobody_yet
  obtain ⟨⟨opened, g1⟩, hopen, good1, what⟩ := answer (open_spec good0 (by scalar_tac) p.account)
  simp only [hbefore, p, Purse.account, Account.isPurse, ite_true] at what
  have hhas : g1.hold payer = some 0 := by simp [what.2, hbefore, payer]
  have hhad : g1.hold p.account = some 0 := by simp [what.2, p, Purse.account]
  obtain ⟨⟨res, g2⟩, hpay, hres, ordered2, hhold2⟩ :=
    answer (pays good1 (by scalar_tac) payer p.account rfl rfl hhas hhad)
  subst hres
  have hstart : Alongside [] (Game.start g0) .init := .start hnew
  obtain ⟨acc1, g1', s1, hdoes1, his1, hshows1⟩ :=
    (claim [] (Game.start g0) .init (by simp; scalar_tac) hstart).2 (.open_ p) trivial
  have hdoes1_eq : (Game.start g0).does (.open_ p) = ok (true, { Game.start g0 with gold := g1 }) := by
    simp [Game.does, Game.start, hopen, what.1]
  rw [hdoes1_eq] at hdoes1
  cases Result.ok_injective hdoes1
  have halong1 : Alongside [(.open_ p, true)] { Game.start g0 with gold := g1 } s1 := by
    simpa using Alongside.step (act := .open_ p) hstart trivial hdoes1_eq his1 hshows1
  obtain ⟨nout, hnout, hnoutv⟩ := good1.it_says payer
  rw [hhas] at hnoutv
  cases nout with
  | none => simp at hnoutv
  | some n =>
    have hn0 : n.val = 0 := by simpa using hnoutv
    have hmay2 : ({ Game.start g0 with gold := g1 } : Game).May (.make 0#u8 p much) := by
      refine ⟨by decide, n, hnout, ?_⟩
      rw [hn0]
      simp [Account.lowest, much]
    obtain ⟨acc2, g2', s2, hdoes2, his2, _⟩ :=
      (claim _ _ s1 (by simp; scalar_tac) halong1).2 (.make 0#u8 p much) hmay2
    have hdoes2_eq : ({ Game.start g0 with gold := g1 } : Game).does (.make 0#u8 p much) =
        ok (true, { Game.start g0 with gold := g2, made := much.val }) := by
      simp [Game.does, hpay, payer, Game.start]
    rw [hdoes2_eq] at hdoes2
    cases Result.ok_injective hdoes2
    have hfits := his2.2.2.1
    have hsp : s1.has p = 0 := by
      obtain ⟨m, hm1, hm2⟩ := good1.it_says p.account
      rw [hhad] at hm2
      cases m with
      | none => simp at hm2
      | some nv =>
        have hnv0 : nv.val = 0 := by simpa using hm2
        rw [hshows1.has p nv hm1, hnv0]
    unfold model.gold.State.fits model.gold.MOST at hfits
    rw [hsp] at hfits
    have hbad : (4294967295 : Int) ≤ 2 ^ 31 - 1 := by
      simp [much] at hfits
      exact hfits
    omega

end rules.gold
