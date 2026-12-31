import Claims.Web
open Aeneas Aeneas.Std Result

namespace rules.web

private theorem admit_matches_rule (mode : Mode) (req : Request) :
    admit mode req = ok (admitRule mode req) := by
  rcases req with ⟨host, origin, site, opens⟩
  cases mode <;> cases host <;> cases origin <;> cases site <;> cases opens <;>
    simp [admit, admitRule]

theorem web_admission_is_sound : WebAdmissionIsSound := by
  refine ⟨admit_matches_rule, ?_⟩
  intro mode req creds
  rcases req with ⟨host, origin, site, opens⟩
  rcases creds with ⟨tok, user⟩
  cases mode <;> cases host <;> cases origin <;> cases site <;> cases opens <;>
    cases tok <;> cases user <;>
    simp [admit_game, admit, admitGameRule, admitRule,
      core.result.Result.Insts.CoreOpsTry.branch,
      core.result.Result.Insts.CoreOpsTry_traitFromResidualResult.from_residual,
      core.convert.FromSame]

end rules.web
