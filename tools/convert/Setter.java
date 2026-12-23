// kept: 5
// Main.name = name sets the static field, kept or written as Zeno (decisions 156.23; audit convert-js-java-28).
public class Setter {
    private static String name = "none";
    static int max = 3;

    static void setName(String name) {
        Setter.name = name;
    }

    static boolean above(int max) {
        return max > Setter.max;
    }

    public static void main(String[] args) {
        setName("ann");
        System.out.println(name + " " + above(5) + " " + above(2));
    }
}
