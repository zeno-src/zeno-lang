// kept: 0
// Java's try and catch, as Zeno's try and except.
public class Attempts {
    static long parse(String text) {
        try {
            return Long.parseLong(text.trim());
        } catch (NumberFormatException e) {
            return 0;
        }
    }

    static int safeDiv(int a, int b) {
        int q = -1;
        try {
            q = a / b;
        } catch (ArithmeticException e) {
            q = 0;
        }
        return q;
    }

    static int at(int[] xs, int i) {
        try {
            return xs[i];
        } catch (ArrayIndexOutOfBoundsException | NumberFormatException e) {
            return -1;
        }
    }

    public static void main(String[] args) {
        System.out.println(parse(" 42 ") + parse("oops") + parse("-7"));
        System.out.println(safeDiv(7, 2) + " " + safeDiv(1, 0));
        int[] xs = {5, 6};
        System.out.println(at(xs, 1) + " " + at(xs, 9) + " " + at(xs, -1));
        int total = 0;
        for (String s : new String[]{"1", "x", "3"}) {
            try {
                total += Integer.parseInt(s);
            } catch (Exception e) {
                continue;
            }
        }
        System.out.println(total);
    }
}
