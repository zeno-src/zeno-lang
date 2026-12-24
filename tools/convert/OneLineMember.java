// kept: 1
// A method on the line of the class header is cut at its own columns (audit convert-new-2).
public class OneLineMember { static int half(int n) { if (n < 0) throw new RuntimeException("no"); return n / 2; }
    public static void main(String[] args) { System.out.println(half(8)); }
}
