import ZenoCore.Syntax
import ZenoCore.Semantics
import ZenoCore.Typing
import ZenoCore.Check
import ZenoCore.Values
import ZenoCore.Parts
import ZenoCore.Sound
import ZenoCore.Fuel
namespace ZenoCore

/-- **A program the checker accepts never gets stuck**, whatever the
fuel. -/
theorem checked_never_stuck (p : Program) (h : p.check = true) (fuel : Nat) :
    p.run fuel ≠ .stuck := never_stuck p (Program.check_ok h) fuel

end ZenoCore
