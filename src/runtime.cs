// The Zeno runtime for C#.
//
// A program built with `zeno build --target cs` is one `.cs` file: the
// program, as top-level statements, then this runtime, the class `Z`. It
// holds what every Zeno value is, and what each operator and built-in does
// with it: what ops.rs and builtins.rs do for `zeno run`, step for step
// and message for message, so that the program prints what `zeno run`
// prints. runtime.java is the same for Java, and the two are close.
//
// How a Zeno value is held (every one is an object):
//
//   int        long, with every step checked for overflow
//   float      double
//   str        string; an index counts characters, not UTF-16 units
//   bool       bool
//   none       null
//   list       Z.ZList
//   dict       Z.ZDict, which keeps the order the keys were put in
//   quantity   Z.Quantity: a number and its unit
//   function   Z.Func
//   object     Z.Instance of a Z.ZClass
//   enum case  Z.Case of a Z.ZEnum
//   error      Z.ZError

static class Z
{
    const int LINES_A_FILE = 1000000;

    // ------------------------------------------------------------ Values

    public sealed class ZList
    {
        public System.Collections.Generic.List<object> items;
        public ZList(System.Collections.Generic.List<object> items) { this.items = items; }
    }

    // A dict: its keys in the order they were put in, and their values.
    public sealed class ZDict
    {
        public System.Collections.Generic.List<object> keys = new();
        public System.Collections.Generic.Dictionary<object, object> map = new();

        public void Set(object k, object v)
        {
            if (!map.ContainsKey(k)) keys.Add(k);
            map[k] = v;
        }

        public void Remove(object k)
        {
            map.Remove(k);
            keys.RemoveAt(keys.FindIndex(key => key.Equals(k)));
        }
    }

    public sealed class Quantity
    {
        public readonly double v;
        public readonly string unit;
        public Quantity(double v, string unit) { this.v = v; this.unit = unit; }
    }

    public delegate object Body(object[] args);

    public delegate object BuiltinBody(object[] args, int line);

    public sealed class Func
    {
        public readonly string name;
        public readonly string[] parameters;
        public readonly bool[] defaults;
        public readonly Body body;
        // A function that comes with Zeno: its full name, and its body.
        public readonly string builtin;
        public readonly BuiltinBody bbody;

        public Func(string name, string[] parameters, bool[] defaults, Body body, string builtin, BuiltinBody bbody)
        {
            this.name = name; this.parameters = parameters; this.defaults = defaults; this.body = body;
            this.builtin = builtin; this.bbody = bbody;
        }
    }

    public sealed class ZClass
    {
        public readonly string name;
        public readonly string[] fields;
        public readonly object[] defaults;
        public readonly System.Collections.Generic.Dictionary<string, Func> methods;

        public ZClass(string name, string[] fields, object[] defaults, System.Collections.Generic.Dictionary<string, Func> methods)
        {
            this.name = name; this.fields = fields; this.defaults = defaults; this.methods = methods;
        }
    }

    // The objects being shown, compared or written as JSON, from the first
    // one in (audit STDLIB-14).
    static readonly System.Collections.Generic.List<Instance> SHOWING = new();
    static readonly System.Collections.Generic.List<(Instance, Instance)> COMPARING = new();
    static readonly System.Collections.Generic.List<Instance> WRITING = new();

    public sealed class Instance
    {
        public readonly ZClass cls;
        public readonly object[] fields;
        public Instance(ZClass cls, object[] fields) { this.cls = cls; this.fields = fields; }
    }

    public sealed class ZEnum
    {
        public readonly string name;
        public readonly string[] cases;
        public readonly string[][] fields;
        public ZEnum(string name, string[] cases, string[][] fields) { this.name = name; this.cases = cases; this.fields = fields; }
    }

    public sealed class Case
    {
        public readonly ZEnum def;
        public readonly int index;
        public readonly object[] fields;
        public Case(ZEnum def, int index, object[] fields) { this.def = def; this.index = index; this.fields = fields; }
    }

    public sealed class Constructor
    {
        public readonly ZEnum def;
        public readonly int index;
        public Constructor(ZEnum def, int index) { this.def = def; this.index = index; }
    }

    public sealed class ErrorType
    {
        public readonly string kind;
        public ErrorType(string kind) { this.kind = kind; }
    }

    public sealed class ZError
    {
        public readonly string kind, message;
        public readonly object obj;
        public ZError(string kind, string message, object obj) { this.kind = kind; this.message = message; this.obj = obj; }
    }

    public sealed class Module
    {
        public readonly string name;
        public Module(string name) { this.name = name; }
    }

    // A method of a str, a list or a dict, read but not yet called.
    public sealed class Method
    {
        public readonly object receiver;
        public readonly string name;
        public Method(object receiver, string name) { this.receiver = receiver; this.name = name; }
    }

    // A method of a class, read from an object.
    public sealed class Bound
    {
        public readonly object obj;
        public readonly Func fn;
        public Bound(object obj, Func fn) { this.obj = obj; this.fn = fn; }
    }

    // Several values from one function, as `return a, b` gives them, until
    // `let a, b = ...` takes them apart (decision 57).
    public sealed class Several
    {
        public readonly object[] values;
        public Several(object[] values) { this.values = values; }
    }

    // What a call gives a parameter it leaves out.
    public static readonly object MISSING = new object();

    // An error the program may catch, on its way to a `try`.
    public sealed class Raise : System.Exception
    {
        public readonly ZError value;
        public readonly int line;
        public Raise(ZError value, int line) { this.value = value; this.line = line; }
    }

    // A mistake in the program, which nothing catches.
    public sealed class Fatal : System.Exception
    {
        public readonly string text;
        public readonly int line;
        public Fatal(string text, int line) { this.text = text; this.line = line; }
    }

    public static System.Exception fatal(string message, int line) => throw new Fatal(message, line);

    static System.Exception raiseError(string kind, string message, int line) => throw new Raise(new ZError(kind, message, null), line);

    static System.Exception overflow(int line) => raiseError("OverflowError", "the result is too big for an int", line);

    static System.Exception byZero(int line) => raiseError("ZeroDivisionError", "division by zero", line);

    static bool isNumber(object v) => v is long || v is double || v is float || v is ulong;

    static double number(object v) => v is long l ? l : v is float f ? (double)f : v is ulong u ? (double)u : (double)v;

    // ---- u64 (decision 42): a C# `ulong`.
    const string U64_TOO_BIG = "the result is too big for a u64";

    // A u64, or an int of 0 or more, as a ulong; null for anything else.
    static ulong? unsigned(object v)
    {
        if (v is ulong u) return u;
        if (v is long l && l >= 0) return (ulong)l;
        return null;
    }

    static bool isU64(object a, object b) => a is ulong || b is ulong;

    static int u64ShiftCount(object n, int line)
    {
        if (n is ulong u)
        {
            if (u >= 64) throw raiseError("ValueError", "cannot shift by " + u.ToString(C) + ". A u64 has 64 bits, so a shift is 0 to 63", line);
            return (int)u;
        }
        long c = (long)n;
        if (c < 0 || c >= 64) throw raiseError("ValueError", "cannot shift by " + c.ToString(C) + ". A u64 has 64 bits, so a shift is 0 to 63", line);
        return (int)c;
    }

    // `a op b` where one side is a u64 (decision 42).
    static object u64Op(string op, object a, object b, int line)
    {
        if ((op == "<<" || op == ">>") && a is ulong u && (b is long || b is ulong))
        {
            int n = u64ShiftCount(b, line);
            if (op == ">>") return u >> n;
            ulong shifted = u << n;
            if (shifted >> n != u) throw raiseError("OverflowError", U64_TOO_BIG, line);
            return shifted;
        }
        // A shift of an int by a u64 is no u64 sum: it stops, as in `zeno run`
        // (audit targets-compiled-8).
        if (op == "<<" || op == ">>") throw fatal("`" + op + "` works on the bits of whole numbers, and these are " + typeName(a) + " and " + typeName(b), line);
        ulong? ux = unsigned(a), uy = unsigned(b);
        if (ux == null || uy == null)
        {
            throw fatal("`" + op + "` between " + typeName(a) + " and " + typeName(b) + " would have to choose between a u64 and something else. Write `u64( )` or `int( )` around one of them", line);
        }
        ulong x = ux.Value, y = uy.Value;
        switch (op)
        {
            case "+":
                {
                    ulong r = unchecked(x + y);
                    if (r < x) throw raiseError("OverflowError", U64_TOO_BIG, line);
                    return r;
                }
            case "-":
                if (x < y) throw raiseError("OverflowError", "the result is below 0, and a u64 never is", line);
                return x - y;
            case "*":
                {
                    ulong high = System.Math.BigMul(x, y, out ulong low);
                    if (high != 0) throw raiseError("OverflowError", U64_TOO_BIG, line);
                    return low;
                }
            case "/":
                if (y == 0) throw byZero(line);
                return (double)x / (double)y;
            case "//":
                if (y == 0) throw byZero(line);
                return x / y;
            case "%":
                if (y == 0) throw byZero(line);
                return x % y;
            case "**":
                {
                    if (y == 0) return (ulong)1;
                    if (x < 2) return x;
                    ulong r = 1;
                    for (ulong i = 0; i < y; i++)
                    {
                        ulong high = System.Math.BigMul(r, x, out ulong low);
                        if (high != 0) throw raiseError("OverflowError", U64_TOO_BIG, line);
                        r = low;
                    }
                    return r;
                }
            case "&": return x & y;
            case "|": return x | y;
            default: return x ^ y;
        }
    }

    // `u64.wrap(a + b)`: the answer cut to 64 bits (42.6).
    static object u64Wrapping(string op, object[] args, int line)
    {
        arity("u64.wrap", args, 2, 2, line);
        ulong? x = unsigned(args[0]), y = unsigned(args[1]);
        if (op == "<<" && x != null && (args[1] is long || args[1] is ulong)) return x.Value << u64ShiftCount(args[1], line);
        if (x == null || y == null) throw wrongType("u64.wrap", "u64s", x == null ? args[0] : args[1], line);
        return unchecked(op == "+" ? x.Value + y.Value : op == "-" ? x.Value - y.Value : x.Value * y.Value);
    }

    public static object b_u64(object[] args, int line)
    {
        arity("u64", args, 1, 1, line);
        switch (args[0])
        {
            case ulong u: return u;
            case long n:
                if (n < 0) throw raiseError("OverflowError", n.ToString(C) + " does not fit in a u64 (0 to 18446744073709551615)", line);
                return (ulong)n;
        }
        throw wrongType("u64", "a whole number", args[0], line);
    }

    // `int(text, base = 16)`, which the checker writes `int..base` (92.6):
    // the text `int(text)` takes, in base 2, 10 or 16, with `0x` (16) or
    // `0b` (2) after the sign if it is there. Built as a negative, which
    // the smallest int is too.
    public static object b_int__base(object[] args, int line)
    {
        arity("int", args, 2, 2, line);
        long b = args[1] is long given ? given : 0;
        if (b != 2 && b != 10 && b != 16) throw raiseError("ValueError", "the base of `int` is 2, 10 or 16, not " + b.ToString(C), line);
        if (b == 10) return b_int(new object[] { args[0] }, line);
        string v = (string)args[0];
        return readInt(v, b) ?? throw raiseError("ValueError", "cannot turn " + quoted(v) + " into an int in base " + b.ToString(C), line);
    }

    // The int that text holds, as `int(text)` (base 10) and `int(text, base
    // = 16)` read it, or null where they raise ValueError. Built as a
    // negative, which the smallest int is too.
    static long? readInt(string v, long b)
    {
        string s = strip(v).Replace("_", "");
        bool negative = s.StartsWith('-');
        if (negative || s.StartsWith('+')) s = s.Substring(1);
        if (b != 10 && s.Length >= 2 && s.Substring(0, 2).ToLowerInvariant() == (b == 16 ? "0x" : "0b")) s = s.Substring(2);
        if (s.Length == 0) return null;
        long n = 0;
        foreach (char c in s)
        {
            int d = c >= '0' && c <= '9' ? c - '0' : c >= 'a' && c <= 'f' ? c - 'a' + 10 : c >= 'A' && c <= 'F' ? c - 'A' + 10 : 99;
            if (d >= b || n < long.MinValue / b || n * b < long.MinValue + d) return null;
            n = n * b - d;
        }
        if (negative) return n;
        return n != long.MinValue ? -n : null;
    }

    // `int.read(text, base = 16)` and `float.read(text)`, which the checker
    // writes `int..read` and `float..read` (113): what `int( )` and
    // `float( )` give, or none where they raise ValueError, and none for a
    // base other than 2, 10 or 16.
    // Each first asks for what `zeno run` asks for (audit
    // targets-compiled-7).
    public static object b_int__read(object[] args, int line)
    {
        if (args[0] is not string text) throw wrongType("int.read", "a str", args[0], line);
        long b = args.Length > 1 ? (args[1] is long given ? given : 0) : 10;
        if (b != 2 && b != 10 && b != 16) return null;
        return readInt(text, b);
    }

    public static object b_float__read(object[] args, int line)
    {
        if (args[0] is not string given) throw wrongType("float.read", "a str", args[0], line);
        return parseFloat(strip(given));
    }

    // `u64.wrap(n)`: the 64 bits of an int read with no sign (42.6).
    // `str.from_bytes(bytes)`: the text those bytes are in UTF-8, or none
    // where `files.read` would say they are not text (84.3).
    public static object b_str__from_bytes(object[] args, int line)
    {
        arity("str.from_bytes", args, 1, 1, line);
        if (args[0] is not ZList list) throw wrongType("str.from_bytes", "a list[u8]", args[0], line);
        var data = new byte[list.items.Count];
        for (int i = 0; i < data.Length; i++)
        {
            if (list.items[i] is not long n) throw wrongType("str.from_bytes", "a list[u8]", list.items[i], line);
            if (n < 0 || n > 255) throw raiseError("ValueError", n + " is not a byte: a byte is a number from 0 to 255", line);
            data[i] = (byte)n;
        }
        string s;
        try { s = new System.Text.UTF8Encoding(false, true).GetString(data); }
        catch (System.ArgumentException) { return null; }
        return s.IndexOf('\0') >= 0 ? null : s;
    }

    // `f32.bits(x)`, `f32.from_bits(n)`, `float.bits(x)` and
    // `float.from_bits(n)` (120): a number as the bits IEEE 754 keeps it in.
    // Every NaN gives the one quiet NaN (120.3).
    public static object b_f32__bits(object[] args, int line)
    {
        if (args[0] is not float x) throw wrongType("f32.bits", "an f32", args[0], line);
        if (float.IsNaN(x)) return 0x7FC00000L;
        return (long)unchecked((uint)System.BitConverter.SingleToInt32Bits(x));
    }

    public static object b_f32__from_bits(object[] args, int line)
    {
        if (args[0] is not long n) throw wrongType("f32.from_bits", "a u32", args[0], line);
        return System.BitConverter.Int32BitsToSingle(unchecked((int)n));
    }

    public static object b_float__bits(object[] args, int line)
    {
        if (args[0] is not double x) throw wrongType("float.bits", "a float", args[0], line);
        if (double.IsNaN(x)) return 0x7FF8000000000000UL;
        return unchecked((ulong)System.BitConverter.DoubleToInt64Bits(x));
    }

    public static object b_float__from_bits(object[] args, int line)
    {
        if (args[0] is not ulong && args[0] is not long) throw wrongType("float.from_bits", "a u64", args[0], line);
        long n = args[0] is ulong u ? unchecked((long)u) : (long)args[0];
        return System.BitConverter.Int64BitsToDouble(n);
    }

    public static object b_u64__of(object[] args, int line)
    {
        arity("u64.wrap", args, 1, 1, line);
        switch (args[0])
        {
            case ulong u: return u;
            case long n: return unchecked((ulong)n);
        }
        throw wrongType("u64.wrap", "a whole number", args[0], line);
    }

    public static object b_u64__add(object[] args, int line) => u64Wrapping("+", args, line);

    public static object b_u64__sub(object[] args, int line) => u64Wrapping("-", args, line);

    public static object b_u64__mul(object[] args, int line) => u64Wrapping("*", args, line);

    public static object b_u64__shl(object[] args, int line) => u64Wrapping("<<", args, line);

    // An f32 is a `float` (decision 41).
    static double fround(double x) => (double)(float)x;

    // An f32, or an int as a float and then the nearest f32 (41.2); null for anything else.
    static double? single(object v)
    {
        if (v is float f) return (double)f;
        if (v is long l) return fround((double)l);
        return null;
    }

    // The float with the fewest digits that reads back as this f32.
    static double f32Shown(float f)
    {
        double x = f;
        if (double.IsNaN(x) || x == 0 || double.IsInfinity(x)) return x;
        for (int digits = 1; digits <= 9; digits++)
        {
            double d = double.Parse(x.ToString("E" + (digits - 1), System.Globalization.CultureInfo.InvariantCulture), System.Globalization.CultureInfo.InvariantCulture);
            if (fround(d) == x) return d;
        }
        return x;
    }

    static bool isF32(object a, object b) => a is float || b is float;

