// kept: 0
// An array filled by index, and charAt past the end (audit convert-js-java-9).
const fib = [];
fib[0] = 0;
fib[1] = 1;
for (let i = 2; i < 10; i++) {
    fib[i] = fib[i - 1] + fib[i - 2];
}
console.log(fib[9]);
const s = "abc";
console.log(s.charAt(5) === "");
