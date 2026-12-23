import ZenoCore
import ZenoCore.Elab
/-
`zcore run f.zeno` runs a program of the core and prints what it prints.
`zcore batch f.zeno ..` runs each file and prints one line of JSON for
each: how it ended, what it printed, and the error if there was one.
-/
open ZenoCore

def fuel : Nat := 200000

def quoteJson (s : String) : String :=
  let hex (n : Nat) := let d := Nat.toDigits 16 n
    String.ofList (List.replicate (4 - d.length) '0' ++ d)
  "\"" ++ String.join (s.toList.map fun c =>
    if c == '"' then "\\\"" else if c == '\\' then "\\\\" else if c == '\n' then "\\n"
    else if c.toNat < 32 then "\\u" ++ hex c.toNat else c.toString) ++ "\""

structure Outcome where
  how : String
  out : Array String := #[]
  msg : String := ""

def outcome (src : String) : Outcome :=
  match Elab.load src with
  | .error m => { how := if (m.splitOn "outside the core").length > 1 then "outside" else "refused", msg := m }
  | .ok ⟨p, _⟩ =>
    match p.run fuel with
    | .ok _ s => { how := "ok", out := s.out }
    | .raise k m s => { how := "raise", out := s.out, msg := s!"uncaught {k}: {m}" }
    | .stop .gone s => { how := "gone", out := s.out, msg := "this was checked with `is not none`, but it has been set to `none` since" }
    | .stop .memory s => { how := "memory", out := s.out }
    | .timeout => { how := "timeout" }
    | .stuck => { how := "stuck" }

def main (args : List String) : IO UInt32 := do
  match args with
  | ["run", f] =>
    let o := outcome (← IO.FS.readFile f)
    for l in o.out do IO.println l
    if o.how == "ok" then return 0
    IO.eprintln s!"{o.how}: {o.msg}"
    return 1
  | "batch" :: fs =>
    for f in fs do
      let o := outcome (← IO.FS.readFile f)
      let text := String.join (o.out.toList.map (· ++ "\n"))
      IO.println s!"\{\"file\": {quoteJson f}, \"how\": {quoteJson o.how}, \"out\": {quoteJson text}, \"msg\": {quoteJson o.msg}}"
    return 0
  | _ =>
    IO.eprintln "zcore run <file.zeno> | zcore batch <file.zeno> .."
    return 2
