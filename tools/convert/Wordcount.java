// kept: 0
// Java's split by a plain text, merge with Integer::sum, and a stream's sum.
import java.util.*;

public class Wordcount {
    static LinkedHashMap<String, Integer> count(String line) {
        LinkedHashMap<String, Integer> seen = new LinkedHashMap<>();
        for (String word : line.split(" ")) {
            seen.merge(word, 1, Integer::sum);
        }
        return seen;
    }

    public static void main(String[] args) {
        LinkedHashMap<String, Integer> seen = count("red green red blue red green");
        for (Map.Entry<String, Integer> e : seen.entrySet()) {
            System.out.println(e.getKey() + " " + e.getValue());
        }
        String[] parts = "a,b,,c,,".split(",");
        System.out.println(parts.length + " " + String.join("|", parts));
        System.out.println(",,".split(",").length + " " + "".split(",").length);
        List<Integer> nums = new ArrayList<>();
        nums.add(4);
        nums.add(5);
        nums.add(2000000000);
        nums.add(2000000000);
        System.out.println(nums.stream().mapToInt(Integer::intValue).sum());
        System.out.println(nums.stream().mapToLong(Integer::longValue).sum());
        List<Long> big = new ArrayList<>();
        big.add(3000000000L);
        big.add(1L);
        System.out.println(big.stream().mapToLong(Long::longValue).sum());
        Map<Character, Long> letters = new LinkedHashMap<>();
        for (char c : "hello".toCharArray()) {
            letters.merge(c, 1L, Long::sum);
        }
        System.out.println(letters.get('l'));
    }
}
