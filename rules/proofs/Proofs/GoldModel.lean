import Claims.GoldModel
import Proofs.Gold
open Aeneas Aeneas.Std Result WP

namespace rules.gold
open rules.table (answer)
open model.gold (State)

private theorem purse_account_inj {p q : Purse} (h : p.account = q.account) : p = q := by
  rcases p with ⟨k1, b1⟩
  rcases q with ⟨k2, b2⟩
  simp [Purse.account] at h
  exact Prod.ext h.1 h.2

private theorem has_eq_hold {g : Gold} {most : Nat} (good : Good g most) (a : Account) :
    ∀ n, g.has a = ok (some n) → g.hold a = some n.val := by
  intro n h
  obtain ⟨m, hm1, hm2⟩ := good.it_says a
  rw [h] at hm1
  cases Result.ok_injective hm1
  simpa using hm2.symm

private theorem hold_eq_has {g : Gold} {most : Nat} (good : Good g most) (a : Account) {v : Int}
    (h : g.hold a = some v) : ∃ n, g.has a = ok (some n) ∧ n.val = v := by
  obtain ⟨m, hm1, hm2⟩ := good.it_says a
  rw [h] at hm2
  cases m with
  | none => simp at hm2
  | some n => exact ⟨n, hm1, by simpa using hm2⟩

private theorem hold_none_has {g : Gold} {most : Nat} (good : Good g most) (a : Account)
    (h : g.hold a = none) : g.has a = ok none := by
  obtain ⟨m, hm1, hm2⟩ := good.it_says a
  rw [h] at hm2
  cases m with
  | none => exact hm1
  | some n => simp at hm2

private theorem shows_open_iff {s : State Purse} {g : Game} {most : Nat}
    (good : Good g.gold most) (shows : Shows s g) (p : Purse) :
    p ∈ s.is_open ↔ g.gold.hold p.account ≠ none := by
  rw [shows.is_open p]
  constructor
  · rintro ⟨n, hn⟩
    rw [has_eq_hold good p.account n hn]
    simp
  · intro h
    cases hhold : g.gold.hold p.account with
    | none => exact absurd hhold h
    | some v =>
      obtain ⟨n, hn, -⟩ := hold_eq_has good p.account hhold
      exact ⟨n, hn⟩

private theorem shows_has_hold {s : State Purse} {g : Game} {most : Nat}
    (good : Good g.gold most) (shows : Shows s g) {p : Purse} {v : Int}
    (h : g.gold.hold p.account = some v) : s.has p = v := by
  obtain ⟨n, hn, hnv⟩ := hold_eq_has good p.account h
  rw [shows.has p n hn, hnv]

private theorem purse_highest (p : Purse) : p.account.highest = model.gold.MOST := rfl
private theorem purse_lowest (p : Purse) : p.account.lowest = 0 := rfl

