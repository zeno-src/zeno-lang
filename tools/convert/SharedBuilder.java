// kept: 1
// A builder given another builder shares it, so it stays Java (audit convert-js-java-12).
public class SharedBuilder {
    public static void main(String[] args) {
        StringBuilder a = new StringBuilder("x");
        StringBuilder b = a;
        b.append("y");
        System.out.println(a);
    }
}
