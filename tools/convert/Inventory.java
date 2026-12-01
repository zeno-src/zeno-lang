// kept: 0
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

// Items in a store: a class of fields, a list of them, and a map of
// counts that keeps the order the keys came in.
public class Inventory {
    static List<Item> items = new ArrayList<>();

    static void add(String name, int count, double price) {
        items.add(new Item(name, count, price));
    }

    static double worth() {
        double total = 0;
        for (Item item : items) {
            total += item.worth();
        }
        return total;
    }

    public static void main(String[] args) {
        add("bolt", 120, 0.25);
        add("nut", 300, 0.1);
        add("gear", 4, 12.5);
        for (Item item : items) {
            System.out.println(item.toString());
        }
        System.out.printf("worth: %.2f%n", worth());
        Map<String, Integer> letters = new LinkedHashMap<>();
        for (Item item : items) {
            String first = item.name.substring(0, 1).toUpperCase();
            letters.put(first, letters.getOrDefault(first, 0) + item.count);
        }
        for (String key : letters.keySet()) {
            System.out.println(key + " -> " + letters.get(key));
        }
        Item gear = items.get(2);
        gear.restock(6);
        boolean low = gear.low();
        System.out.println(gear.name + " now " + gear.count + (low ? " (low)" : ""));
        System.out.println("names: " + String.join(", ", names()));
    }

    static List<String> names() {
        List<String> found = new ArrayList<>();
        for (int i = items.size() - 1; i >= 0; i--) {
            found.add(items.get(i).name);
        }
        return found;
    }
}

class Item {
    String name;
    int count;
    double price;
    int restocked = 0;

    Item(String name, int count, double price) {
        this.name = name;
        this.count = count;
        this.price = price;
    }

    double worth() {
        return count * price;
    }

    void restock(int more) {
        count += more;
        restocked++;
    }

    boolean low() {
        return count < 20;
    }

    public String toString() {
        return name + " x" + count + " at " + price;
    }
}
