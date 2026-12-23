#!/usr/bin/env python3
"""Random programs of Zeno's core.

    python3 proofs/generate.py 17        # the program of seed 17
    python3 proofs/generate.py 17 --safe # one in which nothing raises
    python3 proofs/generate.py 17 --past # one without the shapes of faults already written down
    python3 proofs/generate.py 17 --bare # one a build with no collector takes

Each program keeps to the core of docs/proofs.md, checks, and ends:
functions call only functions above them, and every loop counts. Names
come from a small set on purpose, so that blocks, functions inside
functions, patterns and loops often declare a name that is around them.
"""
import random
import sys

NAMES = ["a", "b", "c", "n", "v", "x"]
EDGE = [0, 1, 2, 3, 5, 7, 10, 63, 64, 255, 1000, 2**31, 2**62, 2**63 - 1]
WORDS = ["", "a", "ab", "b", "Zed", "é", "x y", "q\\\"q", "l\\nm", "0"]


class Name:
    """`known` is of a variable of a type `t or none`: True where an
    earlier line says it holds a value, None where that is not sure."""

    def __init__(self, type, var=False, known=False, call=False):
        self.type, self.var, self.known, self.call = type, var, known, call


def opt(t):
    return ("opt", t)


def lst(t):
    return ("list", t)


def show(t):
    if isinstance(t, str):
        return t
    if t[0] == "opt":
        return show(t[1]) + " or none"
    if t[0] == "list":
        return f"list[{show(t[1])}]"
    if t[0] == "fn":
        r = show(t[2])
        if isinstance(t[2], tuple) and t[2][0] == "opt":
            r = f"({r})"
        return f"function({', '.join(show(p) for p in t[1])}) -> {r}"
    raise ValueError(t)


