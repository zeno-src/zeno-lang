// kept: 0
// Integer.parseInt takes digits only, within an int (audit convert-js-java-16).
public class ParseInt {
    public static void main(String[] args) {
        System.out.println(Integer.parseInt("42") + 1);
        System.out.println(Integer.parseInt("-7"));
        System.out.println(Long.parseLong("99999999999"));
        try {
            System.out.println(Integer.parseInt("99999999999"));
        } catch (NumberFormatException e) {
            System.out.println("too big");
        }
        try {
            System.out.println(Integer.parseInt("1_000"));
        } catch (NumberFormatException e) {
            System.out.println("not a number");
        }
    }
}
