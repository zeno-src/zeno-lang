// kept: 0
// Java's interfaces, and classes that implement them.
import java.util.*;

public class Figures {
    static double total(List<Shape> shapes) {
        double sum = 0.0;
        for (Shape s : shapes) {
            sum += s.area();
        }
        return sum;
    }

    static Shape pick(String name, double size) {
        if (name.equals("circle")) {
            return new Circle(size);
        }
        return new Square(size);
    }

    public static void main(String[] args) {
        List<Shape> shapes = new ArrayList<>();
        shapes.add(new Circle(1.0));
        shapes.add(new Square(2.0));
        shapes.add(pick("circle", 2.0));
        System.out.println(total(shapes));
        for (Shape s : shapes) {
            s.scale(2.0);
            System.out.println(s.name() + " " + s.area());
        }
        Shape one = new Square(3.0);
        System.out.println(one.area());
    }
}

interface Shape {
    double area();
    String name();
    void scale(double by);
}

class Circle implements Shape {
    double radius;
    Circle(double radius) { this.radius = radius; }
    public double area() { return 3.0 * radius * radius; }
    public String name() { return "circle"; }
    public void scale(double by) { radius = radius * by; }
}

class Square implements Shape {
    double side;
    Square(double side) { this.side = side; }
    public double area() { return side * side; }
    public String name() { return "square"; }
    public void scale(double by) { side = side * by; }
}