    // True when some value is an f32 and every one is an f32 or an int.
    static bool allSingle(System.Collections.Generic.IList<object> values)
    {
        bool any = false;
        foreach (var v in values)
        {
            if (v is float) any = true;
            else if (!(v is long)) return false;
        }
        return any;
    }

    static object f32Op(string op, object a, object b, int line)
    {
        double? sx = single(a), sy = single(b);
        if (sx == null || sy == null)
        {
            if (a is double || b is double)
            {
                throw fatal("`" + op + "` between " + typeName(a) + " and " + typeName(b) + " would have to choose between 32 bits and 64. Write `f32( )` around the float to work in 32, or `float( )` around the f32 to work in 64", line);
            }
            throw mismatch(op, a, b, line);
        }
        double x = sx.Value, y = sy.Value;
        double r;
        switch (op)
        {
            case "+": r = x + y; break;
            case "-": r = x - y; break;
            case "*": r = x * y; break;
            case "/": r = (double)div(x, y, line); break;
            case "//": r = (double)floordiv(x, y, line); break;
            case "%": r = (double)mod(x, y, line); break;
            default: r = (double)pow(x, y, line); break;
        }
        return (float)r;
    }

    static string typeName(object v)
    {
        switch (v)
        {
            case long: return "an int";
            case double: return "a float";
            case float: return "an f32";
            case ulong: return "a u64";
            case string: return "a str";
            case bool: return "a bool";
            case null: return "none";
            case Quantity q: return "a quantity in " + q.unit;
            case ZList: return "a list";
            case ZDict: return "a dict";
            case Func or Method or Bound: return "a function";
            case ZClass: return "a class";
            case Instance i: return "a " + i.cls.name;
            case ZEnum: return "an enum";
            case Constructor: return "an enum case";
            case Case c: return "a " + c.def.name;
            case ErrorType: return "an error type";
            case ZError e: return "a " + e.kind;
            case Module: return "a module";
            case Several s: return s.values.Length + " values";
        }
        return "a value";
    }

    // `Point`, not `shapes.Point`; `Stack`, not `Stack[int]`.
    static string shownName(string name)
    {
        int bracket = name.IndexOf('[');
        if (bracket >= 0) name = name.Substring(0, bracket);
        int dot = name.LastIndexOf('.');
        return dot < 0 ? name : name.Substring(dot + 1);
    }

    // -------------------------------------------------------------- Text

    // A str's characters are code points; a C# string counts UTF-16 units.
    // Most text has no character outside the first 65536, and then the two
    // agree; the last str asked about is remembered.
    static string lastText = null;
    static bool lastPlain = true;

    static bool plain(string s)
    {
        if ((object)s == lastText) return lastPlain;
        bool p = true;
        foreach (char c in s) if (char.IsSurrogate(c)) { p = false; break; }
        lastText = s;
        lastPlain = p;
        return p;
    }

    static System.Collections.Generic.List<string> codePoints(string s)
    {
        var out_ = new System.Collections.Generic.List<string>(s.Length);
        for (int i = 0; i < s.Length; i++)
        {
            if (char.IsHighSurrogate(s[i]) && i + 1 < s.Length && char.IsLowSurrogate(s[i + 1])) { out_.Add(s.Substring(i, 2)); i++; }
            else out_.Add(s.Substring(i, 1));
        }
        return out_;
    }

    static int textLength(string s)
    {
        if (plain(s)) return s.Length;
        return codePoints(s).Count;
    }

    static string sub(string s, int from, int to)
    {
        if (plain(s)) return s.Substring(from, to - from);
        return string.Concat(codePoints(s).GetRange(from, to - from));
    }

    static int codePointAt(string s, int i) => char.IsHighSurrogate(s[i]) && i + 1 < s.Length ? char.ConvertToUtf32(s[i], s[i + 1]) : s[i];

    static string fromCode(long code) => char.ConvertFromUtf32((int)code);

    // ------------------------------------------------------------ Showing

    static readonly System.Globalization.CultureInfo C = System.Globalization.CultureInfo.InvariantCulture;

    // A float as Rust's `{:?}` shows it: the shortest digits that read
    // back as the same number, `.0` on a whole one, and an exponent for one
    // below 1e-4 or from 1e16 up.
    public static string showFloat(double x)
    {
        if (double.IsNaN(x)) return "NaN";
        if (double.IsPositiveInfinity(x)) return "inf";
        if (double.IsNegativeInfinity(x)) return "-inf";
        if (x == 0) return double.IsNegative(x) ? "-0.0" : "0.0";
        // The shortest digits: "R" gives them, in its own layout.
        string r = x.ToString("R", C);
        string sign = "";
        if (r[0] == '-') { sign = "-"; r = r.Substring(1); }
        int e = r.IndexOfAny(new[] { 'E', 'e' });
        string mantissa = e < 0 ? r : r.Substring(0, e);
        int exp = e < 0 ? 0 : int.Parse(r.Substring(e + 1), C);
        int point = mantissa.IndexOf('.');
        string whole = point < 0 ? mantissa : mantissa.Substring(0, point);
        string fraction = point < 0 ? "" : mantissa.Substring(point + 1);
        string digits = whole + fraction;
        exp += whole.Length - 1;
        int lead = 0;
        while (lead < digits.Length - 1 && digits[lead] == '0') { lead++; exp--; }
        digits = digits.Substring(lead);
        digits = digits.TrimEnd('0');
        if (digits.Length == 0) digits = "0";
        if (exp < -4 || exp >= 16)
        {
            return sign + digits[0] + (digits.Length > 1 ? "." + digits.Substring(1) : "") + "e" + exp;
        }
        if (exp < 0) return sign + "0." + new string('0', -exp - 1) + digits;
        if (digits.Length <= exp + 1) return sign + digits + new string('0', exp + 1 - digits.Length) + ".0";
        return sign + digits.Substring(0, exp + 1) + "." + digits.Substring(exp + 1);
    }

    // A float with a fixed number of decimals, as Rust's `{:.2}` writes it:
    // from its exact value, a half rounding to the even digit.
    static string fixedPlaces(double x, int places)
    {
        if (double.IsNaN(x)) return "NaN";
        if (double.IsInfinity(x)) return x > 0 ? "inf" : "-inf";
        bool negative = x < 0 || double.IsNegative(x);
        x = System.Math.Abs(x);
        long bits = System.BitConverter.DoubleToInt64Bits(x);
        int exponent = (int)((bits >> 52) & 0x7ff);
        var mantissa = new System.Numerics.BigInteger(bits & 0xfffffffffffffL);
        if (exponent == 0) exponent = 1; else mantissa += System.Numerics.BigInteger.One << 52;
        exponent -= 1075;
        var num = mantissa * System.Numerics.BigInteger.Pow(10, places);
        var den = System.Numerics.BigInteger.One;
        if (exponent >= 0) num <<= exponent; else den <<= -exponent;
        var whole = System.Numerics.BigInteger.DivRem(num, den, out var rest);
        var twice = rest * 2;
        if (twice > den || (twice == den && !whole.IsEven)) whole += 1;
        string digits = whole.ToString(C);
        if (places > 0)
        {
            digits = digits.PadLeft(places + 1, '0');
            digits = digits.Substring(0, digits.Length - places) + "." + digits.Substring(digits.Length - places);
        }
        return (negative ? "-" : "") + digits;
    }

    // `{x:.5e}`: one digit, the point, `places` digits, `e` or `E`, and the
    // power with its sign and at least two digits. From the exact value of
    // the float, a half rounding to the even digit, as `fixedPlaces` does.
    static string exponent(double x, int places, string letter)
    {
        if (double.IsNaN(x)) return "NaN";
        if (double.IsInfinity(x)) return x > 0 ? "inf" : "-inf";
        bool negative = x < 0 || double.IsNegative(x);
        x = System.Math.Abs(x);
        string digits = new string('0', places + 1);
        int power = 0;
        if (x != 0)
        {
            long bits = System.BitConverter.DoubleToInt64Bits(x);
            int exponent = (int)((bits >> 52) & 0x7ff);
            var num = new System.Numerics.BigInteger(bits & 0xfffffffffffffL);
            if (exponent == 0) exponent = 1; else num += System.Numerics.BigInteger.One << 52;
            exponent -= 1075;
            var den = System.Numerics.BigInteger.One;
            if (exponent >= 0) num <<= exponent; else den <<= -exponent;
            // The power of ten: 10**power <= x < 10**(power + 1).
            power = num.ToString(C).Length - den.ToString(C).Length;
            if (power >= 0 ? num < den * System.Numerics.BigInteger.Pow(10, power) : num * System.Numerics.BigInteger.Pow(10, -power) < den) power -= 1;
            // x times 10**(places - power) has places + 1 digits before its point.
            var top = num;
            var bottom = den;
            if (places - power >= 0) top *= System.Numerics.BigInteger.Pow(10, places - power); else bottom *= System.Numerics.BigInteger.Pow(10, power - places);
            var whole = System.Numerics.BigInteger.DivRem(top, bottom, out var rest);
            var twice = rest * 2;
            if (twice > bottom || (twice == bottom && !whole.IsEven)) whole += 1;
            digits = whole.ToString(C);
            if (digits.Length > places + 1)
            {
                digits = digits.Substring(0, places + 1);
                power += 1;
            }
        }
        string shown = places > 0 ? digits.Substring(0, 1) + "." + digits.Substring(1) : digits;
        int size = System.Math.Abs(power);
        return (negative ? "-" : "") + shown + letter + (power < 0 ? "-" : "+") + (size < 10 ? "0" : "") + size.ToString(C);
    }

    // How Rust's `{:?}` shows a str: in quotes, with what cannot be seen escaped.
    static string quoted(string s)
    {
        var b = new System.Text.StringBuilder("\"");
        foreach (string ch in codePoints(s))
        {
            int c = codePointAt(ch, 0);
            if (c == '"') b.Append("\\\"");
            else if (c == '\\') b.Append("\\\\");
            else if (c == '\n') b.Append("\\n");
            else if (c == '\r') b.Append("\\r");
            else if (c == '\t') b.Append("\\t");
            else if (c == 0) b.Append("\\0");
            else if (c < 0x20 || (c >= 0x7f && c < 0xa0)) b.Append("\\u{").Append(c.ToString("x", C)).Append('}');
            else b.Append(ch);
        }
        return b.Append('"').ToString();
    }

    // How `print`, `str()` and f-strings show a value.
    public static string show(object v)
    {
        switch (v)
        {
            case string s: return s;
            case long l: return l.ToString(C);
            case double d: return showFloat(d);
            case float f: return showFloat(f32Shown(f));
            case ulong u: return u.ToString(C);
            case bool b: return b ? "true" : "false";
            case null: return "none";
            case ZList l:
                {
                    var parts = new System.Collections.Generic.List<string>();
                    foreach (var item in l.items) parts.Add(repr(item));
                    return "[" + string.Join(", ", parts) + "]";
                }
            case ZDict d:
                {
                    if (d.keys.Count == 0) return "[:]";
                    var parts = new System.Collections.Generic.List<string>();
                    foreach (var k in d.keys) parts.Add(repr(k) + ": " + repr(d.map[k]));
                    return "[" + string.Join(", ", parts) + "]";
                }
            case Quantity q:
                if (!double.IsNaN(q.v) && !double.IsInfinity(q.v) && q.v == System.Math.Floor(q.v) && System.Math.Abs(q.v) < 1e15)
                {
                    return ((long)q.v).ToString(C) + " " + q.unit;
                }
                return showFloat(q.v) + " " + q.unit;
            case Instance o:
                {
                    // An object met again on the way holds itself (audit STDLIB-14).
                    foreach (var seen in SHOWING) if (ReferenceEquals(seen, o)) return shownName(o.cls.name) + "(...)";
                    SHOWING.Add(o);
                    try
                    {
                        var parts = new System.Collections.Generic.List<string>();
                        for (int i = 0; i < o.cls.fields.Length; i++) parts.Add(o.cls.fields[i] + "=" + repr(o.fields[i]));
                        return shownName(o.cls.name) + "(" + string.Join(", ", parts) + ")";
                    }
                    finally
                    {
                        SHOWING.RemoveAt(SHOWING.Count - 1);
                    }
                }
            case Case c:
                {
                    string name = shownName(c.def.cases[c.index]);
                    if (c.fields.Length == 0) return name;
                    var parts = new System.Collections.Generic.List<string>();
                    foreach (var f in c.fields) parts.Add(repr(f));
                    return name + "(" + string.Join(", ", parts) + ")";
                }
            case ZError e: return e.message;
            case Method m: return "<function " + m.name + ">";
            case Bound b: return "<function " + b.fn.name + ">";
            case ZClass c: return "<class " + c.name + ">";
            case ZEnum e: return "<enum " + e.name + ">";
            case Constructor c: return "<case " + c.def.cases[c.index] + ">";
            case ErrorType e: return "<error " + e.kind + ">";
            case Module m: return "<module " + m.name + ">";
            case Several s:
                {
                    var parts = new System.Collections.Generic.List<string>();
                    foreach (var item in s.values) parts.Add(show(item));
                    return "<" + s.values.Length + " values: " + string.Join(", ", parts) + ">";
                }
            case Func f: return f.name.Length == 0 ? "<function>" : "<function " + f.name + ">";
        }
        return "?";
    }

    static string repr(object v) => v is string s ? quoted(s) : show(v);

    // -------------------------------------------------------------- Units

    static readonly System.Collections.Generic.Dictionary<string, (string kind, double size)> UNITS = MakeUnits();

    static System.Collections.Generic.Dictionary<string, (string, double)> MakeUnits()
    {
        var u = new System.Collections.Generic.Dictionary<string, (string, double)>();
        void add(string kind, params object[] pairs)
        {
            for (int i = 0; i < pairs.Length; i += 2) u[(string)pairs[i]] = (kind, System.Convert.ToDouble(pairs[i + 1], C));
        }
        add("time", "ns", 1, "us", 1e3, "ms", 1e6, "s", 1e9, "min", 60e9, "h", 3600e9);
        add("frequency", "Hz", 1, "kHz", 1e3, "MHz", 1e6);
        add("voltage", "uV", 1, "mV", 1e3, "V", 1e6, "kV", 1e9);
        add("current", "uA", 1, "mA", 1e3, "A", 1e6);
        add("resistance", "mohm", 1e-3, "ohm", 1, "kohm", 1e3, "Mohm", 1e6);
        add("power", "mW", 1, "W", 1e3, "kW", 1e6);
        add("energy", "J", 1, "Wh", 3600, "kWh", 3600e3);
        add("charge", "uAh", 1, "mAh", 1e3, "Ah", 1e6);
        add("charge in coulombs", "C", 1);
        add("temperature in Celsius", "degC", 1);
        add("temperature in kelvin", "K", 1);
        add("length", "mm", 1, "cm", 10, "m", 1e3, "km", 1e6);
        add("mass", "mg", 1, "g", 1e3, "kg", 1e6);
        add("angle in degrees", "deg", 1);
        add("angle in radians", "rad", 1);
        add("rotation", "rpm", 1);
        return u;
    }

    // How to turn a number in one unit into another: {times, over}, or null.
    static double[] convert(string from, string to)
    {
        if (from == "deg" && to == "rad") return new[] { System.Math.PI / 180, 1 };
        if (from == "rad" && to == "deg") return new[] { 180 / System.Math.PI, 1 };
        if (from == "C" && to == "uAh") return new[] { 1.0, 0.0036 };
        if (from == "C" && to == "mAh") return new[] { 1.0, 3.6 };
        if (from == "C" && to == "Ah") return new[] { 1.0, 3600.0 };
        if (from == "uAh" && to == "C") return new[] { 0.0036, 1.0 };
        if (from == "mAh" && to == "C") return new[] { 3.6, 1.0 };
        if (from == "Ah" && to == "C") return new[] { 3600.0, 1.0 };
        if (!UNITS.TryGetValue(from, out var f) || !UNITS.TryGetValue(to, out var t) || f.kind != t.kind) return null;
        return f.size >= t.size ? new[] { f.size / t.size, 1 } : new[] { 1, t.size / f.size };
    }

    static double apply(double[] scale, double x) => x * scale[0] / scale[1];

    // The unit two quantities meet in, the finer one, or null.
    static string common(string a, string b)
    {
        if (!UNITS.TryGetValue(a, out var ua) || !UNITS.TryGetValue(b, out var ub) || ua.kind != ub.kind) return null;
        return ua.size <= ub.size ? a : b;
    }

