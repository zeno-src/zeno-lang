// kept: 1
import java.util.HashMap;
import java.util.Map;

// Counting words and letters. A `HashMap` gone through keeps the order of
// its hashes, which Zeno's dict does not, so that part is kept.
public class Words {
    static String text = "the quick brown fox jumps over the lazy dog the end";

    static int vowels(String word) {
        int found = 0;
        for (char c : word.toCharArray()) {
            if ("aeiou".indexOf(c) >= 0) {
                found++;
            }
        }
        return found;
    }

    static String capitalized(String word) {
        if (word.isEmpty()) {
            return word;
        }
        return Character.toUpperCase(word.charAt(0)) + word.substring(1);
    }

    static void counts(String line) {
        Map<String, Integer> seen = new HashMap<>();
        for (String word : line.split(" ")) {
            seen.merge(word, 1, Integer::sum);
        }
        for (Map.Entry<String, Integer> entry : seen.entrySet()) {
            if (entry.getValue() > 1) {
                System.out.println(entry.getKey() + " " + entry.getValue());
            }
        }
    }

    static String reversed(String word) {
        String out = "";
        for (int i = word.length() - 1; i >= 0; i--) {
            out += word.charAt(i);
        }
        return out;
    }

    public static void main(String[] args) {
        System.out.println(capitalized("hello") + " " + reversed("stressed"));
        System.out.println("vowels: " + vowels(text));
        int digits = 0;
        int upper = 0;
        for (char c : "Route 66 to LA".toCharArray()) {
            if (Character.isDigit(c)) {
                digits++;
            } else if (Character.isUpperCase(c)) {
                upper++;
            }
        }
        System.out.println(digits + " digits, " + upper + " capitals");
        counts(text);
        System.out.println(text.contains("fox") + " " + text.startsWith("the") + " " + text.indexOf("lazy"));
        System.out.println(text.replace("the", "a").trim());
    }
}
