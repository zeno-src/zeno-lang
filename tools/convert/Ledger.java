// kept: 0
import java.util.ArrayList;
import java.util.List;

// A ledger: entries read with `try`, summed with a stream, and
// written as money.
public class Ledger {
    static List<Long> entries = new ArrayList<>();

    static long parse(String text) {
        try {
            return Long.parseLong(text.trim());
        } catch (NumberFormatException e) {
            return 0;
        }
    }

    static void record(String text) {
        entries.add(parse(text));
    }

    static long total() {
        return entries.stream().mapToLong(Long::longValue).sum();
    }

    static String label(long cents) {
        String sign = cents < 0 ? "-" : "";
        long whole = Math.abs(cents) / 100;
        long part = Math.abs(cents) % 100;
        return sign + "$" + whole + "." + (part < 10 ? "0" : "") + part;
    }

    public static void main(String[] args) {
        String[] lines = {"1250", " 399 ", "oops", "-75", "10000"};
        for (String line : lines) {
            record(line);
        }
        System.out.println("parsed: " + parse("42"));
        System.out.println("total: " + label(total()));
        System.out.println("each: " + label(-5) + " " + label(1999));
    }
}