    // What `*` and `/` make of two quantities (decision 43): the operator,
    // what each side measures ("" for a plain number), and what the answer
    // measures ("" for a plain number). The answer is in the unit of its
    // kind with no prefix.
    static readonly System.Collections.Generic.Dictionary<string, string> MADE = new System.Collections.Generic.Dictionary<string, string>
    {
        ["* voltage current"] = "power", ["* current voltage"] = "power",
        ["* current resistance"] = "voltage", ["* resistance current"] = "voltage",
        ["* power time"] = "energy", ["* time power"] = "energy",
        ["* time frequency"] = "", ["* frequency time"] = "",
        ["/ power voltage"] = "current", ["/ power current"] = "voltage",
        ["/ voltage current"] = "resistance", ["/ voltage resistance"] = "current",
        ["/ energy time"] = "power", ["/ energy power"] = "time",
        ["* current time"] = "charge", ["* time current"] = "charge",
        ["* charge voltage"] = "energy", ["* voltage charge"] = "energy",
        ["/ charge time"] = "current", ["/ charge current"] = "time",
        ["/ energy voltage"] = "charge", ["/ energy charge"] = "voltage",
        ["* charge in coulombs voltage"] = "energy", ["* voltage charge in coulombs"] = "energy",
        ["/ charge in coulombs time"] = "current", ["/ charge in coulombs current"] = "time",
        ["/ energy charge in coulombs"] = "voltage",
        ["/  time"] = "frequency", ["/  frequency"] = "time",
    };

    static readonly System.Collections.Generic.Dictionary<string, string> PLAIN = new System.Collections.Generic.Dictionary<string, string>
    {
        ["time"] = "s", ["frequency"] = "Hz", ["voltage"] = "V", ["current"] = "A", ["resistance"] = "ohm", ["power"] = "W", ["energy"] = "J", ["charge"] = "C", ["charge in coulombs"] = "C",
    };

    // `a op b` for two quantities, or a number over a quantity.
    static object made(string op, object a, Quantity b, int line)
    {
        Quantity qa = a as Quantity;
        string left = qa != null ? UNITS[qa.unit].kind : "";
        string right = UNITS[b.unit].kind;
        if (!MADE.TryGetValue(op + " " + left + " " + right, out string kind) || (qa == null && !isNumber(a))) throw mismatch(op, a, b, line);
        double x = qa != null ? apply(convert(qa.unit, PLAIN[left]), qa.v) : number(a);
        if (op == "/" && b.v == 0) throw byZero(line);
        double y = apply(convert(b.unit, PLAIN[right]), b.v);
        double r = op == "*" ? x * y : x / y;
        if (kind == "") return r;
        return new Quantity(r, PLAIN[kind]);
    }

    public static object unit(object v, string name, int line)
    {
        if (!UNITS.ContainsKey(name))
        {
            throw fatal("`" + name + "` is not a unit Zeno knows. Some that it does: s, ms, us, Hz, V, mV, A, mA, W, degC", line);
        }
        if (!isNumber(v)) throw fatal("a unit can only follow a number", line);
        return new Quantity(number(v), name);
    }

    // ------------------------------------------------------------ Equality

    static bool equal(object a, object b)
    {
        if (a is long x && b is long y) return x == y;
        if (isU64(a, b))
        {
            ulong? ux = unsigned(a), uy = unsigned(b);
            return ux != null && uy != null && ux.Value == uy.Value;
        }
        if (isF32(a, b))
        {
            double? fx = single(a), fy = single(b);
            if (fx != null && fy != null) return fx.Value == fy.Value;
            return isNumber(a) && isNumber(b) && number(a) == number(b);
        }
        if (isNumber(a) && isNumber(b)) return number(a) == number(b);
        if (a is string s && b is string t) return s == t;
        if (a is bool p && b is bool q) return p == q;
        if (a == null || b == null) return a == b;
        if (a is Quantity qa && b is Quantity qb)
        {
            string u = common(qa.unit, qb.unit);
            return u != null && apply(convert(qa.unit, u), qa.v) == apply(convert(qb.unit, u), qb.v);
        }
        if (a is ZList la && b is ZList lb)
        {
            if (la.items.Count != lb.items.Count) return false;
            for (int i = 0; i < la.items.Count; i++) if (!equal(la.items[i], lb.items[i])) return false;
            return true;
        }
        if (a is ZDict da && b is ZDict db)
        {
            if (da.keys.Count != db.keys.Count) return false;
            foreach (var k in da.keys)
            {
                if (!db.map.TryGetValue(k, out var other) || !equal(da.map[k], other)) return false;
            }
            return true;
        }
        if (a is Instance ia && b is Instance ib)
        {
            if (ia.cls != ib.cls) return false;
            // A pair met again on the way is equal (audit STDLIB-14).
            foreach (var pair in COMPARING) if (ReferenceEquals(pair.Item1, ia) && ReferenceEquals(pair.Item2, ib)) return true;
            COMPARING.Add((ia, ib));
            try
            {
                for (int i = 0; i < ia.fields.Length; i++) if (!equal(ia.fields[i], ib.fields[i])) return false;
                return true;
            }
            finally
            {
                COMPARING.RemoveAt(COMPARING.Count - 1);
            }
        }
        if (a is Case ca && b is Case cb)
        {
            if (ca.def != cb.def || ca.index != cb.index || ca.fields.Length != cb.fields.Length) return false;
            for (int i = 0; i < ca.fields.Length; i++) if (!equal(ca.fields[i], cb.fields[i])) return false;
            return true;
        }
        if (a is ZError ea && b is ZError eb) return ea.kind == eb.kind && ea.message == eb.message;
        if (a is Constructor ka && b is Constructor kb) return ka.def == kb.def && ka.index == kb.index;
        return ReferenceEquals(a, b);
    }

    public static bool eq(object a, object b) => equal(a, b);

    public static bool ne(object a, object b) => !equal(a, b);

    // ----------------------------------------------------------- Operators

    static System.Exception mismatch(string op, object a, object b, int line) =>
        fatal("`" + op + "` does not work between " + typeName(a) + " and " + typeName(b), line);

    static long addInt(long a, long b, int line)
    {
        long r = unchecked(a + b);
        if (((a ^ r) & (b ^ r)) < 0) throw overflow(line);
        return r;
    }

    static long mulInt(long a, long b, int line)
    {
        long hi = System.Math.BigMul(a, b, out long lo);
        if ((hi != 0 || lo < 0) && (hi != -1 || lo >= 0)) throw overflow(line);
        return lo;
    }

    public static object add(object a, object b, int line)
    {
        if (isU64(a, b)) return u64Op("+", a, b, line);
        if (isF32(a, b)) return f32Op("+", a, b, line);
        if (a is long x && b is long y) return addInt(x, y, line);
        if (a is string s && b is string t) return s + t;
        if (a is ZList la && b is ZList lb)
        {
            var items = new System.Collections.Generic.List<object>(la.items.Count + lb.items.Count);
            items.AddRange(la.items);
            items.AddRange(lb.items);
            return new ZList(items);
        }
        if (a is Quantity qa && b is Quantity qb)
        {
            string u = common(qa.unit, qb.unit);
            if (u == null) throw mismatch("+", a, b, line);
            return new Quantity(apply(convert(qa.unit, u), qa.v) + apply(convert(qb.unit, u), qb.v), u);
        }
        if (!isNumber(a) || !isNumber(b)) throw mismatch("+", a, b, line);
        return number(a) + number(b);
    }

    public static object sub(object a, object b, int line)
    {
        if (isU64(a, b)) return u64Op("-", a, b, line);
        if (isF32(a, b)) return f32Op("-", a, b, line);
        if (a is long x && b is long y)
        {
            long r = unchecked(x - y);
            if (((x ^ y) & (x ^ r)) < 0) throw overflow(line);
            return r;
        }
        if (a is Quantity qa && b is Quantity qb)
        {
            string u = common(qa.unit, qb.unit);
            if (u == null) throw mismatch("-", a, b, line);
            return new Quantity(apply(convert(qa.unit, u), qa.v) - apply(convert(qb.unit, u), qb.v), u);
        }
        if (!isNumber(a) || !isNumber(b)) throw mismatch("-", a, b, line);
        return number(a) - number(b);
    }

    public static object mul(object a, object b, int line)
    {
        if (isU64(a, b)) return u64Op("*", a, b, line);
        if (isF32(a, b)) return f32Op("*", a, b, line);
        if (a is ZList list && b is long times)
        {
            if (times < 0) throw raiseError("ValueError", "`*` repeats a list 0 or more times, and this is " + times, line);
            var items = new System.Collections.Generic.List<object>();
            for (long t = 0; t < times; t++) items.AddRange(list.items);
            return new ZList(items);
        }
        if (a is long x && b is long y) return mulInt(x, y, line);
        if (a is Quantity && b is Quantity both) return made("*", a, both, line);
        if (a is Quantity || b is Quantity)
        {
            Quantity q = a as Quantity ?? (Quantity)b;
            object other = a is Quantity ? b : a;
            if (!isNumber(other)) throw mismatch("*", a, b, line);
            return new Quantity(q.v * number(other), q.unit);
        }
        if (!isNumber(a) || !isNumber(b)) throw mismatch("*", a, b, line);
        return number(a) * number(b);
    }

    public static object div(object a, object b, int line)
    {
        if (isU64(a, b)) return u64Op("/", a, b, line);
        if (isF32(a, b)) return f32Op("/", a, b, line);
        if (a is Quantity q)
        {
            if (b is Quantity bq && bq.v == 0) throw byZero(line);
            if (b is double bd && bd == 0) throw byZero(line);
            if (b is long bl && bl == 0) throw byZero(line);
            if (b is Quantity y)
            {
                string u = common(q.unit, y.unit);
                if (u == null) return made("/", a, y, line);
                return apply(convert(q.unit, u), q.v) / apply(convert(y.unit, u), y.v);
            }
            if (!isNumber(b)) throw mismatch("/", a, b, line);
            return new Quantity(q.v / number(b), q.unit);
        }
        if (b is Quantity over) return made("/", a, over, line);
        if (!isNumber(a) || !isNumber(b)) throw mismatch("/", a, b, line);
        if (number(b) == 0) throw byZero(line);
        return number(a) / number(b);
    }

    public static object floordiv(object a, object b, int line)
    {
        if (isU64(a, b)) return u64Op("//", a, b, line);
        if (isF32(a, b)) return f32Op("//", a, b, line);
        if (a is long x && b is long y)
        {
            if (y == 0) throw byZero(line);
            if (x == long.MinValue && y == -1) throw overflow(line);
            long q = x / y;
            if (x % y != 0 && (x < 0) != (y < 0)) q--;
            return q;
        }
        if (!isNumber(a) || !isNumber(b)) throw mismatch("//", a, b, line);
        if (number(b) == 0) throw byZero(line);
        return System.Math.Floor(number(a) / number(b));
    }

    public static object mod(object a, object b, int line)
    {
        if (isU64(a, b)) return u64Op("%", a, b, line);
        if (isF32(a, b)) return f32Op("%", a, b, line);
        if (a is long x && b is long y)
        {
            if (y == 0) throw byZero(line);
            if (y == -1) return 0L;
            long r = x % y;
            if (r != 0 && (r < 0) != (y < 0)) r += y;
            return r;
        }
        if (!isNumber(a) || !isNumber(b)) throw mismatch("%", a, b, line);
        double fx = number(a), fy = number(b);
        if (fy == 0) throw byZero(line);
        double fq = fx / fy;
        // Past 2**49 the quotient has no fraction left, so there, and for an
        // endless right side, C#'s exact `%` is used (audit ENGINES-9).
        if (double.IsInfinity(fy) || System.Math.Abs(fq) >= 562949953421312.0)
        {
            double r = fx % fy;
            if (r != 0 && (r < 0) != (fy < 0)) r += fy;
            return r;
        }
        if (double.IsNaN(fq) || double.IsInfinity(fq)) return fx - fy * fq;
        return fx - fy * System.Math.Floor(fq);
    }

    public static object pow(object a, object b, int line)
    {
        if (isU64(a, b)) return u64Op("**", a, b, line);
        if (isF32(a, b)) return f32Op("**", a, b, line);
        if (a is long x && b is long n)
        {
            if (n < 0) throw raiseError("ValueError", "a whole number cannot be raised to a negative power. Use a float, as in `2.0 ** -1`", line);
            if (x == 0 || x == 1) return n == 0 ? 1L : x;
            if (x == -1) return n % 2 == 0 ? 1L : -1L;
            if (n >= 64) throw overflow(line);
            long r = 1;
            for (long i = 0; i < n; i++) r = mulInt(r, x, line);
            return r;
        }
        if (!isNumber(a) || !isNumber(b)) throw mismatch("**", a, b, line);
        double fx = number(a), fy = number(b);
        if (fx == 1 || fy == 0) return 1.0;
        return System.Math.Pow(fx, fy);
    }

    static System.Exception bitsMismatch(string op, object a, object b, int line)
    {
        string hint = "";
        if (a is bool && b is bool)
        {
            if (op == "&") hint = ". For two bools Zeno spells this `and`";
            if (op == "|") hint = ". For two bools Zeno spells this `or`";
        }
        return fatal("`" + op + "` works on the bits of whole numbers, and these are " + typeName(a) + " and " + typeName(b) + hint, line);
    }

    static long whole(string op, object v, object a, object b, int line)
    {
        if (v is long l) return l;
        throw bitsMismatch(op, a, b, line);
    }

    public static object bitand(object a, object b, int line) => isU64(a, b) ? u64Op("&", a, b, line) : whole("&", a, a, b, line) & whole("&", b, a, b, line);

    public static object bitor(object a, object b, int line) => isU64(a, b) ? u64Op("|", a, b, line) : whole("|", a, a, b, line) | whole("|", b, a, b, line);

    public static object bitxor(object a, object b, int line) => isU64(a, b) ? u64Op("^", a, b, line) : whole("^", a, a, b, line) ^ whole("^", b, a, b, line);

    static void shift(long n, int line)
    {
        if (n < 0 || n >= 64) throw raiseError("ValueError", "cannot shift by " + n + ". An int has 64 bits, so a shift is 0 to 63", line);
    }

    public static object shl(object a, object b, int line)
    {
        if (isU64(a, b)) return u64Op("<<", a, b, line);
        long x = whole("<<", a, a, b, line), n = whole("<<", b, a, b, line);
        shift(n, line);
        long s = x << (int)n;
        if (s >> (int)n != x) throw overflow(line);
        return s;
    }

    public static object shr(object a, object b, int line)
    {
        if (isU64(a, b)) return u64Op(">>", a, b, line);
        long x = whole(">>", a, a, b, line), n = whole(">>", b, a, b, line);
        shift(n, line);
        return x >> (int)n;
    }

    public static object neg(object v, int line)
    {
        if (v is long x)
        {
            if (x == long.MinValue) throw overflow(line);
            return -x;
        }
        if (v is double d) return -d;
        if (v is float f) return -f;
        if (v is ulong) throw fatal("`-` does not work on a u64, which is never below 0. Make it an int first with `int( )`", line);
        if (v is Quantity q) return new Quantity(-q.v, q.unit);
        throw fatal("`-` does not work on " + typeName(v), line);
    }

    public static object bitnot(object v, int line)
    {
        if (v is long x) return ~x;
        if (v is ulong u) return ~u;
        throw fatal("`~` works on the bits of a whole number, and this is " + typeName(v), line);
    }

    // -1, 0 or 1, or 2 when the two cannot be ordered (a NaN).
    static int order(string op, object a, object b, int line)
    {
        if (isU64(a, b))
        {
            ulong? ux = unsigned(a), uy = unsigned(b);
            if (ux == null || uy == null) u64Op(op, a, b, line);
            return ux.Value.CompareTo(uy.Value) switch { < 0 => -1, > 0 => 1, _ => 0 };
        }
        if (isF32(a, b))
        {
            double? fx = single(a), fy = single(b);
            if (fx == null || fy == null) f32Op(op, a, b, line);
            double p = fx.Value, q = fy.Value;
            return p < q ? -1 : p > q ? 1 : p == q ? 0 : 2;
        }
        if (a is long lx && b is long ly) return lx.CompareTo(ly);
        if (a is string sx && b is string sy)
        {
            // By code points, as Rust compares, not by UTF-16 units.
            int i = 0, j = 0;
            while (i < sx.Length && j < sy.Length)
            {
                int c = codePointAt(sx, i), d = codePointAt(sy, j);
                if (c != d) return c < d ? -1 : 1;
                i += c > 0xffff ? 2 : 1;
                j += d > 0xffff ? 2 : 1;
            }
            return i < sx.Length ? 1 : j < sy.Length ? -1 : 0;
        }
        double x, y;
        if (a is Quantity qa && b is Quantity qb)
        {
            string u = common(qa.unit, qb.unit);
            if (u == null) throw mismatch(op, a, b, line);
            x = apply(convert(qa.unit, u), qa.v);
            y = apply(convert(qb.unit, u), qb.v);
        }
        else
        {
            if (!isNumber(a) || !isNumber(b)) throw mismatch(op, a, b, line);
            x = number(a);
            y = number(b);
        }
        if (x < y) return -1;
        if (x > y) return 1;
        if (x == y) return 0;
        return 2;
    }

    public static bool lt(object a, object b, int line) => order("<", a, b, line) == -1;

    public static bool le(object a, object b, int line) { int o = order("<=", a, b, line); return o == -1 || o == 0; }

    public static bool gt(object a, object b, int line) => order(">", a, b, line) == 1;

    public static bool ge(object a, object b, int line) { int o = order(">=", a, b, line); return o == 1 || o == 0; }

