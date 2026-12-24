// kept: 1
// A chain of append that reads its own builder stays Java (audit convert-js-java-13).
public class AppendReads {
    public static void main(String[] args) {
        StringBuilder sb = new StringBuilder("abc");
        sb.append("def").append(sb.length());
        sb.append("g").append("h");
        System.out.println(sb);
    }
}
