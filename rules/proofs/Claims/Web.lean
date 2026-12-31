import Rules.Funs
open Aeneas Aeneas.Std Result

/-! B3: Only the owner's browser (`Mode.Local` with matching token and `Origin.Ours`) or an
authenticated proxy user (`Mode.Proxied` with user header and `Origin.Ours`) is admitted to play
through `tw web`, and every ordinary request obeys the `Host`, `Origin`, and `Sec-Fetch-Site` rules. -/

namespace rules.web

/-- Reference specification for ordinary HTTP request admission (`admit`). -/
def admitRule (mode : Mode) (req : Request) : core.result.Result Unit Refusal :=
  if !req.host_is_us then .Err .Host
  else
    match req.origin with
    | .Other => .Err .Origin
    | .Absent | .Ours =>
        match req.fetch_site with
        | .Absent | .SameOrigin | .None => .Ok ()
        | .Other =>
            match mode with
            | .Proxied => if req.opens_the_page then .Ok () else .Err .Site
            | .Local => .Err .Site

/-- Reference specification for WebSocket game admission (`admit_game`). -/
def admitGameRule (mode : Mode) (req : Request) (creds : GameCredentials) :
    core.result.Result Unit Refusal :=
  match admitRule mode req with
  | .Err e => .Err e
  | .Ok () =>
      match req.origin with
      | .Ours =>
          match mode with
          | .Local => if creds.token_matches then .Ok () else .Err .Token
          | .Proxied => if creds.has_user then .Ok () else .Err .User
      | .Absent | .Other => .Err .Origin

/-- Both `admit` and `admit_game` always return the exact specification result. -/
def WebAdmissionIsSound : Prop :=
  (∀ (mode : Mode) (req : Request), admit mode req = ok (admitRule mode req)) ∧
  (∀ (mode : Mode) (req : Request) (creds : GameCredentials),
    admit_game mode req creds = ok (admitGameRule mode req creds))

end rules.web