    static bool contains(string op, object item, object container, int line)
    {
        if (container is ZList l)
        {
            foreach (var other in l.items) if (equal(item, other)) return true;
            return false;
        }
        if (container is ZDict d)
        {
            if (!(item is long) && !(item is string)) throw mismatch(op, item, container, line);
            return d.map.ContainsKey(item);
        }
        if (container is string c && item is string s) return c.Contains(s, System.StringComparison.Ordinal);
        throw mismatch(op, item, container, line);
    }

    public static bool @in(object a, object b, int line) => contains("in", a, b, line);

    public static bool not_in(object a, object b, int line) => !contains("not in", a, b, line);

    public static bool truth(object v, int line)
    {
        if (v is bool b) return b;
        throw fatal("a condition must be true or false, but this is " + typeName(v), line);
    }

    // ------------------------------------------------------ Lists and text

    static object key(object v, int line)
    {
        if (v is long || v is string) return v;
        throw fatal("a key of a dict is a str or an int, but this is " + typeName(v), line);
    }

    static int position(object index, int length, string what, int line)
    {
        if (!(index is long i)) throw fatal("an index must be an int, but this is " + typeName(index), line);
        if (i < 0 || i >= length) throw raiseError("IndexError", "index " + i + " is out of range for a " + what + " of length " + length, line);
        return (int)i;
    }

    public static object index(object obj, object i, int line)
    {
        if (obj is ZList l) return l.items[position(i, l.items.Count, "list", line)];
        if (obj is string s)
        {
            int at = position(i, textLength(s), "str", line);
            return sub(s, at, at + 1);
        }
        if (obj is ZDict d)
        {
            object k = key(i, line);
            if (!d.map.TryGetValue(k, out var v)) throw raiseError("KeyError", "this dict has no key " + repr(i), line);
            return v;
        }
        throw fatal("cannot take an item from " + typeName(obj), line);
    }

    public static void set_index(object obj, object i, object value, int line)
    {
        if (obj is ZList l) { l.items[position(i, l.items.Count, "list", line)] = value; return; }
        if (obj is ZDict d) { d.Set(key(i, line), value); return; }
        throw fatal("cannot set an item of " + typeName(obj), line);
    }

    public static System.Collections.Generic.List<object> items(object v, int line)
    {
        if (v is ZList l) return new System.Collections.Generic.List<object>(l.items);
        if (v is ZDict d) return new System.Collections.Generic.List<object>(d.keys);
        if (v is string s) return new System.Collections.Generic.List<object>(codePoints(s));
        throw fatal("cannot loop over " + typeName(v), line);
    }

    public static System.Collections.Generic.List<object[]> pairs(object v, int line)
    {
        var out_ = new System.Collections.Generic.List<object[]>();
        if (v is ZDict d)
        {
            foreach (var k in d.keys) out_.Add(new[] { k, d.map[k] });
            return out_;
        }
        var all = items(v, line);
        for (int i = 0; i < all.Count; i++) out_.Add(new[] { (object)(long)i, all[i] });
        return out_;
    }

    // A piece: Z.numbers.
    // The items of a long list of whole numbers, given as text (98.3).
    public static object[] numbers(string[] pieces) {
        var items = new System.Collections.Generic.List<object>();
        foreach (var piece in pieces) foreach (var n in piece.Split(',')) items.Add(long.Parse(n, System.Globalization.CultureInfo.InvariantCulture));
        return items.ToArray();
    }
    // The end of the piece Z.numbers.

    public static object list(object[] values) => new ZList(new System.Collections.Generic.List<object>(values));

    public static object dict(object[] flat, int line)
    {
        var d = new ZDict();
        for (int i = 0; i < flat.Length; i += 2) d.Set(key(flat[i], line), flat[i + 1]);
        return d;
    }

    public static object push(object list, object value)
    {
        ((ZList)list).items.Add(value);
        return null;
    }

    public static object concat(object[] pieces)
    {
        var b = new System.Text.StringBuilder();
        foreach (var p in pieces) b.Append((string)p);
        return b.ToString();
    }

    // ------------------------------------------------- Objects and fields

    public static Func fn(string name, string[] parameters, bool[] defaults, Body body) => new Func(name, parameters, defaults, body, null, null);

    public static System.Collections.Generic.Dictionary<string, Func> methods(params object[] pairs)
    {
        var out_ = new System.Collections.Generic.Dictionary<string, Func>();
        for (int i = 0; i < pairs.Length; i += 2) out_[(string)pairs[i]] = (Func)pairs[i + 1];
        return out_;
    }

    public static object cls(string name, string[] fields, object[] defaults, System.Collections.Generic.Dictionary<string, Func> methods) =>
        new ZClass(name, fields, defaults, methods);

    public static object enumOf(string name, string[] cases, string[][] fields) => new ZEnum(name, cases, fields);

    public static object @case(object def, int i)
    {
        var e = (ZEnum)def;
        return e.fields[i].Length == 0 ? new Case(e, i, new object[0]) : new Constructor(e, i);
    }

    public static bool is_case(object value, object ctor, int count, int line)
    {
        if (!(ctor is Constructor c)) throw fatal("this is not an enum case that carries values", line);
        if (!(value is Case v) || v.def != c.def || v.index != c.index) return false;
        if (v.fields.Length != count)
        {
            throw fatal("`" + c.def.cases[c.index] + "` carries " + v.fields.Length + " values, but this pattern has " + count, line);
        }
        return true;
    }

    public static object case_field(object value, int i) => ((Case)value).fields[i];

    public static object several(object[] values) => new Several(values);

    // What place `at` of the `count` on the left of `=` is given.
    public static object received(object value, int count, int at, int line)
    {
        if (!(value is Several s)) throw fatal("there are " + count + " places on the left of `=`, and the right gives one value, " + typeName(value), line);
        if (s.values.Length != count) throw fatal("this gives " + s.values.Length + " values, and there are " + count + " places on the left of `=`", line);
        return s.values[at];
    }

    static int indexOf(string[] names, string name) => System.Array.IndexOf(names, name);

    public static object field(object obj, string name, int line)
    {
        if (obj is Instance o)
        {
            int at = indexOf(o.cls.fields, name);
            if (at >= 0) return o.fields[at];
            if (o.cls.methods.TryGetValue(name, out var m)) return new Bound(o, m);
            throw fatal("`" + o.cls.name + "` has no field or method `" + name + "`", line);
        }
        if (obj is Case c)
        {
            int at = indexOf(c.def.fields[c.index], name);
            if (at >= 0) return c.fields[at];
            throw fatal("`" + c.def.cases[c.index] + "` has no field `" + name + "`", line);
        }
        if (obj is ZEnum e)
        {
            int at = indexOf(e.cases, name);
            if (at >= 0) return @case(e, at);
            throw fatal("enum `" + e.name + "` has no case `" + name + "`", line);
        }
        if (obj is Module mod) return builtin(mod.name + "." + name, line);
        if (obj is Quantity q && UNITS.ContainsKey(name))
        {
            var s = convert(q.unit, name);
            if (s == null) throw fatal("a quantity in " + q.unit + " cannot be turned into " + name + ". They measure different things", line);
            return new Quantity(apply(s, q.v), name);
        }
        if (obj is ZError err && name == "message") return err.message;
        if (obj is ZError err2 && name == "kind") return err2.kind;
        if (obj is Func f && f.builtin != null && WIDTHS.ContainsKey(f.builtin) && name == "wrap") return builtin(f.builtin + ".wrap", line);
        if (hasMethod(obj, name)) return new Method(obj, name);
        throw fatal(typeName(obj) + " has no field or method `" + name + "`", line);
    }

    public static void set_field(object obj, string name, object value, int line)
    {
        if (obj is Instance o)
        {
            int at = indexOf(o.cls.fields, name);
            if (at < 0) throw fatal("`" + o.cls.name + "` has no field `" + name + "`", line);
            o.fields[at] = value;
            return;
        }
        throw fatal("cannot set a field on " + typeName(obj), line);
    }

    // -------------------------------------------------------------- Calls

    static string counted(int n, string word) => n == 1 ? "1 " + word : n + " " + word + "s";

    static string were(int n) => n == 1 ? "1 was" : n + " were";

    static object[] bind(string what, string[] names, object[] positional, string[] namedNames, object[] named, int line)
    {
        if (positional.Length > names.Length)
        {
            throw fatal("`" + what + "` takes " + counted(names.Length, "argument") + ", but " + were(positional.Length) + " given", line);
        }
        var slots = new object[names.Length];
        for (int i = 0; i < names.Length; i++) slots[i] = i < positional.Length ? positional[i] : MISSING;
        for (int i = 0; i < namedNames.Length; i++)
        {
            int at = indexOf(names, namedNames[i]);
            if (at < 0) throw fatal("`" + what + "` has no argument named `" + namedNames[i] + "`", line);
            if (slots[at] != MISSING) throw fatal("`" + what + "` was given `" + namedNames[i] + "` twice", line);
            slots[at] = named[i];
        }
        return slots;
    }

    // How many calls are nested now. `zeno run` stops at 1000.
    static int depth = 0;

    static void enter(Func f, int line)
    {
        if (depth >= 1000)
        {
            string name = f.name.Length == 0 ? "function" : f.name;
            throw fatal("more than 1000 calls are nested. Is `" + name + "` calling itself forever?", line);
        }
        depth++;
    }

    // A call of a function of the program known where it is written, with
    // its arguments lined up already.
    public static object direct(object f, int line, object[] args)
    {
        var fn = (Func)f;
        enter(fn, line);
        try { return fn.body(args); }
        finally { depth--; }
    }

    public static readonly string[] NO_NAMES = new string[0];
    public static readonly object[] NO_VALUES = new object[0];

    static object callFunction(Func f, object[] positional, string[] namedNames, object[] named, int line)
    {
        string name = f.name.Length == 0 ? "function" : f.name;
        enter(f, line);
        try
        {
            var slots = bind(name, f.parameters, positional, namedNames, named, line);
            for (int i = 0; i < slots.Length; i++)
            {
                if (slots[i] == MISSING && !f.defaults[i]) throw fatal("`" + name + "` needs a value for `" + f.parameters[i] + "`", line);
            }
            return f.body(slots);
        }
        finally { depth--; }
    }

    static void noNamed(string what, string[] namedNames, int line)
    {
        if (namedNames.Length > 0) throw fatal("`" + what + "` does not take a named argument `" + namedNames[0] + "`", line);
    }

    static object[] prepend(object first, object[] rest)
    {
        var out_ = new object[rest.Length + 1];
        out_[0] = first;
        System.Array.Copy(rest, 0, out_, 1, rest.Length);
        return out_;
    }

    public static object call_named(object callee, object[] positional, string[] namedNames, object[] named, int line)
    {
        switch (callee)
        {
            case Bound b:
                return callFunction(b.fn, prepend(b.obj, positional), namedNames, named, line);
            case Method m:
                noNamed(m.name, namedNames, line);
                return callMethodOf(m.receiver, m.name, positional, line);
            case ZClass c:
                {
                    var slots = bind(c.name, c.fields, positional, namedNames, named, line);
                    for (int i = 0; i < slots.Length; i++)
                    {
                        if (slots[i] == MISSING)
                        {
                            if (c.defaults[i] == null) throw fatal("`" + c.name + "` needs a value for `" + c.fields[i] + "`", line);
                            slots[i] = ((Func)c.defaults[i]).body(NO_VALUES);
                        }
                    }
                    return new Instance(c, slots);
                }
            case Constructor k:
                {
                    string name = k.def.cases[k.index];
                    string[] fields = k.def.fields[k.index];
                    var slots = bind(name, fields, positional, namedNames, named, line);
                    for (int i = 0; i < slots.Length; i++)
                    {
                        if (slots[i] == MISSING) throw fatal("`" + name + "` needs a value for `" + fields[i] + "`", line);
                    }
                    return new Case(k.def, k.index, slots);
                }
            case ErrorType e:
                noNamed(e.kind, namedNames, line);
                return newError(e.kind, positional, line);
            case Func f:
                if (f.bbody != null)
                {
                    noNamed(f.name, namedNames, line);
                    return f.bbody(positional, line);
                }
                return callFunction(f, positional, namedNames, named, line);
        }
        throw fatal(typeName(callee) + " cannot be called", line);
    }

    public static object call(object callee, object[] args, int line) => call_named(callee, args, NO_NAMES, NO_VALUES, line);

    static object newError(string kind, object[] args, int line)
    {
        if (args.Length > 1) throw fatal("`" + kind + "` takes one message", line);
        return new ZError(kind, args.Length == 1 ? show(args[0]) : "", null);
    }

    public static object call_method_named(object obj, string name, object[] positional, string[] namedNames, object[] named, int line)
    {
        if (obj is Instance o && indexOf(o.cls.fields, name) < 0 && o.cls.methods.TryGetValue(name, out var m))
        {
            return callFunction(m, prepend(o, positional), namedNames, named, line);
        }
        if (obj is Module mod)
        {
            noNamed(name, namedNames, line);
            return call_builtin(mod.name + "." + name, positional, line);
        }
        if (obj is string || obj is ZList || obj is ZDict)
        {
            noNamed(name, namedNames, line);
            return callMethodOf(obj, name, positional, line);
        }
        return call_named(field(obj, name, line), positional, namedNames, named, line);
    }

    public static object call_method(object obj, string name, object[] args, int line) => call_method_named(obj, name, args, NO_NAMES, NO_VALUES, line);

    // ------------------------------------------------------------- Errors

    public static void raise(object value, int line)
    {
        if (value is ZError e) throw new Raise(e, line);
        if (value is Instance o) throw new Raise(new ZError(o.cls.name, show(o), o), line);
        throw fatal("only an error can be raised, and this is " + typeName(value), line);
    }

    public static bool catches(Raise e, string name) => name == "Error" || name == e.value.kind;

    public static object caught(Raise e, string name)
    {
        if (name.Length > 0 && name != "Error" && e.value.obj != null) return e.value.obj;
        return e.value;
    }

    public static void no_match(object v, int line) => throw fatal("no `case` matches " + repr(v), line);

    public static object undefined(string name, int line) => throw fatal("`" + name + "` is not defined", line);

    // An expression whose value is not wanted.
    public static void ignore(object v) { }

    // ------------------------------------------------- Built-in functions

    static void arity(string name, object[] args, int lo, int hi, int line)
    {
        if (args.Length >= lo && args.Length <= hi) return;
        string wanted = lo == hi ? counted(lo, "argument") : lo + " to " + hi + " arguments";
        throw fatal("`" + name + "` takes " + wanted + ", but " + were(args.Length) + " given", line);
    }

    static System.Exception wrongType(string name, string wanted, object got, int line) =>
        fatal("`" + name + "` needs " + wanted + ", but this is " + typeName(got), line);

    static string text(string name, object v, int line) => v is string s ? s : throw wrongType(name, "a str", v, line);

    static long wholeArg(string name, object v, int line) => v is long n ? n : throw wrongType(name, "a whole number", v, line);

    static bool blank(char c) => c == ' ' || c == '\t' || c == '\n' || c == '\r' || c == '\f';

    static string strip(string s)
    {
        int a = 0, b = s.Length;
        while (a < b && blank(s[a])) a++;
        while (b > a && blank(s[b - 1])) b--;
        return s.Substring(a, b - a);
    }

    static readonly System.IO.Stream STDOUT = System.Console.OpenStandardOutput();
    static readonly System.IO.StreamWriter OUT = new System.IO.StreamWriter(STDOUT, new System.Text.UTF8Encoding(false), 65536) { AutoFlush = false, NewLine = "\n" };

    static void flush() => OUT.Flush();

    static readonly System.Collections.Generic.Dictionary<string, (long lo, long hi, int bits, bool signed)> WIDTHS = new()
    {
        ["u8"] = (0, 255, 8, false),
        ["u16"] = (0, 65535, 16, false),
        ["u32"] = (0, 4294967295L, 32, false),
        ["i8"] = (-128, 127, 8, true),
        ["i16"] = (-32768, 32767, 16, true),
        ["i32"] = (-2147483648L, 2147483647L, 32, true),
    };

    static double amount(object v) => v is Quantity q ? q.v : number(v);

    static System.Collections.Generic.IList<object> numbers(string name, object[] args, int line, out string unit)
    {
        System.Collections.Generic.IList<object> values = args.Length == 1 && args[0] is ZList l ? l.items : args;
        unit = null;
        for (int place = 0; place < values.Count; place++)
        {
            object item = values[place];
            if (item is Quantity q)
            {
                if (unit != null && unit != q.unit)
                {
                    throw fatal("`" + name + "` needs quantities in one unit, but these are in " + unit + " and in " + q.unit + ". Turn one into the other first, as in `x." + unit + "`", line);
                }
                if (unit == null && place > 0) throw fatal("`" + name + "` needs all plain numbers or all quantities, but these are both", line);
                unit = q.unit;
            }
            else if (!isNumber(item)) throw wrongType(name, "numbers", item, line);
            else if (unit != null) throw fatal("`" + name + "` needs all plain numbers or all quantities, but these are both", line);
        }
        return values;
    }

