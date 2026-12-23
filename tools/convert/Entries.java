// kept: 0
// A map gone through by its entries and by its values.
import java.util.*;

public class Entries {
    static int sum(LinkedHashMap<String, Integer> m) {
        int total = 0;
        for (int v : m.values()) {
            total += v;
        }
        return total;
    }

    public static void main(String[] args) {
        Map<String, Integer> stock = new LinkedHashMap<>();
        stock.put("bolts", 40);
        stock.put("nuts", 12);
        stock.put("washers", 7);
        for (Map.Entry<String, Integer> e : stock.entrySet()) {
            if (e.getValue() < 10) {
                System.out.println(e.getKey() + " low: " + e.getValue());
            } else {
                System.out.println(e.getKey() + ": " + e.getValue());
            }
        }
        LinkedHashMap<String, Integer> again = new LinkedHashMap<>();
        for (var entry : stock.entrySet()) {
            again.put(entry.getKey().toUpperCase(), entry.getValue() * 2);
        }
        System.out.println(sum(again));
    }
}
