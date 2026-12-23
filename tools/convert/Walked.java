// kept: 1
// A for over an array the loop changes is kept (156.19; audit convert-js-java-2).
public class Walked {
    public static void main(String[] args) {
        int[] a = {1, 2, 3, 4};
        int i = 0;
        for (int v : a) {
            if (i + 1 < a.length) a[i + 1] += v;
            i++;
        }
        int sum = 0;
        for (int v : a) sum += v;
        System.out.println(sum);
    }
}
