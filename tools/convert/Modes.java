// kept: 1
// A charger's modes as a value `switch` (written as Zeno's `match`), and
// one whose cases hold a block (kept as Java).

public class Modes {
    static int limit(int mode) {
        return switch (mode) {
            case 0, 1 -> 500;
            case 2 -> 1500;
            case 3 -> 3000;
            default -> 0;
        };
    }

    static String name(String word) {
        String text = switch (word) {
            case "cc" -> "constant current";
            case "cv" -> "constant voltage";
            default -> "rest";
        };
        return text;
    }

    static int steps(int mode) {
        return switch (mode) {
            case 1 -> {
                int n = mode * 2;
                yield n + 1;
            }
            default -> 0;
        };
    }

    public static void main(String[] args) {
        int total = 0;
        for (int mode = 0; mode < 5; mode++) {
            total += limit(mode);
            System.out.println(mode + " " + limit(mode) + " " + steps(mode));
        }
        System.out.println(name("cc") + ", " + name("cv") + ", " + name("x"));
        System.out.println("total " + total + " " + (switch (total) { case 5500 -> "right"; default -> "wrong"; }));
    }
}
