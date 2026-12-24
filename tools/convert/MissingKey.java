// kept: 1
// get of a Map gives null for a missing key (audit convert-js-java-21).
import java.util.*;
public class MissingKey {
    public static void main(String[] args) {
        Map<String, String> m = new HashMap<>();
        m.put("a", "x");
        String s = m.get("b");
        System.out.println("got " + s);
    }
}
