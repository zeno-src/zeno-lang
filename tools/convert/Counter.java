// kept: all
// A class with `main` whose objects hold the count: the file is kept
// whole, and run as Java does.
public class Counter {
    private int count;

    void bump() {
        count++;
    }

    public static void main(String[] args) {
        Counter counter = new Counter();
        for (int i = 0; i < 5; i++) {
            counter.bump();
        }
        System.out.println("count: " + counter.count + ", words given: " + args.length);
    }
}
