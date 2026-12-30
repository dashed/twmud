import Claims.Authority
open Aeneas Aeneas.Std Result

namespace rules.install.authority

theorem only_current_draft_is_authorized : OnlyCurrentDraftIsAuthorized := by
  refine ⟨?_, ?_, ?_, ?_⟩
  · intro same_world same_name draft current
    cases same_world <;> cases same_name
    · simp [is_current]
    · simp [is_current]
    · simp [is_current]
    · cases draft with
      | Live rev =>
        cases current with
        | Live same_actor now inv =>
          cases same_actor <;> cases inv <;> by_cases h : rev = now
          · simp [is_current]
          · simp [is_current]
          · simp [is_current]
          · simp [is_current]
          · simp [is_current, h]
          · simp [is_current, h]
          · simp [is_current, h]
          · simp [is_current, h, eq_comm]
        | Offline absent now orig =>
          simp [is_current]
      | Offline ver =>
        cases current with
        | Live same_actor now inv =>
          simp [is_current]
        | Offline absent now orig =>
          cases absent <;> cases orig
          · simp [is_current]
          · simp [is_current]
          · cases ver <;> cases now <;>
              simp [is_current, FileVersion.Insts.CoreCmpPartialEqFileVersion.eq,
                FileVersion.read_discriminant, core.cmp.impls.PartialEqU64.eq, lift]
          · cases ver with
            | Absent x =>
              cases now with
              | Absent y =>
                by_cases h : x = y
                · simp [is_current, FileVersion.Insts.CoreCmpPartialEqFileVersion.eq,
                    FileVersion.read_discriminant, core.cmp.impls.PartialEqU64.eq, lift, h]
                · simp [is_current, FileVersion.Insts.CoreCmpPartialEqFileVersion.eq,
                    FileVersion.read_discriminant, core.cmp.impls.PartialEqU64.eq, lift, h, eq_comm]
              | Revision y =>
                simp [is_current, FileVersion.Insts.CoreCmpPartialEqFileVersion.eq,
                  FileVersion.read_discriminant]
            | Revision x =>
              cases now with
              | Absent y =>
                simp [is_current, FileVersion.Insts.CoreCmpPartialEqFileVersion.eq,
                  FileVersion.read_discriminant]
              | Revision y =>
                by_cases h : x = y
                · simp [is_current, FileVersion.Insts.CoreCmpPartialEqFileVersion.eq,
                    FileVersion.read_discriminant, core.cmp.impls.PartialEqU64.eq, lift, h]
                · simp [is_current, FileVersion.Insts.CoreCmpPartialEqFileVersion.eq,
                    FileVersion.read_discriminant, core.cmp.impls.PartialEqU64.eq, lift, h, eq_comm]
  · intro draft
    simp [after_attempt]
  · intro old_rev next_ver next_rev
    simp [after_attempt]
  · intro old_ver next_ver next_rev
    simp [after_attempt]

end rules.install.authority