    static object pick(string name, object[] args, int line, bool smaller)
    {
        var values = numbers(name, args, line, out _);
        if (values.Count == 0) throw raiseError("ValueError", "`" + name + "` of nothing", line);
        if (allSingle(values))
        {
            var widened = new System.Collections.Generic.List<object>();
            foreach (var v in values) widened.Add((float)single(v).Value);
            values = widened;
        }
        object best = values[0];
        for (int i = 1; i < values.Count; i++)
        {
            object item = values[i];
            if (item is ulong ux && best is ulong uy)
            {
                if (smaller ? ux < uy : ux > uy) best = item;
                continue;
            }
            if (item is long lx && best is long ly)
            {
                if (smaller ? lx < ly : lx > ly) best = item;
                continue;
            }
            if (smaller ? amount(item) < amount(best) : amount(item) > amount(best)) best = item;
        }
        return best;
    }

    static readonly System.Text.RegularExpressions.Regex FLOAT = new(
        "^[+-]?([0-9]+\\.?[0-9]*([eE][+-]?[0-9]+)?|\\.[0-9]+([eE][+-]?[0-9]+)?|(?i:inf|infinity|nan))$");

    // A float as Rust's `parse::<f64>` reads it, or null.
    static double? parseFloat(string s)
    {
        if (!FLOAT.IsMatch(s) || s.EndsWith('\n')) return null;
        string body = s.TrimStart('+', '-').ToLowerInvariant();
        bool negative = s.StartsWith('-');
        if (body == "inf" || body == "infinity") return negative ? double.NegativeInfinity : double.PositiveInfinity;
        if (body == "nan") return double.NaN;
        return double.Parse(s, System.Globalization.NumberStyles.Float, C);
    }

    // Heapsort, step for step as the Rust code sorts, so that a function
    // given to `sort` is called in the same order.
    static void heapsort(int n, System.Func<int, int, bool> before, System.Action<int, int> swap)
    {
        void sift(int root, int end)
        {
            while (true)
            {
                int child = 2 * root + 1;
                if (child >= end) return;
                if (child + 1 < end && before(child, child + 1)) child++;
                if (!before(root, child)) return;
                swap(root, child);
                root = child;
            }
        }
        for (int root = n / 2 - 1; root >= 0; root--) sift(root, n);
        for (int end = n - 1; end > 0; end--)
        {
            swap(0, end);
            sift(0, end);
        }
    }

    static void swapIn<T>(System.Collections.Generic.List<T> l, int i, int j) { var t = l[i]; l[i] = l[j]; l[j] = t; }

    static void sortList(ZList l, int line)
    {
        var s = new System.Collections.Generic.List<object>(l.items);
        heapsort(s.Count, (i, j) => lt(s[i], s[j], line), (i, j) => swapIn(s, i, j));
        l.items = s;
    }

    static void sortBy(ZList l, object function, int line)
    {
        var keys = new System.Collections.Generic.List<object>();
        foreach (var item in new System.Collections.Generic.List<object>(l.items))
        {
            object k = call(function, new[] { item }, line);
            if (!(k is long) && !(k is double) && !(k is float) && !(k is ulong) && !(k is string))
            {
                throw fatal("the function given to `sort` must return a number or text to order by, but it returned " + typeName(k), line);
            }
            keys.Add(k);
        }
        var s = new System.Collections.Generic.List<object>(l.items);
        if (s.Count != keys.Count) throw raiseError("ValueError", "the function given to `sort` changed how many items the list has", line);
        var places = new System.Collections.Generic.List<int>();
        for (int i = 0; i < s.Count; i++) places.Add(i);
        heapsort(s.Count, (a, b) =>
        {
            if (lt(keys[a], keys[b], line)) return true;
            if (lt(keys[b], keys[a], line)) return false;
            return places[a] < places[b];
        }, (i, j) =>
        {
            swapIn(s, i, j);
            swapIn(keys, i, j);
            swapIn(places, i, j);
        });
        l.items = s;
    }

    static (int, int) slice(object[] args, int length, string what, int line, string method = "slice")
    {
        long from = wholeArg(method, args[0], line);
        long to = args.Length > 1 ? wholeArg(method, args[1], line) : length;
        if (from < 0 || to < from || to > length)
        {
            throw raiseError("IndexError", method + " " + from + " to " + to + " is out of range for a " + what + " of length " + length, line);
        }
        return ((int)from, (int)to);
    }

    static readonly string[] STR_METHODS = { "upper", "lower", "strip", "split", "lines", "replace", "starts_with", "ends_with", "find", "slice", "code", "bytes" };
    static readonly string[] LIST_METHODS = { "append", "pop", "map", "filter", "reduce", "insert", "reverse", "swap", "sort", "clear", "find", "slice", "join", "put", "cut" };
    static readonly string[] DICT_METHODS = { "get", "pop", "keys", "values", "clear" };

    static bool hasMethod(object v, string name) => v switch
    {
        string => System.Array.IndexOf(STR_METHODS, name) >= 0,
        ZList => System.Array.IndexOf(LIST_METHODS, name) >= 0,
        ZDict => System.Array.IndexOf(DICT_METHODS, name) >= 0,
        _ => false,
    };

    static ZList strings(System.Collections.Generic.IEnumerable<string> parts)
    {
        var items = new System.Collections.Generic.List<object>();
        foreach (var p in parts) items.Add(p);
        return new ZList(items);
    }

    static object callMethodOf(object receiver, string name, object[] args, int line)
    {
        if (receiver is string s)
        {
            switch (name)
            {
                case "upper":
                case "lower":
                    {
                        arity(name, args, 0, 0, line);
                        var cs = s.ToCharArray();
                        for (int i = 0; i < cs.Length; i++)
                        {
                            if (name == "upper" && cs[i] >= 'a' && cs[i] <= 'z') cs[i] = (char)(cs[i] - 32);
                            else if (name == "lower" && cs[i] >= 'A' && cs[i] <= 'Z') cs[i] = (char)(cs[i] + 32);
                        }
                        return new string(cs);
                    }
                case "strip":
                    arity(name, args, 0, 0, line);
                    return strip(s);
                case "split":
                    {
                        arity(name, args, 0, 1, line);
                        if (args.Length == 0)
                        {
                            var words = new System.Collections.Generic.List<string>();
                            int i = 0;
                            while (i < s.Length)
                            {
                                while (i < s.Length && blank(s[i])) i++;
                                int start = i;
                                while (i < s.Length && !blank(s[i])) i++;
                                if (i > start) words.Add(s.Substring(start, i - start));
                            }
                            return strings(words);
                        }
                        string sep = text(name, args[0], line);
                        if (sep.Length == 0) throw raiseError("ValueError", "cannot split on an empty str", line);
                        return strings(s.Split(sep));
                    }
                case "lines":
                    {
                        arity(name, args, 0, 0, line);
                        if (s.Length == 0) return new ZList(new System.Collections.Generic.List<object>());
                        // A "\r" goes with the "\n" just after it, and with nothing else.
                        var parts = new System.Collections.Generic.List<string>(s.Split('\n'));
                        string last = parts[parts.Count - 1];
                        parts.RemoveAt(parts.Count - 1);
                        for (int i = 0; i < parts.Count; i++) if (parts[i].EndsWith('\r')) parts[i] = parts[i].Substring(0, parts[i].Length - 1);
                        if (last.Length > 0) parts.Add(last);
                        return strings(parts);
                    }
                case "replace":
                    {
                        arity(name, args, 2, 2, line);
                        string old = text(name, args[0], line), now = text(name, args[1], line);
                        if (old.Length == 0)
                        {
                            var b = new System.Text.StringBuilder(now);
                            foreach (var c in codePoints(s)) b.Append(c).Append(now);
                            return b.ToString();
                        }
                        return s.Replace(old, now, System.StringComparison.Ordinal);
                    }
                case "starts_with":
                    arity(name, args, 1, 1, line);
                    return s.StartsWith(text(name, args[0], line), System.StringComparison.Ordinal);
                case "ends_with":
                    arity(name, args, 1, 1, line);
                    return s.EndsWith(text(name, args[0], line), System.StringComparison.Ordinal);
                case "find":
                    {
                        arity(name, args, 1, 1, line);
                        int at = s.IndexOf(text(name, args[0], line), System.StringComparison.Ordinal);
                        return at < 0 ? null : (object)(long)textLength(s.Substring(0, at));
                    }
                case "slice":
                    {
                        arity(name, args, 1, 2, line);
                        var (from, to) = slice(args, textLength(s), "str", line);
                        return sub(s, from, to);
                    }
                case "code":
                    {
                        arity(name, args, 0, 0, line);
                        int n = textLength(s);
                        if (n != 1) throw raiseError("ValueError", "`code` needs a str of exactly one character, and this one has " + n, line);
                        return (long)codePointAt(s, 0);
                    }
                // The text as UTF-8, a new list of bytes (84.3).
                case "bytes":
                    {
                        arity(name, args, 0, 0, line);
                        byte[] data = new System.Text.UTF8Encoding(false).GetBytes(s);
                        var items = new System.Collections.Generic.List<object>(data.Length);
                        foreach (byte b in data) items.Add((long)b);
                        return new ZList(items);
                    }
            }
            throw fatal("a str has no field or method `" + name + "`", line);
        }
        if (receiver is ZDict d)
        {
            switch (name)
            {
                case "get":
                    {
                        arity(name, args, 1, 2, line);
                        object k = key(args[0], line);
                        if (d.map.TryGetValue(k, out var v)) return v;
                        return args.Length > 1 ? args[1] : null;
                    }
                case "pop":
                    {
                        arity(name, args, 1, 1, line);
                        object k = key(args[0], line);
                        if (!d.map.TryGetValue(k, out var v)) throw raiseError("KeyError", "this dict has no key " + repr(args[0]), line);
                        d.Remove(k);
                        return v;
                    }
                case "keys":
                    arity(name, args, 0, 0, line);
                    return new ZList(new System.Collections.Generic.List<object>(d.keys));
                case "values":
                    {
                        arity(name, args, 0, 0, line);
                        var values = new System.Collections.Generic.List<object>();
                        foreach (var k in d.keys) values.Add(d.map[k]);
                        return new ZList(values);
                    }
                case "clear":
                    arity(name, args, 0, 0, line);
                    d.keys.Clear();
                    d.map.Clear();
                    return null;
            }
            throw fatal("a dict has no field or method `" + name + "`", line);
        }
        if (receiver is ZList l)
        {
            switch (name)
            {
                case "append":
                    arity(name, args, 1, 1, line);
                    l.items.Add(args[0]);
                    return null;
                case "pop":
                    {
                        arity(name, args, 0, 1, line);
                        if (args.Length > 0)
                        {
                            int at = position(args[0], l.items.Count, "list", line);
                            var v = l.items[at];
                            l.items.RemoveAt(at);
                            return v;
                        }
                        if (l.items.Count == 0) throw raiseError("IndexError", "cannot pop from an empty list", line);
                        var last = l.items[l.items.Count - 1];
                        l.items.RemoveAt(l.items.Count - 1);
                        return last;
                    }
                case "put":
                    {
                        // The items of a list over these, from a position (85.1).
                        arity(name, args, 2, 2, line);
                        long at = wholeArg(name, args[0], line);
                        var ys = new System.Collections.Generic.List<object>(((ZList)args[1]).items);
                        if (at < 0 || at > l.items.Count || ys.Count > l.items.Count - at)
                        {
                            throw raiseError("IndexError", "put " + at + " to " + (at > long.MaxValue - ys.Count ? long.MaxValue : at + ys.Count) + " is out of range for a list of length " + l.items.Count, line);
                        }
                        for (int i = 0; i < ys.Count; i++) l.items[(int)at + i] = ys[i];
                        return null;
                    }
                case "insert":
                    {
                        arity(name, args, 2, 2, line);
                        long at = wholeArg(name, args[0], line);
                        if (at < 0 || at > l.items.Count)
                        {
                            throw raiseError("IndexError", "cannot insert at " + at + " in a list of length " + l.items.Count, line);
                        }
                        l.items.Insert((int)at, args[1]);
                        return null;
                    }
                case "reverse":
                    arity(name, args, 0, 0, line);
                    l.items.Reverse();
                    return null;
                case "swap":
                    {
                        arity(name, args, 2, 2, line);
                        int a = position(args[0], l.items.Count, "list", line);
                        int b = position(args[1], l.items.Count, "list", line);
                        (l.items[a], l.items[b]) = (l.items[b], l.items[a]);
                        return null;
                    }
                case "clear":
                    arity(name, args, 0, 0, line);
                    l.items.Clear();
                    return null;
                case "sort":
                    if (args.Length == 1)
                    {
                        sortBy(l, args[0], line);
                        return null;
                    }
                    arity(name, args, 0, 1, line);
                    sortList(l, line);
                    return null;
                case "find":
                    arity(name, args, 1, 1, line);
                    for (int at = 0; at < l.items.Count; at++) if (equal(l.items[at], args[0])) return (long)at;
                    return null;
                case "slice":
                    {
                        arity(name, args, 1, 2, line);
                        var (from, to) = slice(args, l.items.Count, "list", line);
                        return new ZList(l.items.GetRange(from, to - from));
                    }
                case "cut":
                    {
                        arity(name, args, 1, 2, line);
                        var (from, to) = slice(args, l.items.Count, "list", line, "cut");
                        var taken = new ZList(l.items.GetRange(from, to - from));
                        l.items.RemoveRange(from, to - from);
                        return taken;
                    }
                case "join":
                    {
                        arity(name, args, 1, 1, line);
                        string sep = text(name, args[0], line);
                        var parts = new System.Collections.Generic.List<string>();
                        foreach (var item in l.items)
                        {
                            if (!(item is string p))
                            {
                                throw fatal("`join` puts text together, and this list holds " + typeName(item) + ". Make each item text first, with `str( )`", line);
                            }
                            parts.Add(p);
                        }
                        return string.Join(sep, parts);
                    }
                case "map":
                    {
                        arity(name, args, 1, 1, line);
                        var out_ = new System.Collections.Generic.List<object>();
                        foreach (var item in new System.Collections.Generic.List<object>(l.items)) out_.Add(call(args[0], new[] { item }, line));
                        return new ZList(out_);
                    }
                case "filter":
                    {
                        arity(name, args, 1, 1, line);
                        var kept = new System.Collections.Generic.List<object>();
                        foreach (var item in new System.Collections.Generic.List<object>(l.items))
                        {
                            object keep = call(args[0], new[] { item }, line);
                            if (!(keep is bool b))
                            {
                                throw fatal("the function given to `filter` must return true or false, but it returned " + typeName(keep), line);
                            }
                            if (b) kept.Add(item);
                        }
                        return new ZList(kept);
                    }
                case "reduce":
                    {
                        arity(name, args, 2, 2, line);
                        object total = args[1];
                        foreach (var item in new System.Collections.Generic.List<object>(l.items)) total = call(args[0], new[] { total, item }, line);
                        return total;
                    }
            }
            throw fatal("a list has no field or method `" + name + "`", line);
        }
        throw fatal(typeName(receiver) + " has no field or method `" + name + "`", line);
    }

    static readonly System.Text.RegularExpressions.Regex FORMAT = new("^([<>^])?(\\+)?(0)?(\\d*)(?:\\.(\\d*))?(.)?$", System.Text.RegularExpressions.RegexOptions.Singleline);

    // `{x:>8.2f}`: [<>^]? +? 0? width? (.precision)? kind?
    public static object format(object v, string spec, int line)
    {
        if (spec.Length == 0) return show(v);
        var m = FORMAT.Match(spec);
        if (!m.Success || (m.Groups[6].Success && char.IsDigit(m.Groups[6].Value[0])))
        {
            throw fatal("`" + spec + "` is not a format Zeno understands", line);
        }
        string align = m.Groups[1].Success ? m.Groups[1].Value : null;
        bool plus = m.Groups[2].Success;
        bool zero = m.Groups[3].Success;
        int width = m.Groups[4].Value.Length == 0 ? 0 : int.Parse(m.Groups[4].Value, C);
        int? precision = m.Groups[5].Success ? (m.Groups[5].Value.Length == 0 ? 0 : int.Parse(m.Groups[5].Value, C)) : null;
        string kind = m.Groups[6].Success ? m.Groups[6].Value : null;
        int places = precision ?? 6;
        string body;
        if ((kind == "f" || (kind == null && precision != null)) && v is Quantity q)
        {
            body = fixedPlaces(q.v, places) + " " + q.unit;
        }
        else if ((kind == "e" || kind == "E") && v is Quantity eq)
        {
            body = exponent(eq.v, places, kind) + " " + eq.unit;
        }
        else if (kind == "e" || kind == "E")
        {
            if (!isNumber(v)) throw wrongType(spec, "a number", v, line);
            body = exponent(number(v), places, kind);
        }
        else if (kind == "f" || (kind == null && precision != null && (v is double || v is float)))
        {
            if (!isNumber(v)) throw wrongType(spec, "a number", v, line);
            body = fixedPlaces(number(v), places);
        }
        else if ((kind == null && precision == null) || (kind == "d" && precision == null && (v is long || v is ulong)))
        {
            body = show(v);
        }
        else if ((kind == "x" || kind == "X" || kind == "b") && precision == null && v is ulong u)
        {
            body = kind == "b" ? System.Convert.ToString(unchecked((long)u), 2) : u.ToString(kind == "X" ? "X" : "x", C);
        }
        else if ((kind == "x" || kind == "X" || kind == "b") && precision == null && v is long n)
        {
            ulong mag = n < 0 ? (ulong)(-(n + 1)) + 1 : (ulong)n;
            string digits = kind == "b" ? System.Convert.ToString((long)mag, 2) : mag.ToString("x", C);
            if (kind == "b" && n == long.MinValue) digits = "1" + new string('0', 63);
            if (kind == "X") digits = digits.ToUpperInvariant();
            body = (n < 0 ? "-" : "") + digits;
        }
        else if ((kind == "d" || kind == "x" || kind == "X" || kind == "b") && precision == null)
        {
            throw wrongType(spec, "an int", v, line);
        }
        else
        {
            throw fatal("`" + spec + "` is not a format Zeno understands", line);
        }
        bool isNum = isNumber(v) || v is Quantity;
        if (plus)
        {
            if (!isNum) throw wrongType(spec, "a number", v, line);
            if (!body.StartsWith('-') && !body.StartsWith("NaN", System.StringComparison.Ordinal)) body = "+" + body;
        }
        int padding = System.Math.Max(0, width - textLength(body));
        if (zero && isNum)
        {
            if (body.StartsWith('-') || body.StartsWith('+')) return body.Substring(0, 1) + new string('0', padding) + body.Substring(1);
            return new string('0', padding) + body;
        }
        string a = align ?? (isNum ? ">" : "<");
        if (a == "<") return body + new string(' ', padding);
        if (a == ">") return new string(' ', padding) + body;
        int left = padding / 2;
        return new string(' ', left) + body + new string(' ', padding - left);
    }

