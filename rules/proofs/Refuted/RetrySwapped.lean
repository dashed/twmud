import Claims.Retry
open Aeneas Aeneas.Std Result

namespace rules.install.collection

-- A failed directory check can be followed by a confirmed publication
-- and a refused cleanup. The opposite order conveys a different right.
private def disk : Transfer Bool Unit Unit where
  keep_receipt := fun s => ok (.Ok (), s)
  publish := fun s => ok (.Ok (), s)
  saved := fun s => if s then ok (.Ok true, s) else ok (.Err (), true)
  complete := fun s => ok (.Err (), s)
  retire := fun s => ok (.Ok (), s)

theorem swapping_the_two_causes_is_noticed : ¬ EachAttemptKeepsItsCause := by
  intro keeps
  have failed : finish disk false true = ok (.Err (.Checking ()), true) := by
    simp only [finish, disk,
      Unfinished.Checking.constructor,
      P.Insts.CoreOpsFunctionFnOnceTupleEUnfinished.call_once,
      bind_ok, bind_tc_ok, uncurry_apply_pair, core.result.Result.map_err,
      core.result.Result.Insts.CoreOpsTry.branch,
      core.result.Result.Insts.CoreOpsTry_traitFromResidualResult.from_residual,
      core.convert.FromSame.from,
      ite_true, ite_false, Bool.false_eq_true]
  have last : retry disk true true (.Checking ()) = ok (.Err (.Action ()), true) := by
    simp only [retry, finish, disk,
      Unfinished.Checking.constructor, Unfinished.Action.constructor,
      P.Insts.CoreOpsFunctionFnOnceTupleEUnfinished.call_once,
      P.Insts.CoreOpsFunctionFnOnceTupleAUnfinished.call_once,
      bind_ok, bind_tc_ok, uncurry_apply_pair, core.result.Result.map_err,
      core.result.Result.Insts.CoreOpsTry.branch,
      core.result.Result.Insts.CoreOpsTry_traitFromResidualResult.from_residual,
      core.convert.FromSame.from, ite_true]
  have wanted := (((keeps Bool Unit Unit disk false true).2 _ _ failed).2 _ _ last).1
  have wrong : settle disk false true = ok (.Err ⟨.Action (), .Checking ()⟩, true) := by
    simp only [settle, failed, last, bind_ok, uncurry_apply_pair]
  have impossible := Result.ok_injective (wrong.symm.trans wanted)
  cases impossible

end rules.install.collection
