// kept: 0
// A grid of numbers, a walk over it, and shapes of an interface, one
// of two chosen by `? :` where the interface is said.
public class Grid {
    static final int SIZE = 5;

    static int[][] table(int size) {
        int[][] grid = new int[size][size];
        for (int r = 0; r < size; r++) {
            for (int c = 0; c < size; c++) {
                grid[r][c] = (r + 1) * (c + 1);
            }
        }
        return grid;
    }

    static int diagonal(int[][] grid) {
        int sum = 0;
        int i = 0;
        do {
            sum += grid[i][i];
            i++;
        } while (i < grid.length);
        return sum;
    }

    static String kind(char c) {
        switch (c) {
            case 'a': case 'e': case 'i': case 'o': case 'u':
                return "vowel";
            case ' ':
                return "space";
            default:
                return Character.isLetter(c) ? "consonant" : "other";
        }
    }

    static double area(String name, double size) {
        Shape shape = name.equals("circle") ? new Circle(size) : new Square(size);
        return shape.area();
    }

    public static void main(String[] args) {
        int[][] grid = table(SIZE);
        System.out.println("corner: " + grid[SIZE - 1][SIZE - 1] + ", diagonal: " + diagonal(grid));
        int[] row = grid[2];
        long product = 1;
        for (int value : row) {
            product *= value;
        }
        System.out.println("row 3 product: " + product);
        String counted = "";
        for (char c : "hi you!".toCharArray()) {
            counted += kind(c).charAt(0);
        }
        System.out.println(counted);
        System.out.printf("areas: %.4f %.1f%n", area("circle", 1.5), area("square", 2.0));
        int n = 1000;
        int digits = 0;
        while (n > 0) {
            n /= 10;
            digits++;
        }
        System.out.println("digits: " + digits + ", args: " + args.length);
    }
}

interface Shape {
    double area();
}

class Circle implements Shape {
    double radius;
    Circle(double radius) { this.radius = radius; }
    public double area() { return Math.PI * radius * radius; }
}

class Square implements Shape {
    double side;
    Square(double side) { this.side = side; }
    public double area() { return side * side; }
}