    // -------------------------------------------------------------- JSON

    sealed class NotJson : System.Exception { }

    // A list or an object opened inside more than `deepest` (decision 97).
    sealed class TooDeep : System.Exception { }

    sealed class Json
    {
        public readonly int[] cs;
        public int at = 0;
        public int depth = 0;
        public int deepest = 0;

        void opened()
        {
            depth++;
            if (deepest > 0 && depth > deepest) throw new TooDeep();
        }

        public Json(string s)
        {
            var points = new System.Collections.Generic.List<int>();
            foreach (var c in codePoints(s)) points.Add(codePointAt(c, 0));
            cs = points.ToArray();
        }

        public void spaces() { while (at < cs.Length && (cs[at] == ' ' || cs[at] == '\t' || cs[at] == '\n' || cs[at] == '\r')) at++; }

        public bool word(string w)
        {
            if (at + w.Length > cs.Length) return false;
            for (int i = 0; i < w.Length; i++) if (cs[at + i] != w[i]) return false;
            at += w.Length;
            return true;
        }

        int fourHex()
        {
            if (at + 4 > cs.Length) throw new NotJson();
            int n = 0;
            for (int i = 0; i < 4; i++)
            {
                int c = cs[at + i];
                int d = c >= '0' && c <= '9' ? c - '0' : c >= 'a' && c <= 'f' ? c - 'a' + 10 : c >= 'A' && c <= 'F' ? c - 'A' + 10 : -1;
                if (d < 0) throw new NotJson();
                n = n * 16 + d;
            }
            at += 4;
            return n;
        }

        string text()
        {
            if (at >= cs.Length || cs[at] != '"') throw new NotJson();
            at++;
            var b = new System.Text.StringBuilder();
            while (true)
            {
                if (at >= cs.Length) throw new NotJson();
                int c = cs[at++];
                if (c == '"') return b.ToString();
                if (c != '\\')
                {
                    // A raw control character is not JSON (audit STDLIB-7).
                    if (c < 0x20) throw new NotJson();
                    b.Append(char.ConvertFromUtf32(c));
                    continue;
                }
                if (at >= cs.Length) throw new NotJson();
                int e = cs[at++];
                switch (e)
                {
                    case 'n': b.Append('\n'); break;
                    case 't': b.Append('\t'); break;
                    case 'r': b.Append('\r'); break;
                    case 'b': b.Append('\b'); break;
                    case 'f': b.Append('\f'); break;
                    case 'u':
                        {
                            int code = fourHex();
                            if (code >= 0xD800 && code < 0xDC00 && word("\\u"))
                            {
                                int low = fourHex();
                                if (low < 0xDC00 || low > 0xDFFF) throw new NotJson();
                                code = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                            }
                            if ((code >= 0xD800 && code <= 0xDFFF) || code > 0x10FFFF) throw new NotJson();
                            b.Append(char.ConvertFromUtf32(code));
                            break;
                        }
                    case '"': case '\\': case '/': b.Append((char)e); break;
                    // Only the escapes JSON has (audit STDLIB-7).
                    default: throw new NotJson();
                }
            }
        }

        public object value()
        {
            spaces();
            if (at >= cs.Length) throw new NotJson();
            int c = cs[at];
            if (c == 'n') { if (word("null")) return null; throw new NotJson(); }
            if (c == 't') { if (word("true")) return true; throw new NotJson(); }
            if (c == 'f') { if (word("false")) return false; throw new NotJson(); }
            if (c == '"') return text();
            if (c == '[')
            {
                opened();
                at++;
                var out_ = new System.Collections.Generic.List<object>();
                while (true)
                {
                    spaces();
                    if (word("]")) { depth--; return new ZList(out_); }
                    if (out_.Count > 0 && !word(",")) throw new NotJson();
                    out_.Add(value());
                }
            }
            if (c == '{')
            {
                opened();
                at++;
                var d = new ZDict();
                int count = 0;
                while (true)
                {
                    spaces();
                    if (word("}")) { depth--; return d; }
                    if (count > 0 && !word(",")) throw new NotJson();
                    spaces();
                    string name = text();
                    spaces();
                    if (!word(":")) throw new NotJson();
                    object v = value();
                    count++;
                    if (v != null) d.Set(name, v);
                }
            }
            int start = at;
            while (at < cs.Length && "0123456789+-.eE".IndexOf((char)cs[at]) >= 0 && cs[at] < 128) at++;
            var chars = new System.Text.StringBuilder();
            for (int i = start; i < at; i++) chars.Append((char)cs[i]);
            // Only a number by the grammar of RFC 8259 (audit STDLIB-7).
            if (!System.Text.RegularExpressions.Regex.IsMatch(chars.ToString(), @"^-?(0|[1-9][0-9]*)(\.[0-9]+)?([eE][+-]?[0-9]+)?$")) throw new NotJson();
            double? x = parseFloat(chars.ToString());
            if (x == null) throw new NotJson();
            double f = x.Value;
            if (!double.IsInfinity(f) && !double.IsNaN(f) && f == System.Math.Floor(f) && System.Math.Abs(f) < 9.0e15) return (long)f;
            return f;
        }
    }

    static readonly object NOT_JSON = new object();

    static object jsonParse(string s) => jsonParse(s, 0);

    static object jsonParse(string s, int deepest)
    {
        try
        {
            var j = new Json(s);
            j.deepest = deepest;
            object v = j.value();
            j.spaces();
            return j.at == j.cs.Length ? v : NOT_JSON;
        }
        catch (NotJson)
        {
            return NOT_JSON;
        }
    }

    static string jsonText(string s)
    {
        var b = new System.Text.StringBuilder("\"");
        foreach (var ch in codePoints(s))
        {
            int c = codePointAt(ch, 0);
            if (c == '"') b.Append("\\\"");
            else if (c == '\\') b.Append("\\\\");
            else if (c == '\n') b.Append("\\n");
            else if (c == '\r') b.Append("\\r");
            else if (c == '\t') b.Append("\\t");
            else if (c < 0x20) b.Append("\\u").Append(c.ToString("x4", C));
            else b.Append(ch);
        }
        return b.Append('"').ToString();
    }

    static string jsonWrite(object v, int line)
    {
        switch (v)
        {
            case null: return "null";
            case bool b: return b ? "true" : "false";
            case long n: return n.ToString(C);
            case double x:
                if (double.IsNaN(x) || double.IsInfinity(x)) throw raiseError("ValueError", "JSON has no way to write " + showFloat(x), line);
                return showFloat(x);
            case float f:
                if (float.IsNaN(f) || float.IsInfinity(f)) throw raiseError("ValueError", "JSON has no way to write " + showFloat((double)f), line);
                return show(f);
            case string s: return jsonText(s);
            case ZList l:
                {
                    var parts = new System.Collections.Generic.List<string>();
                    foreach (var item in l.items) parts.Add(jsonWrite(item, line));
                    return "[" + string.Join(",", parts) + "]";
                }
            case ZDict d:
                {
                    var parts = new System.Collections.Generic.List<string>();
                    foreach (var k in d.keys) parts.Add(jsonText(show(k)) + ":" + jsonWrite(d.map[k], line));
                    return "{" + string.Join(",", parts) + "}";
                }
            case Instance o:
                {
                    foreach (var seen in WRITING) if (ReferenceEquals(seen, o)) throw raiseError("ValueError", "JSON has no way to write an object that holds itself", line);
                    WRITING.Add(o);
                    try
                    {
                        var parts = new System.Collections.Generic.List<string>();
                        for (int i = 0; i < o.cls.fields.Length; i++) parts.Add(jsonText(o.cls.fields[i]) + ":" + jsonWrite(o.fields[i], line));
                        return "{" + string.Join(",", parts) + "}";
                    }
                    finally
                    {
                        WRITING.RemoveAt(WRITING.Count - 1);
                    }
                }
            case Quantity q:
                throw raiseError("ValueError", "JSON has no units, and this is a quantity in " + q.unit + ". Write its number, and put the unit in the name: `[\"" + q.unit + "\": ...]`", line);
        }
        throw raiseError("ValueError", "JSON has objects, lists, text, numbers, bools and none, and this is " + typeName(v), line);
    }

    // -------------------------------------------------------------- Files

    // "file", "nothing" or "other": what is at a path.
    static string at(string path)
    {
        // .NET refuses a path with nothing in it before it looks.
        if (path.Length == 0) return "nothing";
        // Asked of the system, not read: a byte read to see would be taken
        // from a pipe (audit STDLIB-16).
        try
        {
            if (System.IO.Directory.Exists(path)) return "other";
            if (System.IO.File.Exists(path)) return "file";
            return throughFile(path) ? "other" : "nothing";
        }
        catch (System.Exception) { return "other"; }
    }

    // A path through a file (`notes.txt/x`) is not "nothing": something is
    // in the way, as `zeno run` says.
    static bool throughFile(string path)
    {
        for (string up = System.IO.Path.GetDirectoryName(path); !string.IsNullOrEmpty(up); up = System.IO.Path.GetDirectoryName(up))
        {
            if (System.IO.File.Exists(up)) return true;
            if (System.IO.Directory.Exists(up)) return false;
        }
        return false;
    }

    static string[] paths(string name, object[] args, int count, int line)
    {
        arity(name, args, count, count, line);
        var out_ = new string[args.Length];
        for (int i = 0; i < args.Length; i++) out_[i] = text(name, args[i], line);
        return out_;
    }

    static System.Exception fileError(string message, int line) => raiseError("FileError", message, line);

    static readonly System.Diagnostics.Stopwatch STARTED = System.Diagnostics.Stopwatch.StartNew();

    // ------------------------------------------------- The built-in table

    public static object b_print(object[] args, int line)
    {
        for (int i = 0; i < args.Length; i++)
        {
            if (i > 0) OUT.Write(' ');
            OUT.Write(show(args[i]));
        }
        OUT.Write('\n');
        return null;
    }

    static readonly System.IO.Stream IN = new System.IO.BufferedStream(System.Console.OpenStandardInput());

    public static object b_input(object[] args, int line)
    {
        arity("input", args, 0, 1, line);
        if (args.Length > 0) OUT.Write(text("input", args[0], line));
        flush();
        var bytes = new System.IO.MemoryStream();
        bool any = false, ended = false;
        int c;
        while ((c = IN.ReadByte()) >= 0)
        {
            any = true;
            if (c == '\n') { ended = true; break; }
            bytes.WriteByte((byte)c);
        }
        if (!any) return null;
        string s = new System.Text.UTF8Encoding(false).GetString(bytes.ToArray());
        if (ended && s.EndsWith('\r')) s = s.Substring(0, s.Length - 1);
        return s.Replace("\0", "");
    }

    public static object b_len(object[] args, int line)
    {
        arity("len", args, 1, 1, line);
        switch (args[0])
        {
            case string s: return (long)textLength(s);
            case ZList l: return (long)l.items.Count;
            case ZDict d: return (long)d.keys.Count;
        }
        throw wrongType("len", "a str, a list or a dict", args[0], line);
    }

    public static object b_range(object[] args, int line)
    {
        arity("range", args, 1, 3, line);
        var n = new long[args.Length];
        for (int i = 0; i < args.Length; i++) n[i] = args[i] is long x ? x : throw wrongType("range", "ints", args[i], line);
        long start = 0, stop, step = 1;
        if (n.Length == 1) stop = n[0];
        else if (n.Length == 2) { start = n[0]; stop = n[1]; }
        else { start = n[0]; stop = n[1]; step = n[2]; }
        if (step == 0) throw raiseError("ValueError", "the step of a range cannot be 0", line);
        var out_ = new System.Collections.Generic.List<object>();
        for (long i = start; step > 0 ? i < stop : i > stop;)
        {
            out_.Add(i);
            long next = unchecked(i + step);
            if (step > 0 ? next < i : next > i) break;
            i = next;
        }
        return new ZList(out_);
    }

    // A float to an int, as Rust's `as i64` does: NaN is 0, and the ends hold.
    static long toInt(double x)
    {
        if (double.IsNaN(x)) return 0;
        if (x >= 9.223372036854775807e18) return long.MaxValue;
        if (x <= -9.223372036854775808e18) return long.MinValue;
        return (long)x;
    }

    public static object b_int(object[] args, int line)
    {
        arity("int", args, 1, 1, line);
        switch (args[0])
        {
            case long n: return n;
            case ulong u:
                if (u > long.MaxValue) throw raiseError("OverflowError", u.ToString(C) + " does not fit in an int (-9223372036854775808 to 9223372036854775807)", line);
                return (long)u;
            case double x:
                if (double.IsNaN(x) || double.IsInfinity(x)) throw raiseError("ValueError", "cannot turn " + showFloat(x) + " into an int", line);
                return toInt(x);
            case float f:
                if (float.IsNaN(f) || float.IsInfinity(f)) throw raiseError("ValueError", "cannot turn " + showFloat(f) + " into an int", line);
                return toInt((double)f);
            case string s:
                return readInt(s, 10) ?? throw raiseError("ValueError", "cannot turn " + quoted(s) + " into an int", line);
        }
        throw wrongType("int", "a number or a str", args[0], line);
    }

    public static object b_float(object[] args, int line)
    {
        arity("float", args, 1, 1, line);
        switch (args[0])
        {
            case long n: return (double)n;
            case double x: return x;
            case float f: return (double)f;
            case ulong u: return (double)u;
            case string s:
                {
                    double? x = parseFloat(strip(s));
                    if (x == null) throw raiseError("ValueError", "cannot turn " + quoted(s) + " into a float", line);
                    return x.Value;
                }
        }
        throw wrongType("float", "a number or a str", args[0], line);
    }

    public static object b_f32(object[] args, int line)
    {
        arity("f32", args, 1, 1, line);
        switch (args[0])
        {
            case float f: return f;
            case long n: return (float)single(n).Value;
            case double x:
                {
                    double r = fround(x);
                    if (double.IsInfinity(r) && !double.IsInfinity(x) && !double.IsNaN(x))
                    {
                        throw raiseError("OverflowError", showFloat(x) + " does not fit in an f32, whose largest is about 3.4e38", line);
                    }
                    return (float)r;
                }
        }
        throw wrongType("f32", "a number", args[0], line);
    }

    public static object b_str(object[] args, int line)
    {
        arity("str", args, 1, 1, line);
        return show(args[0]);
    }

    public static object b_abs(object[] args, int line)
    {
        arity("abs", args, 1, 1, line);
        switch (args[0])
        {
            case long n:
                if (n == long.MinValue) throw overflow(line);
                return System.Math.Abs(n);
            case double x: return System.Math.Abs(x);
            case float f: return System.Math.Abs(f);
            case ulong u: return u;
            case Quantity q: return new Quantity(System.Math.Abs(q.v), q.unit);
        }
        throw wrongType("abs", "a number", args[0], line);
    }

    public static object b_min(object[] args, int line) => pick("min", args, line, true);

    public static object b_max(object[] args, int line) => pick("max", args, line, false);

