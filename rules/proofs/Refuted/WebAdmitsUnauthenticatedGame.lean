import Claims.Web
open Aeneas Aeneas.Std Result

namespace rules.web

/-- If `admit_game` accepts a local WebSocket connection without checking `credentials.token_matches`,
an unauthenticated local caller is admitted, violating `WebAdmissionIsSound`. -/
theorem admitting_unauthenticated_local_game_is_noticed : ¬ WebAdmissionIsSound := by
  intro h
  let req : Request := {
    host_is_us := true,
    origin := .Ours,
    fetch_site := .SameOrigin,
    opens_the_page := false,
  }
  let creds : GameCredentials := { token_matches := false, has_user := false }
  have hsound := h.2 .Local req creds
  have hbug : admit_game .Local req creds = ok (.Ok ()) := by
    simp [admit_game, admit, req, creds, core.result.Result.Insts.CoreOpsTry.branch]
  rw [hbug] at hsound
  simp [admitGameRule, admitRule, req, creds] at hsound

end rules.web
