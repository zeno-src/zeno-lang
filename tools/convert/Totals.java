// kept: 0
// Sums, products and a few hashes, the way Java works them out.
public class Totals {
    static final int LIMIT = 10;
    static int calls = 0;

    // A hash that goes round at 32 bits.
    static int hash(String text) {
        int h = 7;
        for (int i = 0; i < text.length(); i++) {
            h = h * 31 + text.charAt(i);
        }
        return h;
    }

    static long factorial(int n) {
        long result = 1;
        for (int i = 2; i <= n; i++) {
            result *= i;
        }
        return result;
    }

    static int collatz(int n) {
        calls++;
        int steps = 0;
        while (n != 1) {
            n = n % 2 == 0 ? n / 2 : 3 * n + 1;
            steps++;
        }
        return steps;
    }

    static String grade(int score) {
        switch (score / 10) {
            case 10:
            case 9:
                return "A";
            case 8:
                return "B";
            case 7:
                return "C";
            default:
                return "F";
        }
    }

    public static void main(String[] args) {
        int total = 0;
        for (int i = 1; i <= LIMIT; i++) {
            total += i * i;
        }
        System.out.println("sum of squares: " + total);
        System.out.println("hash: " + hash("hello, world"));
        System.out.println("20! = " + factorial(20));
        System.out.println("-7 / 2 = " + (-7 / 2) + ", -7 % 2 = " + (-7 % 2));
        int big = Integer.MAX_VALUE;
        System.out.println("max * 3 = " + big * 3);
        System.out.println("shifts: " + (1 << 33) + " " + (-16 >> 2) + " " + (-16 >>> 28));
        for (int n : new int[] {6, 7, 27}) {
            System.out.printf("collatz(%d) takes %d steps%n", n, collatz(n));
        }
        System.out.println("calls: " + calls);
        int[] scores = {95, 83, 71, 40, 100};
        StringBuilder grades = new StringBuilder();
        for (int score : scores) {
            grades.append(grade(score));
        }
        System.out.println("grades: " + grades.toString());
        char c = 'a';
        c += 2;
        System.out.println("letter: " + c + ", code " + (int) c);
        double average = total / (double) LIMIT;
        System.out.printf("average %.3f%n", average);
        System.out.println(String.format("%5d|%-5s|%05d", 42, "ab", 7));
        boolean even = total % 2 == 0;
        System.out.println(even ? "even" : "odd");
    }
}