private theorem does_step {g : Game} {s : State Purse} {most : Nat}
    (good : Good g.gold most) (room : most + 1 < Usize.max) (shows : Shows s g)
    {act : Act} (may : g.May act) :
    ∃ accepted g' s', g.does act = ok (accepted, g') ∧ Good g'.gold (most + 2) ∧
      act.Is accepted s s' ∧ Shows s' g' := by
  cases act with
  | open_ p =>
    obtain ⟨⟨opened, gold'⟩, hopen, good', what⟩ := answer (open_spec good (by omega) p.account)
    cases hhold : g.gold.hold p.account with
    | some v =>
      rw [hhold] at what
      rcases what with ⟨rfl, rfl⟩
      have hin : p ∈ s.is_open := (shows_open_iff good shows p).mpr (by simp [hhold])
      refine ⟨false, g, s, by simp [Game.does, hopen], good.more,
        ⟨rfl, fun _ h => h.1 hin⟩, shows⟩
    | none =>
      rw [hhold] at what
      rcases what with ⟨rfl, hhold'⟩
      have hnot : p ∉ s.is_open := fun hin => ((shows_open_iff good shows p).mp hin) hhold
      let s' : State Purse := { s with is_open := insert p s.is_open, payer := none, payee := none }
      let g' : Game := { g with gold := gold' }
      have hgood' : Good gold' (most + 2) := good'.more (n := 1)
      refine ⟨true, g', s', by simp [Game.does, hopen, g'], hgood', ⟨hnot, rfl⟩,
        ⟨fun q => ?_, fun q n hn => ?_, fun q hq => ?_, shows.made, shows.destroyed⟩⟩
      · constructor
        · intro hq
          rcases Set.mem_insert_iff.mp hq with rfl | hq
          · obtain ⟨n, hn, -⟩ := hold_eq_has hgood' q.account (v := 0) (by rw [hhold']; simp)
            exact ⟨n, hn⟩
          · have hne : g.gold.hold q.account ≠ none := (shows_open_iff good shows q).mp hq
            have hne' : gold'.hold q.account ≠ none := by
              rw [hhold']
              by_cases hqp : q.account = p.account
              · simp [hqp]
              · simp [hqp, hne]
            cases hv : gold'.hold q.account with
            | none => exact absurd hv hne'
            | some v =>
              obtain ⟨n, hn, -⟩ := hold_eq_has hgood' q.account hv
              exact ⟨n, hn⟩
        · rintro ⟨n, hn⟩
          have hv := has_eq_hold hgood' q.account n hn
          rw [hhold'] at hv
          by_cases hqp : q.account = p.account
          · exact Set.mem_insert_iff.mpr (.inl (purse_account_inj hqp))
          · simp only [hqp, ite_false] at hv
            exact Set.mem_insert_iff.mpr (.inr ((shows_open_iff good shows q).mpr (by simp [hv])))
      · have hv := has_eq_hold hgood' q.account n hn
        rw [hhold'] at hv
        by_cases hqp : q.account = p.account
        · obtain rfl := purse_account_inj hqp
          simp only [ite_true, Option.some.injEq] at hv
          have h0 : s.has q = 0 := shows.closed q hnot
          simpa [s', h0] using hv
        · simp only [hqp, ite_false] at hv
          exact shows_has_hold good shows hv
      · have hne : q ≠ p := fun h => hq (Set.mem_insert_iff.mpr (.inl h))
        have hnotq : q ∉ s.is_open := fun h => hq (Set.mem_insert_iff.mpr (.inr h))
        exact shows.closed q hnotq
  | close p =>
    obtain ⟨⟨res, gold'⟩, hclose, good', what⟩ := answer (close_spec good p.account)
    cases hhold : g.gold.hold p.account with
    | none =>
      rw [hhold] at what
      rcases what with ⟨rfl, rfl⟩
      have hnot : p ∉ s.is_open := fun hin => ((shows_open_iff good shows p).mp hin) hhold
      refine ⟨false, g, s, by simp [Game.does, hclose], good.more,
        ⟨rfl, fun _ h => hnot h.1⟩, shows⟩
    | some v =>
      rw [hhold] at what
      by_cases hv0 : v = 0
      · subst hv0
        simp only [ite_true] at what
        rcases what with ⟨rfl, hhold'⟩
        have hin : p ∈ s.is_open := (shows_open_iff good shows p).mpr (by simp [hhold])
        have hs0 : s.has p = 0 := shows_has_hold good shows hhold
        let s' : State Purse := { s with is_open := s.is_open \ {p}, payer := none, payee := none }
        let g' : Game := { g with gold := gold' }
        have hgood' : Good gold' (most + 2) := good'.more
        refine ⟨true, g', s', by simp [Game.does, hclose, g'], hgood', ⟨hin, hs0, rfl⟩,
          ⟨fun q => ?_, fun q n hn => ?_, fun q hq => ?_, shows.made, shows.destroyed⟩⟩
        · constructor
          · rintro ⟨hqin, hqne⟩
            have hne : q.account ≠ p.account := fun h => hqne (purse_account_inj h)
            have hne' : g.gold.hold q.account ≠ none := (shows_open_iff good shows q).mp hqin
            have hv' : gold'.hold q.account = g.gold.hold q.account := by
              rw [hhold']; simp [hne]
            cases hqval : gold'.hold q.account with
            | none => exact absurd (hv'.symm.trans hqval) hne'
            | some w =>
              obtain ⟨n, hn, -⟩ := hold_eq_has hgood' q.account hqval
              exact ⟨n, hn⟩
          · rintro ⟨n, hn⟩
            have hv' := has_eq_hold hgood' q.account n hn
            rw [hhold'] at hv'
            by_cases hqp : q.account = p.account
            · rw [hqp] at hv'
              simp [Purse.account, Account.isPurse] at hv'
            · simp only [hqp, false_and, ite_false] at hv'
              exact ⟨(shows_open_iff good shows q).mpr (by simp [hv']), fun h => hqp (by rw [h])⟩
        · have hv' := has_eq_hold hgood' q.account n hn
          rw [hhold'] at hv'
          by_cases hqp : q.account = p.account
          · rw [hqp] at hv'
            simp [Purse.account, Account.isPurse] at hv'
          · simp only [hqp, false_and, ite_false] at hv'
            exact shows_has_hold good shows hv'
        · by_cases hqp : q = p
          · subst hqp; exact hs0
          · have hnotq : q ∉ s.is_open := fun h => hq ⟨h, hqp⟩
            exact shows.closed q hnotq
      · simp only [hv0, ite_false] at what
        rcases what with ⟨rfl, rfl⟩
        have hsp : s.has p = v := shows_has_hold good shows hhold
        refine ⟨false, g, s, by simp [Game.does, hclose], good.more,
          ⟨rfl, fun _ h => hv0 (hsp ▸ h.2.1)⟩, shows⟩
  | make reason p amount =>
    obtain ⟨hpos, nout, hnout, hlow⟩ := may
    have hout : g.gold.hold (.Outside reason) = some nout.val :=
      has_eq_hold good (.Outside reason) nout hnout
    obtain ⟨⟨res, gold'⟩, hpay, good', what⟩ :=
      answer (pay_spec good room (.Outside reason) p.account amount)
    rw [hout] at what
    cases hhold : g.gold.hold p.account with
    | none =>
      rw [hhold] at what
      rcases what with ⟨rfl, rfl⟩
      have hnot : p ∉ s.is_open := fun hin => ((shows_open_iff good shows p).mp hin) hhold
      refine ⟨false, g, s, by simp [Game.does, hpay], good',
        ⟨rfl, fun _ h => hnot h.1⟩, shows⟩
    | some had =>
      rw [hhold] at what
      have hnotlow : ¬ nout.val - amount.val < (Account.Outside reason).lowest := by omega
      have hneacc : Account.Outside reason ≠ p.account := by simp [Purse.account]
      simp only [hnotlow, hneacc, ite_false] at what
      have hsp : s.has p = had := shows_has_hold good shows hhold
      have hin : p ∈ s.is_open := (shows_open_iff good shows p).mpr (by simp [hhold])
      by_cases hbig : had + amount.val > p.account.highest
      · simp only [hbig, ite_true] at what
        rcases what with ⟨rfl, rfl⟩
        refine ⟨false, g, s, by simp [Game.does, hpay], good',
          ⟨rfl, fun _ h => by have := h.2.2.1; unfold State.fits at this; rw [hsp] at this; rw [purse_highest] at hbig; omega⟩,
          shows⟩
      · simp only [hbig, ite_false] at what
        rcases what with ⟨rfl, hhold'⟩
        have hfits : s.fits p amount.val := by
          unfold State.fits; rw [hsp]; rw [purse_highest] at hbig; omega
        let s' : State Purse := { s with
          has := Function.update s.has p (s.has p + amount.val)
          made := s.made + amount.val
          payer := none
          payee := some p }
        let g' : Game := { g with gold := gold', made := g.made + amount.val }
        refine ⟨true, g', s', by simp [Game.does, hpay, g'], good', ⟨hin, Int.ofNat_pos.mpr hpos, hfits, rfl⟩,
          ⟨fun q => ?_, fun q n hn => ?_, fun q hq => ?_, by simp [s', g', shows.made], shows.destroyed⟩⟩
        · rw [shows_open_iff good shows q]
          have hqne : q.account ≠ Account.Outside reason := by simp [Purse.account]
          constructor
          · intro hq
            by_cases hqp : q.account = p.account
            · obtain ⟨n, hn, -⟩ := hold_eq_has good' q.account (v := had + amount.val)
                (by rw [hhold', hqp]; simp [hneacc.symm])
              exact ⟨n, hn⟩
            · have hv' : gold'.hold q.account = g.gold.hold q.account := by
                rw [hhold']; simp [hqne, hqp]
              cases hqv : gold'.hold q.account with
              | none => exact absurd (hv'.symm.trans hqv) hq
              | some w =>
                obtain ⟨n, hn, -⟩ := hold_eq_has good' q.account hqv
                exact ⟨n, hn⟩
          · rintro ⟨n, hn⟩
            have hv' := has_eq_hold good' q.account n hn
            rw [hhold'] at hv'
            by_cases hqp : q.account = p.account
            · rw [hqp, hhold]; simp
            · simp only [hqne, hqp, ite_false] at hv'
              simp [hv']
        · have hv' := has_eq_hold good' q.account n hn
          rw [hhold'] at hv'
          have hqne : q.account ≠ Account.Outside reason := by simp [Purse.account]
          by_cases hqp : q = p
          · subst hqp
            simp only [hqne, ite_false, ite_true, Option.some.injEq] at hv'
            simp [s', hsp, hv']
          · have hqne2 : q.account ≠ p.account := fun h => hqp (purse_account_inj h)
            simp only [hqne, hqne2, ite_false] at hv'
            simp [s', Function.update_of_ne hqp, shows_has_hold good shows hv']
        · have hqp : q ≠ p := fun h => hq (h ▸ hin)
          simp [s', Function.update_of_ne hqp, shows.closed q hq]
  | destroy p reason amount =>
    obtain ⟨hpos, nout, hnout, hhigh⟩ := may
    have hout : g.gold.hold (.Outside reason) = some nout.val :=
      has_eq_hold good (.Outside reason) nout hnout
    obtain ⟨⟨res, gold'⟩, hpay, good', what⟩ :=
      answer (pay_spec good room p.account (.Outside reason) amount)
    rw [hout] at what
    cases hhold : g.gold.hold p.account with
    | none =>
      rw [hhold] at what
      rcases what with ⟨rfl, rfl⟩
      have hnot : p ∉ s.is_open := fun hin => ((shows_open_iff good shows p).mp hin) hhold
      refine ⟨false, g, s, by simp [Game.does, hpay], good',
        ⟨rfl, fun _ h => hnot h.1⟩, shows⟩
    | some has =>
      rw [hhold] at what
      have hsp : s.has p = has := shows_has_hold good shows hhold
      have hin : p ∈ s.is_open := (shows_open_iff good shows p).mpr (by simp [hhold])
      by_cases hlow : has - amount.val < p.account.lowest
      · simp only [hlow, ite_true] at what
        rcases what with ⟨rfl, rfl⟩
        refine ⟨false, g, s, by simp [Game.does, hpay], good',
          ⟨rfl, fun _ h => by have := h.2.2.1; unfold State.can_pay at this; rw [hsp] at this; rw [purse_lowest] at hlow; omega⟩,
          shows⟩
      · have hneacc : p.account ≠ Account.Outside reason := by simp [Purse.account]
        have hnotbig : ¬ nout.val + amount.val > (Account.Outside reason).highest := by omega
        simp only [hlow, hneacc, hnotbig, ite_false] at what
        rcases what with ⟨rfl, hhold'⟩
        have hcan : s.can_pay p amount.val := by
          unfold State.can_pay; rw [hsp]; rw [purse_lowest] at hlow; omega
        let s' : State Purse := { s with
          has := Function.update s.has p (s.has p - amount.val)
          destroyed := s.destroyed + amount.val
          payer := some p
          payee := none }
        let g' : Game := { g with gold := gold', destroyed := g.destroyed + amount.val }
        refine ⟨true, g', s', by simp [Game.does, hpay, g'], good', ⟨hin, Int.ofNat_pos.mpr hpos, hcan, rfl⟩,
          ⟨fun q => ?_, fun q n hn => ?_, fun q hq => ?_, shows.made, by simp [s', g', shows.destroyed]⟩⟩
        · rw [shows_open_iff good shows q]
          have hqne : q.account ≠ Account.Outside reason := by simp [Purse.account]
          constructor
          · intro hq
            by_cases hqp : q.account = p.account
            · obtain ⟨n, hn, -⟩ := hold_eq_has good' q.account (v := has - amount.val)
                (by rw [hhold', hqp]; simp)
              exact ⟨n, hn⟩
            · have hv' : gold'.hold q.account = g.gold.hold q.account := by
                rw [hhold']; simp [hqne, hqp]
              cases hqv : gold'.hold q.account with
              | none => exact absurd (hv'.symm.trans hqv) hq
              | some w =>
                obtain ⟨n, hn, -⟩ := hold_eq_has good' q.account hqv
                exact ⟨n, hn⟩
          · rintro ⟨n, hn⟩
            have hv' := has_eq_hold good' q.account n hn
            rw [hhold'] at hv'
            by_cases hqp : q.account = p.account
            · rw [hqp, hhold]; simp
            · simp only [hqne, hqp, ite_false] at hv'
              simp [hv']
        · have hv' := has_eq_hold good' q.account n hn
          rw [hhold'] at hv'
          have hqne : q.account ≠ Account.Outside reason := by simp [Purse.account]
          by_cases hqp : q = p
          · subst hqp
            simp only [ite_true, Option.some.injEq] at hv'
            simp [s', hsp, hv']
          · have hqne2 : q.account ≠ p.account := fun h => hqp (purse_account_inj h)
            simp only [hqne, hqne2, ite_false] at hv'
            simp [s', Function.update_of_ne hqp, shows_has_hold good shows hv']
        · have hqp : q ≠ p := fun h => hq (h ▸ hin)
          simp [s', Function.update_of_ne hqp, shows.closed q hq]
  | pay p q amount =>
    have hpos : 0 < amount.val := may
    obtain ⟨⟨res, gold'⟩, hpay, good', what⟩ :=
      answer (pay_spec good room p.account q.account amount)
    cases hhp : g.gold.hold p.account with
    | none =>
      rw [hhp] at what
      rcases what with ⟨rfl, rfl⟩
      have hnot : p ∉ s.is_open := fun hin => ((shows_open_iff good shows p).mp hin) hhp
      refine ⟨false, g, s, by simp [Game.does, hpay], good',
        ⟨rfl, fun _ h => hnot h.1⟩, shows⟩
    | some has =>
      rw [hhp] at what
      cases hhq : g.gold.hold q.account with
      | none =>
        rw [hhq] at what
        rcases what with ⟨rfl, rfl⟩
        have hnot : q ∉ s.is_open := fun hin => ((shows_open_iff good shows q).mp hin) hhq
        refine ⟨false, g, s, by simp [Game.does, hpay], good',
          ⟨rfl, fun _ h => hnot h.2.1⟩, shows⟩
      | some had =>
        rw [hhq] at what
        have hinp : p ∈ s.is_open := (shows_open_iff good shows p).mpr (by simp [hhp])
        have hinq : q ∈ s.is_open := (shows_open_iff good shows q).mpr (by simp [hhq])
        have hsp : s.has p = has := shows_has_hold good shows hhp
        have hsq : s.has q = had := shows_has_hold good shows hhq
        by_cases hlow : has - amount.val < p.account.lowest
        · simp only [hlow, ite_true] at what
          rcases what with ⟨rfl, rfl⟩
          refine ⟨false, g, s, by simp [Game.does, hpay], good',
            ⟨rfl, fun _ h => by have := h.2.2.2.1; unfold State.can_pay at this; rw [hsp] at this; rw [purse_lowest] at hlow; omega⟩,
            shows⟩
        · have hcan : s.can_pay p amount.val := by
            unfold State.can_pay; rw [hsp]; rw [purse_lowest] at hlow; omega
          simp only [hlow, ite_false] at what
          by_cases hsame : p.account = q.account
          · simp only [hsame, ite_true] at what
            rcases what with ⟨rfl, rfl⟩
            obtain rfl := purse_account_inj hsame
            let s' : State Purse := { s with
              has := Function.update (Function.update s.has p (s.has p - amount.val)) p
                ((Function.update s.has p (s.has p - amount.val)) p + amount.val)
              payer := some p
              payee := some p }
            have hsamefn : s'.has = s.has := by
              funext x
              by_cases hxp : x = p
              · subst hxp; simp [s']
              · simp [s', Function.update_of_ne hxp]
            refine ⟨true, g, s', by simp [Game.does, hpay], good',
              ⟨hinp, hinp, Int.ofNat_pos.mpr hpos, hcan, .inl rfl, rfl⟩,
              ⟨shows.is_open, fun x n hn => by rw [hsamefn]; exact shows.has x n hn,
               fun x hx => by rw [hsamefn]; exact shows.closed x hx, shows.made, shows.destroyed⟩⟩
          · have hneq : p ≠ q := fun h => hsame (by rw [h])
            simp only [hsame, ite_false] at what
            by_cases hbig : had + amount.val > q.account.highest
            · simp only [hbig, ite_true] at what
              rcases what with ⟨rfl, rfl⟩
              refine ⟨false, g, s, by simp [Game.does, hpay], good',
                ⟨rfl, fun _ h => by
                  rcases h.2.2.2.2.1 with hpeq | hfits
                  · exact hneq hpeq
                  · unfold State.fits at hfits; rw [hsq] at hfits; rw [purse_highest] at hbig; omega⟩,
                shows⟩
            · simp only [hbig, ite_false] at what
              rcases what with ⟨rfl, hhold'⟩
              have hfits : s.fits q amount.val := by
                unfold State.fits; rw [hsq]; rw [purse_highest] at hbig; omega
              let s' : State Purse := { s with
                has := Function.update (Function.update s.has p (s.has p - amount.val)) q
                  ((Function.update s.has p (s.has p - amount.val)) q + amount.val)
                payer := some p
                payee := some q }
              let g' : Game := { g with gold := gold' }
              refine ⟨true, g', s', by simp [Game.does, hpay, g'], good',
                ⟨hinp, hinq, Int.ofNat_pos.mpr hpos, hcan, .inr hfits, rfl⟩,
                ⟨fun x => ?_, fun x n hn => ?_, fun x hx => ?_, shows.made, shows.destroyed⟩⟩
              · rw [shows_open_iff good shows x]
                constructor
                · intro hx
                  by_cases hxp : x.account = p.account
                  · obtain ⟨n, hn, -⟩ := hold_eq_has good' x.account (v := has - amount.val)
                      (by rw [hhold', hxp]; simp)
                    exact ⟨n, hn⟩
                  · by_cases hxq : x.account = q.account
                    · obtain ⟨n, hn, -⟩ := hold_eq_has good' x.account (v := had + amount.val)
                        (by rw [hhold', hxq]; simp [Ne.symm hsame])
                      exact ⟨n, hn⟩
                    · have hv' : gold'.hold x.account = g.gold.hold x.account := by
                        rw [hhold']; simp [hxp, hxq]
                      cases hxv : gold'.hold x.account with
                      | none => exact absurd (hv'.symm.trans hxv) hx
                      | some w =>
                        obtain ⟨n, hn, -⟩ := hold_eq_has good' x.account hxv
                        exact ⟨n, hn⟩
                · rintro ⟨n, hn⟩
                  have hv' := has_eq_hold good' x.account n hn
                  rw [hhold'] at hv'
                  by_cases hxp : x.account = p.account
                  · rw [hxp, hhp]; simp
                  · by_cases hxq : x.account = q.account
                    · rw [hxq, hhq]; simp
                    · simp only [hxp, hxq, ite_false] at hv'
                      simp [hv']
              · have hv' := has_eq_hold good' x.account n hn
                rw [hhold'] at hv'
                by_cases hxp : x = p
                · subst hxp
                  simp only [ite_true, Option.some.injEq] at hv'
                  simp [s', Function.update_of_ne hneq, hsp, hv']
                · by_cases hxq : x = q
                  · subst hxq
                    have hxne : x.account ≠ p.account := fun h => hxp (purse_account_inj h)
                    simp only [hxne, ite_false, ite_true, Option.some.injEq] at hv'
                    simp [s', Function.update_of_ne hneq.symm, hsq, hv']
                  · have hxnp : x.account ≠ p.account := fun h => hxp (purse_account_inj h)
                    have hxnq : x.account ≠ q.account := fun h => hxq (purse_account_inj h)
                    simp only [hxnp, hxnq, ite_false] at hv'
                    simp [s', Function.update_of_ne hxq, Function.update_of_ne hxp,
                      shows_has_hold good shows hv']
              · have hxp : x ≠ p := fun h => hx (h ▸ hinp)
                have hxq : x ≠ q := fun h => hx (h ▸ hinq)
                simp [s', Function.update_of_ne hxq, Function.update_of_ne hxp, shows.closed x hx]

private theorem Alongside.kept {done : List (Act × Bool)} {g : Game} {s : State Purse}
    (along : Alongside done g s) (few : 2 * done.length < Usize.max) :
    Good g.gold (2 * done.length) ∧ Shows s g := by
  induction along with
  | @start gold hnew =>
    obtain ⟨gold0, hnew0, good0⟩ := answer new_is_good
    rw [hnew] at hnew0
    cases Result.ok_injective hnew0
    refine ⟨good0, ⟨fun p => ?_, fun p n hn => ?_, fun _ _ => rfl, rfl, rfl⟩⟩
    · constructor
      · intro h; cases h
      · rintro ⟨n, hn⟩
        have hv := has_eq_hold good0 p.account n hn
        have h0 : gold.hold p.account = none := by
          simpa [Purse.account, Account.isPurse] using good0.nobody_yet p.account
        rw [h0] at hv
        cases hv
    · have hv := has_eq_hold good0 p.account n hn
      have h0 : gold.hold p.account = none := by
        simpa [Purse.account, Account.isPurse] using good0.nobody_yet p.account
      rw [h0] at hv
      cases hv
  | @step done g s act accepted g' s' _ may hdoes _ hshows ih =>
    have hlen : (done ++ [(act, accepted)]).length = done.length + 1 := by simp
    rw [hlen] at few ⊢
    obtain ⟨good, shows⟩ := ih (by omega)
    obtain ⟨accepted', g'', s'', hdoes', good', -, -⟩ := does_step good (by omega) shows may
    rw [hdoes] at hdoes'
    cases Result.ok_injective hdoes'
    exact ⟨by simpa [Nat.mul_add] using good', hshows⟩

theorem each_step_is_one_of_the_model : EachStepIsOneOfTheModel := by
  intro done g s few along
  obtain ⟨good, shows⟩ := along.kept (by omega)
  refine ⟨shows, fun act may => ?_⟩
  obtain ⟨accepted, g', s', hdoes, -, his, hshows⟩ := does_step good (by omega) shows may
  exact ⟨accepted, g', s', hdoes, his, hshows⟩

end rules.gold
