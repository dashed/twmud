import Claims.HandoverModel
import Proofs.Handover
open Aeneas Aeneas.Std Result
open rules.install.collection (Owner Unfinished)

namespace rules.install.handover
open model.kept (Stage State)

private theorem retire_trace (stop : Call) (s0 s1 s2 : State) (owner : Owner) (log : Calls)
    (h1 : Step s0 .clearOther s1) (h2 : Step s1 .clearDecision s2)
    (hstage : s2.stage = .Ready) (howner : s2.owner = some owner)
    (hprefix : ∀ c ∈ log, c ≠ stop)
    (hinit : ∃ sInit, Trace stop sInit log.reverse s0) :
    ∃ res out s', retire stop owner log = ok (res, out) ∧
      (∀ sStart, Trace stop sStart log.reverse s0 → Trace stop sStart out.reverse s') ∧
      (∀ o, res = .Ok o → s'.stage = .Ready ∧ s'.owner = some o) := by
  have append_trace : ∀ {sA sB sC : State} {xs ys : Calls},
      (∀ c ∈ xs, c ≠ stop) → Trace stop sA xs sB → Trace stop sB ys sC →
      Trace stop sA (xs ++ ys) sC := by
    intro sA sB sC xs ys hne t1 t2
    induction t1 with
    | nil _ => exact t2
    | failed heq _ => exact absurd heq (hne _ (List.mem_cons_self ..))
    | ok hc hs _ ih =>
      exact .ok hc hs (ih (fun c hc' => hne c (List.mem_cons_of_mem _ hc')) t2)
  have hrev : ∀ c ∈ log.reverse, c ≠ stop := fun c hc => hprefix c (List.mem_reverse.mp hc)
  by_cases hco : stop = .clearOther
  · subst hco
    refine ⟨.Err (.Receipt owner ()), .clearOther :: log, s0, by simp [retire],
      fun sStart hs => ?_, fun _ h => by cases h⟩
    simpa [List.reverse_cons] using append_trace hrev hs (.failed rfl h1)
  · by_cases hcd : stop = .clearDecision
    · subst hcd
      refine ⟨.Err (.Receipt owner ()), .clearDecision :: .clearOther :: log, s1,
        by simp [retire, hco], fun sStart hs => ?_, fun _ h => by cases h⟩
      have htail : Trace .clearDecision s0 [.clearOther, .clearDecision] s1 :=
        .ok (by decide) h1 (.failed rfl h2)
      simpa [List.reverse_cons, List.append_assoc] using append_trace hrev hs htail
    · refine ⟨.Ok owner, .clearDecision :: .clearOther :: log, s2, by simp [retire, hco, hcd],
        fun sStart hs => ?_, fun o ho => by cases ho; exact ⟨hstage, howner⟩⟩
      have htail : Trace stop s0 [.clearOther, .clearDecision] s2 :=
        .ok (Ne.symm hco) h1 (.ok (Ne.symm hcd) h2 (.nil s2))
      simpa [List.reverse_cons, List.append_assoc] using append_trace hrev hs htail