    public static object b_sum(object[] args, int line)
    {
        var values = numbers("sum", args, line, out string unit);
        if (unit != null)
        {
            throw fatal("`sum` works on plain numbers, and these have a unit. Add quantities with `+`, which keeps the unit: start from `var total = 0 V` and add each in a loop", line);
        }
        if (allSingle(values))
        {
            double single32 = 0;
            foreach (var item in values) single32 = fround(single32 + single(item).Value);
            return (float)single32;
        }
        bool u64s = false;
        foreach (var item in values) u64s = u64s || item is ulong;
        if (u64s)
        {
            ulong sum = 0;
            foreach (var item in values)
            {
                ulong r = unchecked(sum + (unsigned(item) ?? 0));
                if (r < sum) throw raiseError("OverflowError", U64_TOO_BIG, line);
                sum = r;
            }
            return sum;
        }
        long total = 0;
        bool allInts = true;
        double floatTotal = 0;
        foreach (var item in values)
        {
            floatTotal += number(item);
            if (allInts && item is long n) total = addInt(total, n, line);
            else allInts = false;
        }
        return allInts ? (object)total : (object)floatTotal;
    }

    public static object b_char(object[] args, int line)
    {
        arity("char", args, 1, 1, line);
        long code = wholeArg("char", args[0], line);
        if (code <= 0 || code > 0x10FFFF || (code >= 0xD800 && code <= 0xDFFF))
        {
            throw raiseError("ValueError", code + " is not the code of a character", line);
        }
        return fromCode(code);
    }

    public static object b_allocate(object[] args, int line) => throw fatal("manual memory is only for a program compiled to machine code", line);

    public static object b_free(object[] args, int line) => b_allocate(args, line);

    static double oneNumber(string name, object[] args, int line)
    {
        arity(name, args, 1, 1, line);
        if (!isNumber(args[0])) throw wrongType(name, "a number", args[0], line);
        return number(args[0]);
    }

    static double angle(string name, object[] args, int line)
    {
        arity(name, args, 1, 1, line);
        if (args[0] is Quantity q)
        {
            var s = convert(q.unit, "rad");
            if (s == null) throw fatal("`" + name + "` needs a number or an angle, such as `30 deg`, not a quantity in " + q.unit, line);
            return apply(s, q.v);
        }
        if (!isNumber(args[0])) throw wrongType(name, "a number or an angle, such as `30 deg`", args[0], line);
        return number(args[0]);
    }

    static double ratio(string name, object[] args, int line)
    {
        double x = oneNumber(name, args, line);
        if (x < -1 || x > 1) throw raiseError("ValueError", "`" + name + "` needs a number from -1 to 1, and this is " + showFloat(x), line);
        return x;
    }

    static double aboveZero(string name, object[] args, int line)
    {
        double x = oneNumber(name, args, line);
        if (x <= 0) throw raiseError("ValueError", "cannot take the logarithm of " + showFloat(x), line);
        return x;
    }

    // A whole float as an int; infinity and NaN stay as they are.
    // What `floor` and `ceil` give is an int: one too big for an int is the
    // biggest int there is, and what is not a number is 0, as in `zeno run`.
    static object wholeOf(double x) => toInt(x);

    public static object b_math_sqrt(object[] args, int line)
    {
        double x = oneNumber("sqrt", args, line);
        if (x < 0) throw raiseError("ValueError", "cannot take the square root of " + showFloat(x), line);
        return System.Math.Sqrt(x);
    }

    // An int given to `floor`, `ceil` or `round` comes back as it is: through
    // a double one past 2**53 would change (audit STDLIB-2).
    static bool wholeAlready(string name, object[] args, int line)
    {
        arity(name, args, 1, 1, line);
        return args[0] is long;
    }

    public static object b_math_floor(object[] args, int line) =>
        wholeAlready("floor", args, line) ? args[0] : wholeOf(System.Math.Floor(oneNumber("floor", args, line)));

    public static object b_math_ceil(object[] args, int line) =>
        wholeAlready("ceil", args, line) ? args[0] : wholeOf(System.Math.Ceiling(oneNumber("ceil", args, line)));

    // A half goes away from zero, as Rust's `round` does.
    public static object b_math_round(object[] args, int line) =>
        wholeAlready("round", args, line) ? args[0] : toInt(System.Math.Round(oneNumber("round", args, line), System.MidpointRounding.AwayFromZero));

    public static object b_math_sin(object[] args, int line) => System.Math.Sin(angle("sin", args, line));

    public static object b_math_cos(object[] args, int line) => System.Math.Cos(angle("cos", args, line));

    public static object b_math_tan(object[] args, int line) => System.Math.Tan(angle("tan", args, line));

    public static object b_math_asin(object[] args, int line) => new Quantity(System.Math.Asin(ratio("asin", args, line)), "rad");

    public static object b_math_acos(object[] args, int line) => new Quantity(System.Math.Acos(ratio("acos", args, line)), "rad");

    public static object b_math_atan(object[] args, int line) => new Quantity(System.Math.Atan(oneNumber("atan", args, line)), "rad");

    public static object b_math_atan2(object[] args, int line)
    {
        arity("atan2", args, 2, 2, line);
        if (!isNumber(args[0])) throw wrongType("atan2", "two numbers", args[0], line);
        if (!isNumber(args[1])) throw wrongType("atan2", "two numbers", args[1], line);
        return new Quantity(System.Math.Atan2(number(args[0]), number(args[1])), "rad");
    }

    public static object b_math_finite(object[] args, int line) => double.IsFinite(oneNumber("finite", args, line));
    public static object b_math_isqrt(object[] args, int line)
    {
        arity("isqrt", args, 1, 1, line);
        if (args[0] is not long n) throw wrongType("isqrt", "an int", args[0], line);
        if (n < 0) throw raiseError("ValueError", "cannot take the whole square root of " + n, line);
        long left = n, root = 0, bit = 1L << 62;
        while (bit > n) bit >>= 2;
        while (bit != 0)
        {
            if (left >= root + bit) { left -= root + bit; root = (root >> 1) + bit; } else root >>= 1;
            bit >>= 2;
        }
        return root;
    }
    public static object b_math_exp(object[] args, int line) => System.Math.Exp(oneNumber("exp", args, line));

    public static object b_math_log(object[] args, int line) => System.Math.Log(aboveZero("log", args, line));

    public static object b_math_log2(object[] args, int line) => System.Math.Log2(aboveZero("log2", args, line));

    public static object b_math_log10(object[] args, int line) => System.Math.Log10(aboveZero("log10", args, line));

    public static object b_time_sleep(object[] args, int line)
    {
        arity("sleep", args, 1, 1, line);
        if (!(args[0] is Quantity q)) throw wrongType("sleep", "a time with a unit, such as `500 ms`", args[0], line);
        var s = convert(q.unit, "s");
        if (s == null) throw fatal("`sleep` needs a time, such as `500 ms`, not a quantity in " + q.unit, line);
        double seconds = apply(s, q.v);
        if (seconds > 0)
        {
            flush();
            System.Threading.Thread.Sleep(System.TimeSpan.FromSeconds(System.Math.Min(seconds, 1e7)));
        }
        return null;
    }

    // `date.now()`: whole seconds since 1970 by the computer's clock (138.1).
    public static object b_time_wall(object[] args, int line)
    {
        arity("wall", args, 0, 0, line);
        return DateTimeOffset.UtcNow.ToUnixTimeSeconds();
    }

    public static object b_time_now(object[] args, int line)
    {
        arity("now", args, 0, 0, line);
        return new Quantity(STARTED.Elapsed.TotalMilliseconds, "ms");
    }

    public static object b_files_read(object[] args, int line)
    {
        string path = paths("read", args, 1, line)[0];
        string where = at(path);
        if (where == "nothing") throw fileError("there is no file `" + path + "`", line);
        if (where == "other") throw fileError("cannot read `" + path + "`", line);
        byte[] data;
        try { data = System.IO.File.ReadAllBytes(path); }
        catch (System.Exception) { throw fileError("cannot read `" + path + "`", line); }
        string s;
        try { s = new System.Text.UTF8Encoding(false, true).GetString(data); }
        catch (System.ArgumentException) { s = null; }
        if (s == null || s.IndexOf('\0') >= 0) throw fileError("`" + path + "` does not hold text", line);
        return s;
    }

    static object put(string name, object[] args, bool append, int line)
    {
        string[] p = paths(name, args, 2, line);
        try
        {
            using var f = new System.IO.FileStream(p[0], append ? System.IO.FileMode.Append : System.IO.FileMode.Create);
            var bytes = new System.Text.UTF8Encoding(false).GetBytes(p[1]);
            f.Write(bytes, 0, bytes.Length);
        }
        catch (System.Exception) { throw fileError("cannot write `" + p[0] + "`", line); }
        return null;
    }

    public static object b_files_write(object[] args, int line) => put("write", args, false, line);

    public static object b_files_read_bytes(object[] args, int line)
    {
        string path = paths("read_bytes", args, 1, line)[0];
        string where = at(path);
        if (where == "nothing") throw fileError("there is no file `" + path + "`", line);
        if (where == "other") throw fileError("cannot read `" + path + "`", line);
        byte[] data;
        try { data = System.IO.File.ReadAllBytes(path); }
        catch (System.Exception) { throw fileError("cannot read `" + path + "`", line); }
        var items = new System.Collections.Generic.List<object>(data.Length);
        foreach (byte b in data) items.Add((long)b);
        return new ZList(items);
    }

    public static object b_files_write_bytes(object[] args, int line)
    {
        arity("write_bytes", args, 2, 2, line);
        string path = text("write_bytes", args[0], line);
        if (args[1] is not ZList list) throw wrongType("write_bytes", "a list[u8]", args[1], line);
        var data = new byte[list.items.Count];
        for (int i = 0; i < data.Length; i++)
        {
            if (list.items[i] is not long n) throw wrongType("write_bytes", "a list[u8]", list.items[i], line);
            if (n < 0 || n > 255) throw raiseError("ValueError", n + " is not a byte: a byte is a number from 0 to 255", line);
            data[i] = (byte)n;
        }
        try { System.IO.File.WriteAllBytes(path, data); }
        catch (System.Exception) { throw fileError("cannot write `" + path + "`", line); }
        return null;
    }

    public static object b_files_append(object[] args, int line) => put("append", args, true, line);

    public static object b_files_exists(object[] args, int line) => at(paths("exists", args, 1, line)[0]) == "file";

    public static object b_files_remove(object[] args, int line)
    {
        string path = paths("remove", args, 1, line)[0];
        string where = at(path);
        if (where == "nothing") throw fileError("there is no file `" + path + "`", line);
        if (where == "file")
        {
            try { System.IO.File.Delete(path); return null; }
            catch (System.Exception) { }
        }
        throw fileError("cannot remove `" + path + "`", line);
    }

    // `files.list(folder)`: the names in it, sorted by the numbers of their
    // characters, as `zeno run` sorts them. .NET's ordinal order goes by
    // UTF-16, which puts some characters in another order.
    static int byCharacters(string a, string b)
    {
        int i = 0, j = 0;
        while (i < a.Length && j < b.Length)
        {
            int x = char.IsSurrogatePair(a, i) ? char.ConvertToUtf32(a, i) : a[i];
            int y = char.IsSurrogatePair(b, j) ? char.ConvertToUtf32(b, j) : b[j];
            if (x != y) return x.CompareTo(y);
            i += x > 0xFFFF ? 2 : 1;
            j += y > 0xFFFF ? 2 : 1;
        }
        return (a.Length - i).CompareTo(b.Length - j);
    }

    public static object b_files_list(object[] args, int line)
    {
        string folder = paths("list", args, 1, line)[0];
        var names = new System.Collections.Generic.List<object>();
        if (folder.Length > 0 && System.IO.Directory.Exists(folder))
        {
            try
            {
                foreach (string entry in System.IO.Directory.EnumerateFileSystemEntries(folder))
                    names.Add(System.IO.Path.GetFileName(entry));
            }
            catch (System.Exception) { throw fileError("cannot list the folder `" + folder + "`", line); }
            names.Sort((a, b) => byCharacters((string)a, (string)b));
            return new ZList(names);
        }
        if (at(folder) == "nothing") throw fileError("there is no folder `" + folder + "`", line);
        throw fileError("cannot list the folder `" + folder + "`", line);
    }

    // `files.make_folder(path)`: it worked if there is a folder there at the end.
    public static object b_files_make_folder(object[] args, int line)
    {
        string path = paths("make_folder", args, 1, line)[0];
        if (path.Length > 0)
        {
            try { System.IO.Directory.CreateDirectory(path); }
            catch (System.Exception) { }
            if (System.IO.Directory.Exists(path)) return null;
        }
        throw fileError("cannot make the folder `" + path + "`", line);
    }

    // What a `files.Reader` and a `files.Writer` are made of (decision
    // 59.6). A file's number is its place in `openFiles`, plus one; a
    // closed file leaves its place empty. Files are read as bytes.
    static readonly System.Collections.Generic.List<System.IO.FileStream> openFiles = new System.Collections.Generic.List<System.IO.FileStream>();

    static System.IO.FileStream handle(string name, object[] args, int line)
    {
        if (args[0] is not long number) throw wrongType(name, "an int", args[0], line);
        var file = number >= 1 && number <= openFiles.Count ? openFiles[(int)(number - 1)] : null;
        if (file == null) throw fatal("there is no open file numbered " + number, line);
        return file;
    }

    public static object b_files_handle_open(object[] args, int line)
    {
        arity("handle_open", args, 2, 2, line);
        string path = text("handle_open", args[0], line);
        long how = args[1] is long n ? n : 0;
        // Shared both ways, so that a file can be read while it is written,
        // as on every other engine (59.6).
        System.IO.FileStream file;
        if (how == 0)
        {
            string where = at(path);
            if (where == "nothing") throw fileError("there is no file `" + path + "`", line);
            if (where == "other") throw fileError("cannot read `" + path + "`", line);
            try { file = new System.IO.FileStream(path, System.IO.FileMode.Open, System.IO.FileAccess.Read, System.IO.FileShare.ReadWrite); }
            catch (System.Exception) { throw fileError("cannot read `" + path + "`", line); }
        }
        else
        {
            try { file = new System.IO.FileStream(path, how == 2 ? System.IO.FileMode.Append : System.IO.FileMode.Create, System.IO.FileAccess.Write, System.IO.FileShare.ReadWrite); }
            catch (System.Exception) { throw fileError("cannot write `" + path + "`", line); }
        }
        int place = openFiles.IndexOf(null);
        if (place < 0)
        {
            openFiles.Add(file);
            return (long)openFiles.Count;
        }
        openFiles[place] = file;
        return (long)place + 1;
    }

    // The next line without its line end (a `\r` before the `\n` goes
    // with it), or none at the end.
    public static object b_files_handle_line(object[] args, int line)
    {
        arity("handle_line", args, 2, 2, line);
        string path = text("handle_line", args[1], line);
        var file = handle("handle_line", args, line);
        if (!file.CanRead) throw fileError("cannot read `" + path + "`", line);
        var bytes = new System.IO.MemoryStream();
        bool any = false, ended = false;
        try
        {
            int b;
            while ((b = file.ReadByte()) >= 0)
            {
                any = true;
                if (b == '\n') { ended = true; break; }
                bytes.WriteByte((byte)b);
            }
        }
        catch (System.Exception) { throw fileError("cannot read `" + path + "`", line); }
        if (!any) return null;
        byte[] data = bytes.ToArray();
        int length = data.Length;
        if (ended && length > 0 && data[length - 1] == '\r') length--;
        string s;
        try { s = new System.Text.UTF8Encoding(false, true).GetString(data, 0, length); }
        catch (System.ArgumentException) { s = null; }
        if (s == null || s.IndexOf('\0') >= 0) throw fileError("`" + path + "` does not hold text", line);
        return s;
    }

    // Up to `count` bytes, fewer at the end, none after it.
    public static object b_files_handle_bytes(object[] args, int line)
    {
        arity("handle_bytes", args, 3, 3, line);
        string path = text("handle_bytes", args[1], line);
        long count = args[2] is long n ? System.Math.Max(n, 0) : 0;
        var file = handle("handle_bytes", args, line);
        if (!file.CanRead) throw fileError("cannot read `" + path + "`", line);
        var data = new byte[(int)System.Math.Min(count, int.MaxValue - 64)];
        int got = 0;
        try
        {
            while (got < data.Length)
            {
                int n2 = file.Read(data, got, data.Length - got);
                if (n2 <= 0) break;
                got += n2;
            }
        }
        catch (System.Exception) { throw fileError("cannot read `" + path + "`", line); }
        var items = new System.Collections.Generic.List<object>(got);
        for (int i = 0; i < got; i++) items.Add((long)data[i]);
        return new ZList(items);
    }

    // Every byte is handed to the system before this gives back, so that
    // a full disk is an error at the write that met it.
    static object handlePut(string name, object[] args, byte[] data, string path, int line)
    {
        var file = handle(name, args, line);
        if (!file.CanWrite) throw fileError("cannot write `" + path + "`", line);
        try
        {
            file.Write(data, 0, data.Length);
            file.Flush();
        }
        catch (System.Exception) { throw fileError("cannot write `" + path + "`", line); }
        return null;
    }

    public static object b_files_handle_write(object[] args, int line)
    {
        arity("handle_write", args, 3, 3, line);
        string path = text("handle_write", args[1], line);
        string s = text("handle_write", args[2], line);
        return handlePut("handle_write", args, new System.Text.UTF8Encoding(false).GetBytes(s), path, line);
    }

