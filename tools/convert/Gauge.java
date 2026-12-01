// kept: 0
// A bar drawn a piece at a time: lines written in parts.
public class Gauge {
    static void bar(String name, int value, int width) {
        System.out.print(name + " [");
        for (int i = 0; i < width; i++) {
            System.out.print(i < value ? "#" : ".");
        }
        System.out.printf("] %3d%%%n", value * 100 / width);
    }

    public static void main(String[] args) {
        bar("disk", 7, 10);
        bar("cpu", 2, 10);
        for (int row = 1; row <= 3; row++) {
            for (int col = 1; col <= 4; col++) {
                System.out.print(row * col);
                if (col < 4) {
                    System.out.print("\t");
                }
            }
            System.out.println();
        }
        System.out.print("done");
    }
}
