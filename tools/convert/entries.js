// kept: 0
// `entries()` of an array, and a `Map` gone through, with two names.

const xs = ["a", "b", "c"];
for (const [i, x] of xs.entries()) {
  console.log(i, x);
}
const m = new Map();
m.set("k", 2);
m.set("j", 3);
for (const [k, v] of m) {
  console.log(k, v);
}
for (const [k, v] of m.entries()) {
  console.log(k + v);
}
