import Claims.InstallOrder
open Aeneas Aeneas.Std Result

namespace rules.install.order

theorem each_step_is_one_of_the_model : EachStepIsOneOfTheModel := by
  rintro ⟨files, live, tmp, mended, live_may, tmp_may, chances⟩ save where_ ready
  cases chances
  case' cons a rest =>
    cases a
    case' well =>
      cases rest
      case' cons b rest =>
        cases b
        case' well =>
          cases rest
          case' cons c rest =>
            cases c
            case' well =>
              cases rest
              case' cons d rest =>
                cases d
                case' well =>
                  cases rest
                  case' cons e _ => cases e
  all_goals
    cases where_
    case' mended =>
      have h : live = none := ready.1
      subst live
  all_goals
    simp [install, stage, finish, observed, record, disk, Machine.operation, Machine.change_new,
      Machine.new, Machine.set_new, Trace, changed, Enabled, names, start, clear, advance]

theorem successful_save : SuccessfulSave := by
  intro save
  simp [Success, first, written, install, stage, finish, observed, record, disk,
    Machine.operation, Machine.change_new, Machine.new, Machine.set_new]

end rules.install.order