    public static object b_files_handle_write_bytes(object[] args, int line)
    {
        arity("handle_write_bytes", args, 3, 3, line);
        string path = text("handle_write_bytes", args[1], line);
        if (args[2] is not ZList list) throw wrongType("handle_write_bytes", "a list[u8]", args[2], line);
        var data = new byte[list.items.Count];
        for (int i = 0; i < data.Length; i++)
        {
            if (list.items[i] is not long n) throw wrongType("handle_write_bytes", "a list[u8]", list.items[i], line);
            if (n < 0 || n > 255) throw raiseError("ValueError", n + " is not a byte: a byte is a number from 0 to 255", line);
            data[i] = (byte)n;
        }
        return handlePut("handle_write_bytes", args, data, path, line);
    }

    // The file is closed, and its number free.
    public static object b_files_handle_close(object[] args, int line)
    {
        arity("handle_close", args, 1, 1, line);
        var file = handle("handle_close", args, line);
        openFiles[(int)((long)args[0] - 1)] = null;
        try { file.Dispose(); }
        catch (System.Exception) { }
        return null;
    }

    static string[] arguments = new string[0];

    // `program.exit(code)`: what was printed goes out, and the program
    // ends with `code`.
    public static object b_program_exit(object[] args, int line)
    {
        arity("exit", args, 1, 1, line);
        long code = wholeArg("exit", args[0], line);
        if (code < 0 || code > 255)
        {
            throw raiseError("ValueError", "a program ends with a number from 0 to 255, not " + code, line);
        }
        flush();
        System.Console.Error.Flush();
        System.Environment.Exit((int)code);
        return null;
    }

    // `program.environment(name)`: the text, or none. A name with `=` or
    // a zero byte in it is in no environment.
    public static object b_program_environment(object[] args, int line)
    {
        arity("environment", args, 1, 1, line);
        string name = text("environment", args[0], line);
        if (name.Length == 0 || name.IndexOf('=') >= 0 || name.IndexOf('\0') >= 0) return null;
        return System.Environment.GetEnvironmentVariable(name);
    }

    // `program.warn(text)`: one line on the error stream, after what was printed.
    public static object b_program_warn(object[] args, int line)
    {
        arity("warn", args, 1, 1, line);
        string said = text("warn", args[0], line);
        flush();
        System.Console.Error.Write(said + "\n");
        System.Console.Error.Flush();
        return null;
    }

    public static object b_program_arguments(object[] args, int line)
    {
        arity("arguments", args, 0, 0, line);
        return new ZList(new System.Collections.Generic.List<object>(arguments));
    }

    public static object b_json_parse(object[] args, int line)
    {
        arity("parse", args, 1, 1, line);
        string s = text("parse", args[0], line);
        object v = jsonParse(s);
        if (v == NOT_JSON)
        {
            int a = 0;
            while (a < s.Length && " \t\n\r".IndexOf(s[a]) >= 0) a++;
            string start = s.Substring(a);
            string shown = textLength(start) > 30 ? sub(start, 0, 30) + "..." : start;
            throw raiseError("ValueError", "this text is not JSON: `" + shown + "`", line);
        }
        return v;
    }

    // `json.parse(text, Class)`, which the checker writes `json..fit(text,
    // SHAPE, Class, ...)` (decision 97): what `json.parse(text)` gives,
    // fitted to the class, as SHAPE says the class is.
    sealed class Shape
    {
        public string w, name;
        public long least, most;
        public int n;
        public Shape inner;
    }

    sealed class JsonFit
    {
        readonly string[] words;
        int at = 0;
        public readonly System.Collections.Generic.List<string> names = new();
        readonly System.Collections.Generic.List<string[]> fields = new();
        readonly System.Collections.Generic.List<bool[]> given = new();
        readonly System.Collections.Generic.List<Shape[]> shapes = new();
        readonly object[] classes;
        readonly int line;

        public JsonFit(string said, object[] classes, int line)
        {
            words = said.Split(' ');
            this.classes = classes;
            this.line = line;
            while (at < words.Length)
            {
                names.Add(words[at]);
                int count = int.Parse(words[at + 1], C);
                at += 2;
                var f = new string[count];
                var g = new bool[count];
                var s = new Shape[count];
                for (int i = 0; i < count; i++)
                {
                    f[i] = words[at];
                    g[i] = words[at + 1] == "d";
                    at += 2;
                    s[i] = shape();
                }
                fields.Add(f);
                given.Add(g);
                shapes.Add(s);
            }
        }

        Shape shape()
        {
            var s = new Shape { w = words[at++] };
            switch (s.w)
            {
                case "sized": s.name = words[at]; s.least = long.Parse(words[at + 1], C); s.most = long.Parse(words[at + 2], C); at += 3; break;
                case "none": case "list": case "dict": s.inner = shape(); break;
                case "fixed": s.n = int.Parse(words[at++], C); s.inner = shape(); break;
                case "class": s.n = int.Parse(words[at++], C); break;
            }
            return s;
        }

        public static string kind(object v)
        {
            switch (v)
            {
                case string: return "text";
                case ZList: return "a list";
                case ZDict: return "an object";
                case null: return "null";
                case bool b: return b ? "true" : "false";
            }
            return show(v);
        }

        static string word(Shape s)
        {
            switch (s.w)
            {
                case "sized": return (s.name.StartsWith("i", System.StringComparison.Ordinal) ? "an " : "a ") + s.name;
                case "fixed": return "a list of " + s.n.ToString(C);
                case "none": return word(s.inner);
                case "int": return "an int";
                case "float": return "a float";
                case "f32": return "an f32";
                case "bool": return "a bool";
                case "str": return "text";
                case "list": return "a list";
            }
            return "an object";
        }

        System.Exception wrong(string what, Shape s, object v) =>
            raiseError("ValueError", what + " should be " + word(s) + ", and the JSON has " + kind(v), line);

        string taken(string what, string v)
        {
            if (v.IndexOf('\0') >= 0) throw raiseError("ValueError", what + " should be text, and the JSON has text with a zero in it", line);
            return v;
        }

        public object objectOf(int k, ZDict d)
        {
            string name = names[k];
            string[] f = fields[k];
            var values = new object[f.Length];
            var cls = (ZClass)classes[k];
            for (int i = 0; i < f.Length; i++)
            {
                Shape s = shapes[k][i];
                if (d.map.TryGetValue(f[i], out object found))
                    values[i] = fit(s.w == "none" ? s.inner : s, found, "`" + f[i] + "` of " + name, f[i], name);
                else if (given[k][i])
                    values[i] = ((Func)cls.defaults[i]).body(NO_VALUES);
                else if (s.w == "none")
                    values[i] = null;
                else
                    throw raiseError("ValueError", "the JSON has no `" + f[i] + "`, which " + name + " needs", line);
            }
            return new Instance(cls, values);
        }

        object fit(Shape s, object v, string what, string field, string name)
        {
            switch (s.w)
            {
                case "int":
                case "sized":
                    if (v is not long n || (s.w == "sized" && (n < s.least || n > s.most))) throw wrong(what, s, v);
                    return n;
                case "float":
                case "f32":
                    {
                        double x;
                        if (v is long whole) x = whole;
                        else if (v is double d) x = d;
                        else throw wrong(what, s, v);
                        if (double.IsInfinity(x) || (s.w == "f32" && System.Math.Abs(x) >= 3.4028235677973366e38)) throw wrong(what, s, v);
                        if (x == 0.0) x = 0.0;
                        if (s.w == "float") return x;
                        return (float)x;
                    }
                case "bool":
                    if (v is not bool) throw wrong(what, s, v);
                    return v;
                case "str":
                    if (v is not string t) throw wrong(what, s, v);
                    return taken(what, t);
                case "none":
                    return v == null ? null : fit(s.inner, v, what, field, name);
                case "class":
                    if (v is not ZDict members) throw wrong(what, s, v);
                    return objectOf(s.n, members);
                case "dict":
                    {
                        if (v is not ZDict d) throw wrong(what, s, v);
                        var out_ = new ZDict();
                        foreach (var key in d.keys)
                        {
                            taken("a name in `" + field + "` of " + name, (string)key);
                            out_.Set(key, fit(s.inner, d.map[key], "a member of `" + field + "` of " + name, field, name));
                        }
                        return out_;
                    }
            }
            if (v is not ZList l) throw wrong(what, s, v);
            if (s.w == "fixed" && l.items.Count != s.n)
                throw raiseError("ValueError", what + " should be a list of " + s.n.ToString(C) + ", and the JSON has a list of " + l.items.Count.ToString(C), line);
            var items = new System.Collections.Generic.List<object>();
            foreach (var item in l.items) items.Add(fit(s.inner, item, "an item of `" + field + "` of " + name, field, name));
            return new ZList(items);
        }
    }

    public static object b_json__fit(object[] args, int line)
    {
        string s = (string)args[0];
        var f = new JsonFit((string)args[1], args[2..], line);
        object v;
        try
        {
            v = jsonParse(s, 32);
        }
        catch (TooDeep)
        {
            throw raiseError("ValueError", "the JSON is nested deeper than 32", line);
        }
        if (v == NOT_JSON)
        {
            int a = 0;
            while (a < s.Length && " \t\n\r".IndexOf(s[a]) >= 0) a++;
            string start = s.Substring(a);
            string shown = textLength(start) > 30 ? sub(start, 0, 30) + "..." : start;
            throw raiseError("ValueError", "this text is not JSON: `" + shown + "`", line);
        }
        if (v is not ZDict top)
        {
            string name = f.names[0];
            throw raiseError("ValueError", ("AEIOUaeiou".IndexOf(name[0]) >= 0 ? "an " : "a ") + name + " is read from an object, and the JSON is " + JsonFit.kind(v), line);
        }
        return f.objectOf(0, top);
    }

    public static object b_json_write(object[] args, int line)
    {
        arity("write", args, 1, 1, line);
        return jsonWrite(args[0], line);
    }

    static BuiltinBody sized(string name, bool wrap)
    {
        var w = WIDTHS[name];
        string article = w.signed ? "an" : "a";
        if (!wrap)
        {
            return (args, line) =>
            {
                arity(name, args, 1, 1, line);
                long n = args[0] is long x ? x : throw wrongType(name, "a whole number", args[0], line);
                if (n < w.lo || n > w.hi) throw raiseError("OverflowError", n + " does not fit in " + article + " " + name + " (" + w.lo + " to " + w.hi + ")", line);
                return n;
            };
        }
        return (args, line) =>
        {
            arity(name + ".wrap", args, 1, 1, line);
            long n = args[0] is long x ? x : throw wrongType(name + ".wrap", "a whole number", args[0], line);
            long low = n & ((1L << w.bits) - 1);
            return w.signed && low > w.hi ? low - (1L << w.bits) : low;
        };
    }

    static readonly string[] ERROR_KINDS = { "Error", "ValueError", "IndexError", "KeyError", "ZeroDivisionError", "OverflowError", "FileError" };

    public static object b_Error(object[] args, int line) => newError("Error", args, line);
    public static object b_ValueError(object[] args, int line) => newError("ValueError", args, line);
    public static object b_IndexError(object[] args, int line) => newError("IndexError", args, line);
    public static object b_KeyError(object[] args, int line) => newError("KeyError", args, line);
    public static object b_ZeroDivisionError(object[] args, int line) => newError("ZeroDivisionError", args, line);
    public static object b_OverflowError(object[] args, int line) => newError("OverflowError", args, line);
    public static object b_FileError(object[] args, int line) => newError("FileError", args, line);

    static readonly System.Collections.Generic.Dictionary<string, BuiltinBody> BUILTINS = MakeBuiltins();

    static System.Collections.Generic.Dictionary<string, BuiltinBody> MakeBuiltins()
    {
        var b = new System.Collections.Generic.Dictionary<string, BuiltinBody>
        {
            ["print"] = b_print, ["input"] = b_input, ["len"] = b_len, ["range"] = b_range, ["int"] = b_int,
            ["float"] = b_float, ["f32"] = b_f32, ["u64"] = b_u64, ["u64..of"] = b_u64__of, ["str..from_bytes"] = b_str__from_bytes, ["int..base"] = b_int__base, ["int..read"] = b_int__read, ["float..read"] = b_float__read, ["f32..bits"] = b_f32__bits, ["f32..from_bits"] = b_f32__from_bits, ["float..bits"] = b_float__bits, ["float..from_bits"] = b_float__from_bits, ["u64..add"] = b_u64__add, ["u64..sub"] = b_u64__sub, ["u64..mul"] = b_u64__mul, ["u64..shl"] = b_u64__shl, ["str"] = b_str, ["abs"] = b_abs, ["min"] = b_min, ["max"] = b_max, ["sum"] = b_sum,
            ["char"] = b_char, ["allocate"] = b_allocate, ["free"] = b_free,
            ["math.sqrt"] = b_math_sqrt, ["math.floor"] = b_math_floor, ["math.ceil"] = b_math_ceil,
            ["math.round"] = b_math_round, ["math.sin"] = b_math_sin, ["math.cos"] = b_math_cos, ["math.tan"] = b_math_tan,
            ["math.asin"] = b_math_asin, ["math.acos"] = b_math_acos, ["math.atan"] = b_math_atan, ["math.atan2"] = b_math_atan2,
            ["math.exp"] = b_math_exp, ["math.finite"] = b_math_finite, ["math.isqrt"] = b_math_isqrt, ["math.log"] = b_math_log, ["math.log2"] = b_math_log2, ["math.log10"] = b_math_log10,
            ["time.sleep"] = b_time_sleep, ["time.now"] = b_time_now, ["time.wall"] = b_time_wall,
            ["files.read"] = b_files_read, ["files.write"] = b_files_write, ["files.read_bytes"] = b_files_read_bytes, ["files.write_bytes"] = b_files_write_bytes, ["files.append"] = b_files_append,
            ["files.exists"] = b_files_exists, ["files.remove"] = b_files_remove, ["files.list"] = b_files_list, ["files.make_folder"] = b_files_make_folder,
            ["files.handle_open"] = b_files_handle_open, ["files.handle_line"] = b_files_handle_line, ["files.handle_bytes"] = b_files_handle_bytes,
            ["files.handle_write"] = b_files_handle_write, ["files.handle_write_bytes"] = b_files_handle_write_bytes, ["files.handle_close"] = b_files_handle_close,
            ["program.arguments"] = b_program_arguments, ["program.exit"] = b_program_exit, ["program.environment"] = b_program_environment, ["program.warn"] = b_program_warn, ["json.parse"] = b_json_parse, ["json.write"] = b_json_write, ["json..fit"] = b_json__fit,
        };
        foreach (var name in WIDTHS.Keys)
        {
            b[name] = sized(name, false);
            b[name + ".wrap"] = sized(name, true);
        }
        foreach (var kind in ERROR_KINDS) b[kind] = (args, line) => newError(kind, args, line);
        return b;
    }

    public static object call_builtin(string name, object[] args, int line)
    {
        if (!BUILTINS.TryGetValue(name, out var f)) throw fatal("there is no `" + name + "` in a program built for C#", line);
        return f(args, line);
    }

    static readonly System.Collections.Generic.Dictionary<string, object> BUILTIN_VALUES = new();

    // Something that comes with Zeno, as a value: `print`, `math.pi`.
    public static object builtin(string name, int line)
    {
        if (name == "math.pi") return System.Math.PI;
        if (name == "math.e") return System.Math.E;
        if (System.Array.IndexOf(ERROR_KINDS, name) >= 0) return new ErrorType(name);
        if (BUILTIN_VALUES.TryGetValue(name, out var known)) return known;
        int dot = name.IndexOf('.');
        if (!BUILTINS.TryGetValue(name, out var body))
        {
            if (dot >= 0) throw fatal("module `" + name.Substring(0, dot) + "` has no `" + name.Substring(dot + 1) + "`", line);
            throw fatal("`" + name + "` is not defined", line);
        }
        var v = new Func(dot >= 0 ? name.Substring(dot + 1) : name, new string[0], new bool[0], null, name, body);
        BUILTIN_VALUES[name] = v;
        return v;
    }

    public static object module(string name) => new Module(name);

    // ------------------------------------------------------- The program

    // Run the program, and say what stopped it if something did.
    public static void start(string[] files, string[] args, System.Func<object> main)
    {
        arguments = args;
        int status = 0;
        var thread = new System.Threading.Thread(() =>
        {
            try
            {
                main();
                flush();
            }
            catch (Raise e)
            {
                flush();
                System.Console.Error.Write("error: uncaught " + shownName(e.value.kind) + ": " + show(e.value) + "\n" + where(files, e.line) + "\n");
                status = 1;
            }
            catch (Fatal e)
            {
                flush();
                System.Console.Error.Write("error: " + e.text + "\n" + where(files, e.line) + "\n");
                status = 1;
            }
        }, 256 * 1024 * 1024);
        thread.Start();
        thread.Join();
        System.Console.Error.Flush();
        System.Environment.Exit(status);
    }

    static string where(string[] files, int line)
    {
        int index = line / LINES_A_FILE;
        string file = index < files.Length ? files[index] : files[0];
        return " --> " + file + ":" + (line % LINES_A_FILE);
    }
}
