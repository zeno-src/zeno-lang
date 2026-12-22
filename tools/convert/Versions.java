// kept: 0
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

// Versions of a charger's firmware, ordered by `compareTo`: a class
// that is `Comparable` is a class of Zeno that is `Ordered`.
public class Versions {
    static class Version implements Comparable<Version> {
        int major;
        int minor;

        Version(int major, int minor) {
            this.major = major;
            this.minor = minor;
        }

        public int compareTo(Version other) {
            if (major != other.major) {
                return major - other.major;
            }
            return minor - other.minor;
        }

        String text() {
            return major + "." + minor;
        }
    }

    public static void main(String[] args) {
        List<Version> seen = new ArrayList<>();
        seen.add(new Version(2, 1));
        seen.add(new Version(1, 10));
        seen.add(new Version(2, 0));
        seen.add(new Version(1, 9));
        Collections.sort(seen);
        for (Version v : seen) {
            System.out.println(v.text());
        }
        Version newest = seen.get(seen.size() - 1);
        Version wanted = new Version(2, 0);
        System.out.println(newest.compareTo(wanted) > 0);
        System.out.println(wanted.compareTo(new Version(2, 0)) == 0);
    }
}
