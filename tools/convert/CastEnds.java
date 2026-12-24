// kept: 0
// (int) and (long) of a double past the type's ends (audit convert-js-java-22).
public class CastEnds {
    public static void main(String[] args) {
        double far = 3e9;
        System.out.println((int) far);
        System.out.println((int) -far);
        System.out.println((long) 1e30);
        System.out.println((int) 2.9 + (int) -2.9);
    }
}