class Program:
    def __init__(self, seed, size=1.0, safe=False, past=False, bare=False):
        # What a firmware build, and one with no collector, take: nothing is
        # caught, and every value is a number, a bool, text or an enum.
        self.bare = bare
        safe, past = safe or bare, past or bare
        # Past the faults already written down: no name is used twice where
        # there are functions in functions, and none is in a `case`.
        self.past, self.unique = past, past and seed % 3 != 0
        self.cased = 0
        self.safe = safe
        self.tested = {}
        self.r = random.Random(seed)
        self.size = size
        self.lines = []
        self.indent = 0
        self.scopes = [{}]
        self.count = 0
        self.classes = {}
        self.enums = {}
        self.loop = 0
        self.ret = None
        self.calls = 0

    # --- names

    def lookup(self, name):
        for scope in reversed(self.scopes):
            if name in scope:
                return scope[name]
        return None

    def seen(self, want):
        """The names in sight for which `want` holds."""
        done, found = set(), []
        for scope in reversed(self.scopes):
            for name, what in scope.items():
                if name not in done:
                    done.add(name)
                    if want(what):
                        found.append((name, what))
        return found

    def pick(self, taken=()):
        """A name for what a pattern or a function takes."""
        if self.unique:
            self.count += 1
            return f"w{self.count}"
        return self.r.choice([m for m in NAMES if m not in taken])

    def fresh(self):
        """A name this block has not declared, most often one that a
        block around it has."""
        free = [n for n in NAMES if n not in self.scopes[-1] and n != self.tested.get(len(self.scopes))]
        if free and not self.unique and self.r.random() < 0.8:
            return self.r.choice(free)
        self.count += 1
        return f"w{self.count}"

    def out(self, line):
        self.lines.append("    " * self.indent + line)

    # --- types

    def base(self):
        return self.r.choices(["int", "bool", "str"], [5, 2, 3])[0]

    def type(self, depth=1):
        k = self.r.random()
        if depth <= 0 or k < 0.45:
            return self.base()
        if self.bare and not (0.8 <= k and self.enums):
            return opt("int") if k < 0.6 else self.base()
        if k < 0.65:
            return lst(self.type(depth - 1))
        if k < 0.8:
            return opt(self.r.choice(["int", "str", lst("int")] + list(self.classes)))
        if k < 0.9 and self.classes:
            return self.r.choice(list(self.classes))
        if self.enums:
            return self.r.choice(list(self.enums))
        return "int"

    # --- expressions

    def expr(self, t, d=2):
        r = self.r
        names = self.seen(lambda w: (w.type == t and w.known is False) or (w.known and w.type == opt(t)))
        if names and r.random() < (0.45 if d > 0 else 0.75):
            return r.choice(names)[0]
        if d > 0 and r.random() < 0.12 and not self.plain:
            return f"(if {self.expr('bool', d - 1)} {{ {self.expr(t, d - 1)} }} else {{ {self.expr(t, d - 1)} }})"
        if d > 0 and r.random() < 0.25 and self.calls < 12:
            fs = self.seen(lambda w: isinstance(w.type, tuple) and w.type[0] == "fn" and w.type[2] == t)
            if fs:
                self.calls += 1
                name, what = r.choice(fs)
                return f"{name}({self.given(what, d - 1)})"
        if d > 0 and r.random() < 0.15:
            found = [(n, f) for n, w in self.seen(lambda w: w.type in self.classes)
                     for f, u in self.classes[w.type] if u == t]
            if found:
                n, f = r.choice(found)
                return f"{n}.{f}"
        if d > 0 and r.random() < 0.2:
            xs = self.seen(lambda w: w.type == lst(t) and w.known is False)
            if xs:
                name = r.choice(xs)[0]
                return f"{name}[{self.index(name, d - 1)}]"
        return getattr(self, "e_" + (t if t in ("int", "bool", "str") else t[0] if isinstance(t, tuple)
                                      else "class" if t in self.classes else "enum"))(t, d)

    plain = 0

    def given(self, what, d):
        """The arguments of a call."""
        self.plain += self.past
        found = ", ".join(self.expr(p, d) for p in what.type[1])
        self.plain -= self.past
        return found

    def index(self, xs, d):
        r = self.r
        if self.safe:
            return r.choice(["0", f"{self.expr('int', d)} % len({xs})", f"len({xs}) - 1"])
        k = r.random()
        if k < 0.4:
            return str(r.randrange(3))
        if k < 0.7:
            return f"{self.expr('int', d)} % 3"
        return self.expr("int", d)

    def e_int(self, t, d):
        r = self.r
        if self.safe and d > 0 and r.random() < 0.5:
            op = r.choice(["+", "-", "*", "//", "%", "&", "|", "^", "<<", ">>"])
            b = str(r.randrange(1, 8)) if op in ("//", "%", "<<", ">>") else f"({self.expr('int', d - 1)}) % 100"
            return f"(({self.expr('int', d - 1)} % 1000) {op} {b})"
        if d <= 0 or r.random() < 0.25 or self.safe:
            n = r.choice(EDGE) if r.random() < 0.3 and not self.safe else r.randrange(10)
            return str(-n) if r.random() < 0.15 else str(n)
        k = r.random()
        if k < 0.62:
            op = r.choice(["+", "+", "-", "-", "*", "//", "%", "&", "|", "^", "<<", ">>"])
            b = str(r.randrange(8)) if op in ("<<", ">>") and r.random() < 0.8 else self.expr("int", d - 1)
            return f"({self.expr('int', d - 1)} {op} {b})"
        if k < 0.7:
            return f"({r.choice('-~')}{self.expr('int', 0)})".replace("--", "- -")
        if k < 0.88:
            return f"len({self.expr(r.choice(['str', lst('int'), lst('str')]), d - 1)})"
        if self.enums and k < 0.96:
            return self.match_value(t, d)
        return str(r.randrange(100))

    def e_bool(self, t, d):
        r = self.r
        if d <= 0 or r.random() < 0.1:
            return r.choice(["true", "false"])
        k = r.random()
        if k < 0.45:
            return f"({self.expr('int', d - 1)} {r.choice(['<', '<=', '>', '>=', '==', '!='])} {self.expr('int', d - 1)})"
        if k < 0.6:
            return f"({self.expr('bool', d - 1)} {r.choice(['and', 'or'])} {self.expr('bool', d - 1)})"
        if k < 0.68:
            return f"(not {self.expr('bool', d - 1)})"
        if k < 0.78:
            return f"({self.expr('str', d - 1)} {r.choice(['<', '==', '!=', '>='])} {self.expr('str', d - 1)})"
        if k < 0.9:
            os = self.seen(lambda w: isinstance(w.type, tuple) and w.type[0] == "opt" and w.known is False)
            if os:
                return f"({r.choice(os)[0]} is {r.choice(['', 'not '])}none)"
        us = self.seen(lambda w: not (isinstance(w.type, tuple) and w.type[0] in ("fn", "self")) and w.known is False)
        if us:
            n, w = r.choice(us)
            others = [m for m, v in us if v.type == w.type]
            return f"({n} {r.choice(['==', '!='])} {r.choice(others)})"
        return "true"

    def e_str(self, t, d):
        r = self.r
        if d <= 0 or r.random() < 0.3:
            return f'"{r.choice(WORDS)}"'
        k = r.random()
        if k < 0.35:
            return f"({self.expr('str', d - 1)} + {self.expr('str', d - 1)})"
        u = self.r.choice(["int", "bool", lst("int")])
        if k < 0.75:
            return f"str({self.expr(u, d - 1)})"
        names = self.seen(lambda w: not (isinstance(w.type, tuple) and w.type[0] in ("fn", "self")))
        if names:
            return 'f"' + r.choice(["", "<", "v="]) + "{" + r.choice(names)[0] + '}"'
        return '"s"'

    def e_list(self, t, d):
        r = self.r
        if d > 0 and r.random() < 0.15:
            xs = self.seen(lambda w: w.type == t)
            if xs:
                return f"({r.choice(xs)[0]} + {r.choice(xs)[0]})"
        n = r.choice([1, 2, 3, 3])
        return "[" + ", ".join(self.expr(t[1], min(d - 1, 1)) for _ in range(n)) + "]"

    def e_opt(self, t, d):
        if self.r.random() < 0.35:
            return "none"
        return self.expr(t[1], d - 1)

    def e_class(self, t, d):
        return f"{t}({', '.join(self.expr(u, d - 1) for _, u in self.classes[t])})"

    def e_enum(self, t, d):
        c, ts = self.r.choice(self.enums[t])
        return c + (f"({', '.join(self.expr(u, d - 1) for u in ts)})" if ts else "")

    def e_fn(self, t, d):
        """A function written as a value: one line, or the name of one."""
        ps = [self.fresh() for _ in t[1]]
        while len(set(ps)) < len(ps):
            ps = [f"p{i}" for i in range(len(ps))]
        self.scopes.append({p: Name(u) for p, u in zip(ps, t[1])})
        loop, self.loop = self.loop, 0
        body = self.expr(t[2], 1)
        self.loop = loop
        self.scopes.pop()
        heads = ", ".join(f"{p}: {show(u)}" for p, u in zip(ps, t[1]))
        return f"function({heads}) -> {show(t[2])} {{ return {body} }}"

    def match_value(self, t, d):
        return self.expr(t, 0)

    # --- patterns

    def cases(self, t):
        """Patterns that together take every value of `t`, each with its
        names, and perhaps a test."""
        r = self.r
        found = []
        if t in self.enums:
            for c, ts in self.enums[t]:
                for whole in ([False, True] if ts and r.random() < 0.5 else [True]):
                    names, parts = {}, []
                    for u in ts:
                        if not whole and u == "int" and r.random() < 0.5:
                            parts.append(str(r.randrange(4)))
                        elif r.random() < 0.3:
                            parts.append("_")
                        else:
                            n = self.pick(names)
                            names[n] = Name(u)
                            parts.append(n)
                    found.append((c + (f"({', '.join(parts)})" if ts else ""), names, not whole))
            if r.random() < 0.3:
                found = found[: r.randrange(len(found))] + [("_", {}, False)]
        elif t == "int":
            for _ in range(r.randrange(1, 4)):
                a = r.randrange(6)
                found.append(r.choice([(str(a), {}, False), (f"{a} to {a + r.randrange(1, 5)}", {}, False),
                                       (f"{a}, {a + 1}, {a + 7}", {}, False)]))
            n = self.pick()
            found.append((n, {n: Name("int")}, False) if r.random() < 0.6 else ("_", {}, False))
        elif t == "bool":
            found = [("true", {}, False), ("false", {}, False)]
        elif isinstance(t, tuple) and t[0] == "opt":
            n = self.pick()
            found = [("none", {}, False), (n, {n: Name(t[1])}, False)]
        else:
            n = self.pick()
            found = [(n, {n: Name(t)}, False)]
        return found

    # --- statements

    def block(self, n, names=None, loop=None):
        self.scopes.append(dict(names or {}))
        self.indent += 1
        for _ in range(max(1, n)):
            self.stmt(n - 1)
        self.tell()
        self.indent -= 1
        self.scopes.pop()

    def tell(self):
        """Prints what the block's own functions answer and some of the
        names seen from it, so that a wrong variable shows."""
        r = self.r
        self.calls = 0
        for name, w in list(self.scopes[-1].items()):
            if isinstance(w.type, tuple) and w.type[0] == "fn" and r.random() < 0.7:
                self.out(f"print({name}({self.given(w, 1)}))")
        names = self.seen(lambda w: not (isinstance(w.type, tuple) and w.type[0] in ("fn", "self")))
        if names and r.random() < 0.6:
            self.out(f"print({', '.join(n for n, _ in r.sample(names, min(len(names), 3)))})")

    def forget(self):
        """What is known of a `var` is not sure any more, where a part
        runs again or only in part."""
        for scope in self.scopes:
            for w in scope.values():
                if w.var and isinstance(w.type, tuple) and w.type[0] == "opt":
                    w.known = None

    def keep(self):
        return [{n: w.known for n, w in s.items()} for s in self.scopes]

    def back(self, kept):
        for s, k in zip(self.scopes, kept):
            for n, was in k.items():
                s[n].known = was

    def stmt(self, n):
        r = self.r
        self.calls = 0
        kinds = [("decl", 5), ("assign", 4), ("print", 5), ("append", 2), ("setitem", 2), ("setfield", 2)]
        if n > 0:
            kinds += [("if", 3), ("narrow", 3), ("forrange", 2), ("forin", 2), ("while", 1), ("match", 3),
                      ("try", 2), ("func", 3)]
        if self.loop:
            kinds += [("leave", 1)]
        if self.ret is not None:
            kinds += [("return", 1)]
        for _ in range(20):
            k = r.choices([k for k, _ in kinds], [w for _, w in kinds])[0]
            if getattr(self, "s_" + k)(n) is not False:
                return
        self.out('print("-")')

    def s_decl(self, n):
        t = self.type(2) if self.r.random() < 0.85 else ("fn", ("int",), "int")
        name = self.fresh()
        around = self.lookup(name)
        if around and self.r.random() < 0.6 and around.type[0] not in ("fn", "self"):
            t = around.type
        var = self.r.random() < 0.55 and not (isinstance(t, tuple) and t[0] == "fn")
        value = self.expr(t, 2)
        needs = isinstance(t, tuple) and (t[0] == "opt" or value == "[]")
        written = f": {show(t)}" if needs or self.bare or self.r.random() < 0.3 else ""
        if isinstance(t, tuple) and not needs and t[0] == "list":
            written = f": {show(t)}"
        self.out(f"{'var' if var else 'let'} {name}{written} = {value}")
        self.scopes[-1][name] = Name(t, var)

    def s_assign(self, n):
        names = self.seen(lambda w: w.var)
        if not names:
            return False
        name, w = self.r.choice(names)
        if w.type == "int" and self.r.random() < 0.5:
            if self.safe:
                self.out(f"{name} = {name} % 1000 + {self.expr('int', 1)} % 100")
            else:
                self.out(f"{name} {self.r.choice(['+=', '-=', '*=', '^=', '|='])} {self.expr('int', 2)}")
        elif w.type == "str" and self.r.random() < 0.5:
            self.out(f"{name} += {self.expr('str', 1)}")
        else:
            value = self.expr(w.type, 2)
            self.out(f"{name} = {value}")
            if isinstance(w.type, tuple) and w.type[0] == "opt":
                w.known = False if value == "none" else True if value.isdigit() else None

    def s_print(self, n):
        names = self.seen(lambda w: not (isinstance(w.type, tuple) and w.type[0] in ("fn", "self")))
        parts = [self.r.choice(names)[0] if names and self.r.random() < 0.6 else self.expr(self.base(), 2)
                 for _ in range(self.r.randrange(1, 4))]
        self.out(f"print({', '.join(parts)})")

    def s_append(self, n):
        xs = self.seen(lambda w: isinstance(w.type, tuple) and w.type[0] == "list")
        if not xs:
            return False
        name, w = self.r.choice(xs)
        if self.r.random() < 0.2 and not self.safe:
            self.out(f"{name}.pop()")
        else:
            self.out(f"{name}.append({self.expr(w.type[1], 1)})")

    def s_setitem(self, n):
        xs = self.seen(lambda w: isinstance(w.type, tuple) and w.type[0] == "list")
        if not xs:
            return False
        name, w = self.r.choice(xs)
        if w.type[1] == "int" and self.r.random() < 0.4 and not self.safe:
            self.out(f"{name}[{self.r.randrange(3)}] += {self.expr('int', 1)}")
        else:
            self.out(f"{name}[{self.index(name, 1)}] = {self.expr(w.type[1], 1)}")

    def s_setfield(self, n):
        os = self.seen(lambda w: w.type in self.classes)
        if not os:
            return False
        name, w = self.r.choice(os)
        f, t = self.r.choice(self.classes[w.type])
        self.out(f"{name}.{f} = {self.expr(t, 1)}")

    def s_if(self, n):
        self.out(f"if {self.expr('bool', 2)} {{")
        kept = self.keep()
        self.block(n)
        if self.r.random() < 0.5:
            self.back(kept)
            self.out("} else {")
            self.block(n)
        self.out("}")
        self.back(kept)
        self.forget()

    def s_narrow(self, n):
        os = self.seen(lambda w: isinstance(w.type, tuple) and w.type[0] == "opt" and w.known is False)
        if not os:
            return False
        name, w = self.r.choice(os)
        kept = self.keep()
        extra = f" and {self.expr('bool', 1)}" if self.r.random() < 0.2 else ""
        self.out(f"if {name} is not none{extra} {{")
        w.known = True
        # Zeno 0.93.0 takes the tested name for one the block declares.
        self.tested[len(self.scopes) + 1] = name
        self.block(n)
        del self.tested[len(self.scopes) + 1]
        self.out("}")
        self.back(kept)
        self.forget()

    def in_loop(self, n, names=None):
        self.forget()
        self.loop += 1
        self.block(n, names)
        self.loop -= 1
        self.forget()

    def s_forrange(self, n):
        r = self.r
        name = r.choice(NAMES)
        args = r.choice([str(r.randrange(4)), f"{r.randrange(3)}, {r.randrange(5)}",
                         f"{r.randrange(6)}, {r.randrange(6)}, {r.choice([-2, -1, 2, 3])}", f"{self.expr('int', 0)} % 4"])
        self.out(f"for {name} in range({args}) {{")
        self.in_loop(n, {name: Name("int")})
        self.out("}")

    def s_forin(self, n):
        xs = self.seen(lambda w: isinstance(w.type, tuple) and w.type[0] == "list")
        if not xs:
            return False
        xs, w = self.r.choice(xs)
        name = self.r.choice(NAMES)
        self.out(f"for {name} in {xs} {{")
        self.in_loop(n, {name: Name(w.type[1])})
        self.out("}")

    def s_while(self, n):
        self.count += 1
        i = f"i{self.count}"
        self.out(f"var {i} = 0")
        self.scopes[-1][i] = Name("int")
        self.out(f"while {i} < {self.r.randrange(1, 4)} {{")
        self.indent += 1
        self.out(f"{i} += 1")
        self.indent -= 1
        self.in_loop(n)
        self.out("}")

    def s_match(self, n):
        r = self.r
        t = r.choice(list(self.enums) + ["int", "bool", opt("int"), opt("str")])
        value = self.expr(t, 1)
        if value.startswith("(if") or value == "none" or value[0].isdigit():
            names = self.seen(lambda w: w.type == t and w.known is False)
            if not names:
                return False
            value = r.choice(names)[0]
        if isinstance(t, tuple):
            w = self.lookup(value)
            if w is None or w.known is not False or w.type != t:
                return False
        self.out(f"match {value} {{")
        self.indent += 1
        kept = self.keep()
        self.cased += 1
        for text, names, part in self.cases(t):
            self.back(kept)
            if r.random() < 0.25 and text != "none":
                self.scopes.append(dict(names))
                test = self.expr("bool", 1)
                self.out(f"case {text} if {test if test != 'true' else 'not false'} {{")
                self.scopes.pop()
                self.block(1, names)
                self.out("}")
                names = dict(names)
            self.out(f"case {text} {{")
            self.block(n, names)
            self.out("}")
        self.cased -= 1
        self.back(kept)
        self.forget()
        self.indent -= 1
        self.out("}")

    def s_try(self, n):
        if self.bare:
            return False
        kinds = ["IndexError", "ZeroDivisionError", "OverflowError", "ValueError", "KeyError"]
        self.out("try {")
        self.forget()
        kept = self.keep()
        self.block(n)
        if self.r.random() < 0.4 and not self.safe:
            self.indent += 1
            self.out(f'raise {self.r.choice(kinds)}("r{self.r.randrange(9)}")')
            self.indent -= 1
        self.cased += 1
        for k in self.r.sample(kinds, self.r.randrange(3)):
            self.back(kept)
            self.out(f"}} except {k} {{")
            self.block(n)
        self.back(kept)
        self.count += 1
        e = f"e{self.count}"
        self.out(f"}} except Error as {e} {{")
        self.indent += 1
        self.out(f'print("E", {e}.kind, {e}.message)')
        self.indent -= 1
        self.block(n)
        self.cased -= 1
        self.back(kept)
        self.forget()
        self.out("}")

    def s_leave(self, n):
        self.out(f"if {self.expr('bool', 1)} {{")
        self.out(f"    {self.r.choice(['break', 'continue'])}")
        self.out("}")

    def s_return(self, n):
        self.out(f"if {self.expr('bool', 1)} {{")
        self.out(f"    return {self.expr(self.ret, 1)}")
        self.out("}")

    def s_func(self, n):
        if self.depth >= 2 or self.past and (self.cased or not self.unique):
            return False
        self.function(n)

    depth = 0

    def function(self, n):
        r = self.r
        self.count += 1
        name = r.choice(["f", "g", "h"]) if r.random() < 0.5 else f"f{self.count}"
        if name in self.scopes[-1] or self.unique:
            name = f"f{self.count}"
        ps = []
        for _ in range(r.randrange(3)):
            ps.append(self.pick(ps))
        ts = [self.type(1) for _ in ps]
        ret = self.type(1)
        self.out(f"function {name}({', '.join(f'{p}: {show(t)}' for p, t in zip(ps, ts))}) -> {show(ret)} {{")
        self.scopes[-1][name] = Name(("self",))
        old = self.ret, self.loop
        self.ret, self.loop = ret, 0
        self.depth += 1
        kept = self.keep()
        self.unknow()
        self.scopes.append({p: Name(t) for p, t in zip(ps, ts)})
        self.indent += 1
        for _ in range(max(1, n)):
            self.stmt(n - 1)
        self.tell()
        self.out(f"return {self.expr(ret, 2)}")
        self.indent -= 1
        self.scopes.pop()
        self.back(kept)
        self.depth -= 1
        self.ret, self.loop = old
        self.out("}")
        self.scopes[-1][name] = Name(("fn", tuple(ts), ret))
        return name

    def unknow(self):
        for scope in self.scopes:
            for w in scope.values():
                w.known = False

    # --- the program

    def write(self):
        r = self.r
        for i in range(0 if self.bare else r.randrange(3)):
            name = ["Box", "Node"][i]
            fs = [(f, r.choice(["int", "str", opt("int"), lst("int")]))
                  for f in r.sample(["p", "q", "s"], r.randrange(1, 4))]
            self.classes[name] = fs
            self.out(f"class {name} {{")
            for f, t in fs:
                self.out(f"    {f}: {show(t)}")
            self.out("}")
        for i in range(r.randrange(1, 3)):
            name = ["Move", "State"][i]
            cs = [(f"{'MS'[i]}{j}", [r.choice(["int", "int", "str", "bool"]) for _ in range(r.randrange(3))])
                  for j in range(r.randrange(2, 4))]
            self.enums[name] = cs
            self.out(f"enum {name} {{")
            for c, ts in cs:
                self.out(f"    {c}" + (f"({', '.join(f'{f}: {t}' for f, t in zip('uvw', ts))})" if ts else ""))
            self.out("}")
        for _ in range(r.randrange(2, 5)):
            self.s_decl(0)
        for _ in range(r.randrange(2, 5)):
            self.function(int(3 * self.size))
        for _ in range(int(r.randrange(4, 8) * self.size)):
            self.out("if true {" if self.bare else "try {")
            self.unknow()
            self.block(3)
            if self.bare:
                self.out("}")
                continue
            self.count += 1
            self.out(f"}} except Error as e{self.count} {{")
            self.out(f'    print("top", e{self.count}.kind, e{self.count}.message)')
            self.out("}")
        for name, w in self.seen(lambda w: not (isinstance(w.type, tuple) and w.type[0] in ("fn", "self"))):
            self.out(f"print({name})")
        return "\n".join(self.lines) + "\n"


if __name__ == "__main__":
    print(Program(int(sys.argv[1]), safe="--safe" in sys.argv, past="--past" in sys.argv,
                  bare="--bare" in sys.argv).write(), end="")