private theorem finish_trace (marked saved installed : Bool) (stop : Call) :
    ∃ res log s',
      settle marked saved installed stop = ok (res, log) ∧
      Trace stop (startFinish marked saved) log.reverse s' ∧
      (∀ owner, res = .Ok owner → s'.stage = .Ready ∧ s'.owner = some owner) := by
  by_cases hrd : stop = .readDecision
  · subst hrd
    refine ⟨.Err (.Checking ()), [.readDecision], startFinish marked saved, by simp [settle],
      .failed rfl (.readDecision _), fun _ h => by cases h⟩
  · cases marked
    · cases installed
      · have s0 := startFinish false false
        have hret := retire_trace stop s0
          { stage := .Retiring, recipient_verified := false, owner := some .Previous }
          { stage := .Ready, recipient_verified := false, owner := some .Previous }
          .Previous [.readDecision]
          .clearOther_prepared (.clearDecision false .Previous) rfl rfl
          (by intro c hc; simp at hc; subst hc; exact Ne.symm hrd)
          ⟨s0, .ok (Ne.symm hrd) (.readDecision _) (.nil _)⟩
        obtain ⟨res, out, s', hret_eq, htr, hok⟩ := hret
        refine ⟨res, out, s', by simp [settle, hrd, hret_eq],
          htr s0 (.ok (Ne.symm hrd) (.readDecision _) (.nil _)), hok⟩
      · refine ⟨.Err .MissingReceipt, [.readDecision], startFinish false saved,
          by simp [settle, hrd], .ok (Ne.symm hrd) (.readDecision _) (.nil _), fun _ h => by cases h⟩
    · by_cases hrg : stop = .readGiver
      · subst hrg
        cases saved
        · refine ⟨.Err (.Action ()), [.readGiver, .readDecision], startFinish true false,
            by simp [settle], .ok (by decide) (.readDecision _) (.failed rfl .readGiver_published),
            fun _ h => by cases h⟩
        · refine ⟨.Err (.Action ()), [.readGiver, .readDecision], startFinish true true,
            by simp [settle], .ok (by decide) (.readDecision _) (.failed rfl .readGiver_both),
            fun _ h => by cases h⟩
      · cases saved
        · by_cases hrec : stop = .recipientStep
          · subst hrec
            refine ⟨.Err (.Action ()), [.recipientStep, .readGiver, .readDecision], startFinish true false,
              by simp [settle],
              .ok (by decide) (.readDecision _)
                (.ok (by decide) .readGiver_published (.failed rfl .recipientStep)),
              fun _ h => by cases h⟩
          · by_cases hgiv : stop = .giverStep
            · subst hgiv
              refine ⟨.Err (.Action ()), [.giverStep, .recipientStep, .readGiver, .readDecision],
                { stage := .Published, recipient_verified := true, owner := some .Transferred },
                by simp [settle],
                .ok (by decide) (.readDecision _)
                  (.ok (by decide) .readGiver_published
                    (.ok (by decide) .recipientStep (.failed rfl .giverStep))),
                fun _ h => by cases h⟩
            · have hbase : Trace stop (startFinish true false)
                ([.giverStep, .recipientStep, .readGiver, .readDecision].reverse)
                { stage := .Both, recipient_verified := true, owner := some .Transferred } :=
                .ok (Ne.symm hrd) (.readDecision _)
                  (.ok (Ne.symm hrg) .readGiver_published
                    (.ok (Ne.symm hrec) .recipientStep
                      (.ok (Ne.symm hgiv) .giverStep (.nil _))))
              have hret := retire_trace stop
                { stage := .Both, recipient_verified := true, owner := some .Transferred }
                { stage := .Retiring, recipient_verified := true, owner := some .Transferred }
                { stage := .Ready, recipient_verified := false, owner := some .Transferred }
                .Transferred [.giverStep, .recipientStep, .readGiver, .readDecision]
                (.clearOther_both .Transferred) (.clearDecision true .Transferred) rfl rfl
                (by
                  intro c hc
                  simp only [List.mem_cons, List.not_mem_nil, or_false] at hc
                  rcases hc with rfl | rfl | rfl | rfl <;> exact Ne.symm ‹_›)
                ⟨startFinish true false, hbase⟩
              obtain ⟨res, out, s', hret_eq, htr, hok⟩ := hret
              refine ⟨res, out, s', by simp [settle, hrd, hrg, hrec, hgiv, hret_eq],
                htr _ hbase, hok⟩
        · have hbase : Trace stop (startFinish true true) ([.readGiver, .readDecision].reverse)
            { stage := .Both, recipient_verified := true, owner := some .Transferred } :=
            .ok (Ne.symm hrd) (.readDecision _) (.ok (Ne.symm hrg) .readGiver_both (.nil _))
          have hret := retire_trace stop
            { stage := .Both, recipient_verified := true, owner := some .Transferred }
            { stage := .Retiring, recipient_verified := true, owner := some .Transferred }
            { stage := .Ready, recipient_verified := false, owner := some .Transferred }
            .Transferred [.readGiver, .readDecision]
            (.clearOther_both .Transferred) (.clearDecision true .Transferred) rfl rfl
            (by
              intro c hc
              simp only [List.mem_cons, List.not_mem_nil, or_false] at hc
              rcases hc with rfl | rfl <;> exact Ne.symm ‹_›)
            ⟨startFinish true true, hbase⟩
          obtain ⟨res, out, s', hret_eq, htr, hok⟩ := hret
          refine ⟨res, out, s', by simp [settle, hrd, hrg, hret_eq],
            htr _ hbase, hok⟩

theorem each_step_is_one_of_the_model : EachStepIsOneOfTheModel := by
  obtain ⟨hpub, hfin, hret⟩ := the_pair_keeps_its_decision
  refine ⟨?_, ?_, ?_⟩
  · intro stop
    have hp := hpub stop
    cases stop with
    | prepare =>
      exact ⟨.Err (), [.prepare], { stage := .Ready, recipient_verified := false, owner := none },
        hp, .failed rfl .prepare, fun h => by cases h⟩
    | decide =>
      exact ⟨.Err (), [.decide, .prepare],
        { stage := .Prepared, recipient_verified := false, owner := none },
        hp, .ok (by decide) .prepare (.failed rfl .decide), fun h => by cases h⟩
    | _ =>
      exact ⟨.Ok (), [.decide, .prepare],
        { stage := .Published, recipient_verified := false, owner := some .Transferred },
        hp, .ok (by decide) .prepare (.ok (by decide) .decide (.nil _)), fun _ => rfl⟩
  · intro marked saved installed stop
    obtain ⟨res, log, s', hset, htr, hok⟩ := finish_trace marked saved installed stop
    exact ⟨res, log, s', (hfin marked saved installed stop).trans hset, htr, hok⟩
  · intro marked saved installed stop why
    cases why with
    | Receipt owner e =>
      have hrt := retire_trace stop
        { stage := .Retiring, recipient_verified := true, owner := some owner }
        { stage := .Retiring, recipient_verified := true, owner := some owner }
        { stage := .Ready, recipient_verified := false, owner := some owner }
        owner [] (.clearOther_retiring true owner) (.clearDecision true owner) rfl rfl
        (by intro c hc; cases hc)
        ⟨{ stage := .Retiring, recipient_verified := true, owner := some owner }, .nil _⟩
      obtain ⟨res, out, s', hreq, htr, hok⟩ := hrt
      exact ⟨res, out, s', (hret marked saved installed stop (.Receipt owner e)).trans hreq,
        htr _ (.nil _), hok⟩
    | Checking e =>
      obtain ⟨res, log, s', hset, htr, hok⟩ := finish_trace marked saved installed stop
      exact ⟨res, log, s', (hret marked saved installed stop (.Checking e)).trans hset, htr, hok⟩
    | Action e =>
      obtain ⟨res, log, s', hset, htr, hok⟩ := finish_trace marked saved installed stop
      exact ⟨res, log, s', (hret marked saved installed stop (.Action e)).trans hset, htr, hok⟩
    | MissingReceipt =>
      obtain ⟨res, log, s', hset, htr, hok⟩ := finish_trace marked saved installed stop
      exact ⟨res, log, s', (hret marked saved installed stop .MissingReceipt).trans hset, htr, hok⟩

end rules.install.handover
