// kept: 0
// Java's sets: written with the module `sets` of Zeno.
import java.util.*;

public class Tags {
    static LinkedHashSet<String> unique(List<String> ws) {
        LinkedHashSet<String> seen = new LinkedHashSet<>();
        for (String w : ws) {
            seen.add(w);
        }
        return seen;
    }

    static int countIn(Set<Integer> a, List<Integer> xs) {
        int n = 0;
        for (int x : xs) {
            if (a.contains(x)) {
                n++;
            }
        }
        return n;
    }

    public static void main(String[] args) {
        List<String> ws = new ArrayList<>();
        ws.add("red");
        ws.add("green");
        ws.add("red");
        ws.add("blue");
        LinkedHashSet<String> words = unique(ws);
        System.out.println(words.size() + " " + words.contains("red") + " " + !words.contains("pink"));
        for (String w : words) {
            System.out.println(w);
        }
        List<Integer> nums = new ArrayList<>();
        nums.add(3);
        nums.add(1);
        nums.add(3);
        Set<Integer> ids = new HashSet<>(nums);
        ids.remove(1);
        ids.remove(9);
        ids.add(7);
        System.out.println(ids.size() + " " + countIn(ids, nums) + " " + ids.isEmpty());
        Set<Character> letters = new TreeSet<>();
        letters.add('b');
        System.out.println(letters.contains('b'));
        letters.clear();
        System.out.println(letters.size() + " " + letters.contains('b'));
    }
}
