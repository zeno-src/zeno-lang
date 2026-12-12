// kept: 1
// A `char` field starts as zero, which a text of Zeno cannot hold: its
// piece stays Java. The rest is written as Zeno.
public class Letters {
    static char first;

    static String shout(String word) {
        return word.toUpperCase() + "!";
    }

    public static void main(String[] args) {
        System.out.println(shout("hey"));
        System.out.println(shout("you"));
    }
}
