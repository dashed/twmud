import Claims.AuthorityModel
import Proofs.Authority
open Aeneas Aeneas.Std Result

namespace rules.install.authority
open model.authority (DiskVersion CachedDigest)

private theorem is_current_total (draft : Draft) (current : Current) :
    ∃ b, is_current true true draft current = ok b := by
  cases draft with
  | Live rev =>
    cases current with
    | Live same now inv =>
      cases same <;> cases inv <;> [exact ⟨false, by simp [is_current]⟩; exact ⟨false, by simp [is_current]⟩;
        exact ⟨false, by simp [is_current]⟩;
        exact ⟨decide (rev = now), by by_cases h : rev = now <;> simp [is_current, h]⟩]
    | Offline _ _ _ => exact ⟨false, by simp [is_current]⟩
  | Offline ver kind =>
    cases current with
    | Live _ _ _ => exact ⟨false, by simp [is_current]⟩
    | Offline absent now disk =>
      cases absent
      · exact ⟨false, by simp [is_current]⟩
      · cases ver with
        | Absent a =>
          cases now with
          | Absent b =>
            cases kind <;> cases disk <;> by_cases h : a = b <;>
              exact ⟨_, by simp [is_current, FileVersion.Insts.CoreCmpPartialEqFileVersion.eq,
                FileVersion.read_discriminant, core.cmp.impls.PartialEqU64.eq, lift, h]; rfl⟩
          | Revision b =>
            cases kind <;> cases disk <;>
              exact ⟨false, by simp [is_current, FileVersion.Insts.CoreCmpPartialEqFileVersion.eq,
                FileVersion.read_discriminant]⟩
        | Revision a =>
          cases now with
          | Absent b =>
            cases kind <;> cases disk <;>
              exact ⟨false, by simp [is_current, FileVersion.Insts.CoreCmpPartialEqFileVersion.eq,
                FileVersion.read_discriminant]⟩
          | Revision b =>
            cases kind <;> cases disk <;> by_cases h : a = b <;>
              exact ⟨_, by simp [is_current, FileVersion.Insts.CoreCmpPartialEqFileVersion.eq,
                FileVersion.read_discriminant, core.cmp.impls.PartialEqU64.eq, lift, h]; rfl⟩

private theorem is_current_bool (draft : Draft) (current : Current) (p : Bool)
    (h : (is_current true true draft current = ok true) ↔ p = true) :
    is_current true true draft current = ok p := by
  obtain ⟨b, hb⟩ := is_current_total draft current
  cases b <;> cases p
  · exact hb
  · exfalso
    have htrue := h.mpr rfl
    rw [hb] at htrue
    cases Result.ok_injective htrue
  · exfalso
    have := h.mp hb
    cases this
  · exact hb

