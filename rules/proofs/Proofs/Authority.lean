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
        | Offline absent now disk =>
          simp [is_current]
      | Offline ver kind =>
        cases current with
        | Live same_actor now inv =>
          simp [is_current]
        | Offline absent now disk =>
          cases absent
          · simp [is_current]
          · cases kind <;> cases disk
            · cases ver <;> cases now
              · by_cases h : _ = _
                · simp [is_current, FileVersion.Insts.CoreCmpPartialEqFileVersion.eq,
                    FileVersion.read_discriminant, core.cmp.impls.PartialEqU64.eq, lift, h]
                · simp [is_current, FileVersion.Insts.CoreCmpPartialEqFileVersion.eq,
                    FileVersion.read_discriminant, core.cmp.impls.PartialEqU64.eq, lift, h, eq_comm]
              · simp [is_current, FileVersion.Insts.CoreCmpPartialEqFileVersion.eq,
                  FileVersion.read_discriminant]
              · simp [is_current, FileVersion.Insts.CoreCmpPartialEqFileVersion.eq,
                  FileVersion.read_discriminant]
              · by_cases h : _ = _
                · simp [is_current, FileVersion.Insts.CoreCmpPartialEqFileVersion.eq,
                    FileVersion.read_discriminant, core.cmp.impls.PartialEqU64.eq, lift, h]
                · simp [is_current, FileVersion.Insts.CoreCmpPartialEqFileVersion.eq,
                    FileVersion.read_discriminant, core.cmp.impls.PartialEqU64.eq, lift, h, eq_comm]
            · cases ver <;> cases now <;>
                simp [is_current, FileVersion.Insts.CoreCmpPartialEqFileVersion.eq,
                  FileVersion.read_discriminant, core.cmp.impls.PartialEqU64.eq, lift]
            · cases ver <;> cases now <;>
                simp [is_current, FileVersion.Insts.CoreCmpPartialEqFileVersion.eq,
                  FileVersion.read_discriminant, core.cmp.impls.PartialEqU64.eq, lift]
            · cases ver <;> cases now <;>
                simp [is_current, FileVersion.Insts.CoreCmpPartialEqFileVersion.eq,
                  FileVersion.read_discriminant, core.cmp.impls.PartialEqU64.eq, lift]
            · cases ver <;> cases now <;>
                simp [is_current, FileVersion.Insts.CoreCmpPartialEqFileVersion.eq,
                  FileVersion.read_discriminant, core.cmp.impls.PartialEqU64.eq, lift]
            · cases ver <;> cases now
              · by_cases h : _ = _
                · simp [is_current, FileVersion.Insts.CoreCmpPartialEqFileVersion.eq,
                    FileVersion.read_discriminant, core.cmp.impls.PartialEqU64.eq, lift, h]
                · simp [is_current, FileVersion.Insts.CoreCmpPartialEqFileVersion.eq,
                    FileVersion.read_discriminant, core.cmp.impls.PartialEqU64.eq, lift, h, eq_comm]
              · simp [is_current, FileVersion.Insts.CoreCmpPartialEqFileVersion.eq,
                  FileVersion.read_discriminant]
              · simp [is_current, FileVersion.Insts.CoreCmpPartialEqFileVersion.eq,
                  FileVersion.read_discriminant]
              · by_cases h : _ = _
                · simp [is_current, FileVersion.Insts.CoreCmpPartialEqFileVersion.eq,
                    FileVersion.read_discriminant, core.cmp.impls.PartialEqU64.eq, lift, h]
                · simp [is_current, FileVersion.Insts.CoreCmpPartialEqFileVersion.eq,
                    FileVersion.read_discriminant, core.cmp.impls.PartialEqU64.eq, lift, h, eq_comm]
            · cases ver <;> cases now <;>
                simp [is_current, FileVersion.Insts.CoreCmpPartialEqFileVersion.eq,
                  FileVersion.read_discriminant, core.cmp.impls.PartialEqU64.eq, lift]
            · cases ver <;> cases now <;>
                simp [is_current, FileVersion.Insts.CoreCmpPartialEqFileVersion.eq,
                  FileVersion.read_discriminant, core.cmp.impls.PartialEqU64.eq, lift]
  · intro draft
    simp [after_attempt]
  · intro old_rev next_ver next_rev
    simp [after_attempt]
  · intro old_ver old_kind next_ver next_rev
    simp [after_attempt]

end rules.install.authority
