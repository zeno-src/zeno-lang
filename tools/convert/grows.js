// kept: 2
// for ... of over an array the loop makes longer is kept (156.19; audit convert-js-java-2).
const q = [1];
for (const n of q) {
    if (n < 40) q.push(n * 3);
}
console.log(q.length);
