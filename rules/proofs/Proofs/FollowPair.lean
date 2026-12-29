import Claims.Handover
open Aeneas Aeneas.Std Result WP
open rules.install.collection (Unfinished)

namespace rules.install.handover

-- Reduce the Rust calls until the first error or the final answer.
macro "follow_pair" : tactic => `(tactic| repeat first
  | simp only [collection.publish, collection.retry, collection.finish, actual,
      Pair.Insts.RulesInstallCollectionTransfer,
      Pair.Insts.RulesInstallCollectionTransfer.keep_receipt,
      Pair.Insts.RulesInstallCollectionTransfer.publish,
      Pair.Insts.RulesInstallCollectionTransfer.saved,
      Pair.Insts.RulesInstallCollectionTransfer.complete,
      Pair.Insts.RulesInstallCollectionTransfer.retire, observed, attempt,
      collection.finish.closure.Insts.CoreOpsFunctionFnOnceTupleClause0_ErrorUnfinished,
      collection.retry.closure.Insts.CoreOpsFunctionFnOnceTupleClause0_ErrorUnfinished,
      collection.finish.closure.Insts.CoreOpsFunctionFnOnceTupleClause0_ErrorUnfinished.call_once,
      collection.retry.closure.Insts.CoreOpsFunctionFnOnceTupleClause0_ErrorUnfinished.call_once,
      P.Insts.CoreOpsFunctionFnOnceTupleEUnfinished,
      P.Insts.CoreOpsFunctionFnOnceTupleAUnfinished,
      P.Insts.CoreOpsFunctionFnOnceTupleEUnfinished.call_once,
      P.Insts.CoreOpsFunctionFnOnceTupleAUnfinished.call_once,
      Unfinished.Checking.constructor, Unfinished.Action.constructor,
      lift, bind_ok, bind_tc_ok, uncurry_apply_pair, core.result.Result.map_err,
      core.result.Result.Insts.CoreOpsTry.branch,
      core.result.Result.Insts.CoreOpsTry_traitFromResidualResult.from_residual,
      core.convert.FromSame, core.convert.FromSame.from, ite_true, ite_false, Bool.false_eq_true,
      decide_true, decide_false, reduceCtorEq]
  | dsimp only)

end rules.install.handover