private theorem create_auth (d : DiskVersion) :
    is_current true true (.Offline (.Absent 0#u64) .CreateIfAbsent)
      (.Offline true (diskVersionOf (.Absent 0#u64) d) (observe d .Absent)) =
    ok (decide (d = .Absent)) := by
  apply is_current_bool
  rw [only_current_draft_is_authorized.1]
  cases d <;> simp [diskVersionOf, observe]

private theorem replace_v1_auth (d : DiskVersion) :
    is_current true true (.Offline (.Revision 1#u64) .Replace)
      (.Offline true (diskVersionOf (.Revision 1#u64) d) (observe d .V1)) =
    ok (decide (d = .V1)) := by
  apply is_current_bool
  rw [only_current_draft_is_authorized.1]
  cases d <;> simp [diskVersionOf, observe]

private theorem replace_v2_auth (d : DiskVersion) :
    is_current true true (.Offline (.Revision 2#u64) .Replace)
      (.Offline true (diskVersionOf (.Revision 2#u64) d) (observe d .V2)) =
    ok (decide (d = .V2)) := by
  apply is_current_bool
  rw [only_current_draft_is_authorized.1]
  cases d <;> simp [diskVersionOf, observe]

private theorem alongside_shows {done g s} (along : Alongside done g s) : Shows s g := by
  cases along with
  | start => exact ⟨rfl, rfl, rfl, rfl⟩
  | step _ _ _ _ shows => exact shows

theorem each_step_is_one_of_the_model : EachStepIsOneOfTheModel := by
  intro done g s along
  have shows := alongside_shows along
  refine ⟨shows, fun act may => ?_⟩
  have hUnch : ∀ d, after_attempt d .Unchanged = ok d := fun d => (only_current_draft_is_authorized.2.1 d).1
  have hPub := only_current_draft_is_authorized.2.2.2
  cases act with
  | reopen =>
    refine ⟨true, { g with cached := .Unknown }, { s with cached := .Unknown }, rfl,
      ⟨shows.disk.symm ▸ may, rfl⟩, ⟨shows.disk, shows.highest, rfl, shows.regressed⟩⟩
  | create_v1 =>
    have hauth := create_auth g.disk
    cases hd : g.disk
    · rw [hd] at hauth
      have hsd : s.disk = .Absent := shows.disk.trans hd
      refine ⟨true, { disk := .V1, highest := 1, cached := .KnownV1, regressed := g.regressed },
        { disk := .V1, highest := 1, cached := .KnownV1, regressed := s.regressed },
        ?_, ?_, ⟨rfl, rfl, rfl, shows.regressed⟩⟩
      · simp [Game.does, hd, hauth, hPub]
      · simp [Act.Is, model.authority.State.create_v1, hsd]
    all_goals
      rw [hd] at hauth
      have hsd : s.disk ≠ .Absent := by rw [shows.disk, hd]; decide
      refine ⟨false, g, s, ?_, ?_, shows⟩
      · simp [Game.does, hd, hauth, hUnch]
      · simp [Act.Is, model.authority.State.create_v1, hsd]
  | replace_from_v1_to_v2 =>
    have hauth := replace_v1_auth g.disk
    cases hd : g.disk
    case V1 =>
      rw [hd] at hauth
      have hsd : s.disk = .V1 := shows.disk.trans hd
      refine ⟨true,
        { disk := .V2, highest := if g.highest < 2 then 2 else g.highest, cached := .KnownV2,
          regressed := g.regressed || decide (g.highest > 2) },
        { disk := .V2, highest := if s.highest < 2 then 2 else s.highest, cached := .KnownV2,
          regressed := s.regressed || decide (s.highest > 2) },
        ?_, ?_, ⟨rfl, by simp [shows.highest], rfl, by simp [shows.regressed, shows.highest]⟩⟩
      · simp [Game.does, hd, hauth, hPub]
      · simp [Act.Is, model.authority.State.replace_from_v1_to_v2, hsd]
    all_goals
      rw [hd] at hauth
      have hsd : s.disk ≠ .V1 := by rw [shows.disk, hd]; decide
      refine ⟨false, g, s, ?_, ?_, shows⟩
      · simp [Game.does, hd, hauth, hUnch]
      · simp [Act.Is, model.authority.State.replace_from_v1_to_v2, hsd]
  | replace_stale_v1 =>
    have hauth := replace_v1_auth g.disk
    cases hd : g.disk
    case V1 =>
      rw [hd] at hauth
      have hsd : s.disk = .V1 := shows.disk.trans hd
      refine ⟨true,
        { disk := .V1, highest := g.highest, cached := .KnownV1,
          regressed := g.regressed || decide (g.highest > 1) },
        { disk := .V1, highest := s.highest, cached := .KnownV1,
          regressed := s.regressed || decide (s.highest > 1) },
        ?_, ?_, ⟨rfl, shows.highest, rfl, by simp [shows.regressed, shows.highest]⟩⟩
      · simp [Game.does, hd, hauth, hPub]
      · simp [Act.Is, model.authority.State.replace_stale_v1, hsd]
    all_goals
      rw [hd] at hauth
      have hsd : s.disk ≠ .V1 := by rw [shows.disk, hd]; decide
      refine ⟨false, g, s, ?_, ?_, shows⟩
      · simp [Game.does, hd, hauth, hUnch]
      · simp [Act.Is, model.authority.State.replace_stale_v1, hsd]
  | replace_from_v2_to_v3 =>
    have hauth := replace_v2_auth g.disk
    cases hd : g.disk
    case V2 =>
      rw [hd] at hauth
      have hsd : s.disk = .V2 := shows.disk.trans hd
      refine ⟨true,
        { disk := .V3, highest := 3, cached := .KnownV3, regressed := g.regressed },
        { disk := .V3, highest := 3, cached := .KnownV3, regressed := s.regressed },
        ?_, ?_, ⟨rfl, rfl, rfl, shows.regressed⟩⟩
      · simp [Game.does, hd, hauth, hPub]
      · simp [Act.Is, model.authority.State.replace_from_v2_to_v3, hsd]
    all_goals
      rw [hd] at hauth
      have hsd : s.disk ≠ .V2 := by rw [shows.disk, hd]; decide
      refine ⟨false, g, s, ?_, ?_, shows⟩
      · simp [Game.does, hd, hauth, hUnch]
      · simp [Act.Is, model.authority.State.replace_from_v2_to_v3, hsd]
  | disk_unreadable =>
    refine ⟨true, { g with disk := .Unreadable }, { s with disk := .Unreadable }, rfl,
      ⟨shows.disk.trans may, rfl⟩, ⟨rfl, shows.highest, shows.cached, shows.regressed⟩⟩
  | disk_readable_v2 =>
    refine ⟨true, { g with disk := .V2 }, { s with disk := .V2 }, rfl,
      ⟨shows.disk.trans may, rfl⟩, ⟨rfl, shows.highest, shows.cached, shows.regressed⟩⟩

end rules.install.authority
