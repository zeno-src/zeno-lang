// kept: 2
// A `var` inside a loop at the top of the file is the file's own variable.
var best = 0;
for (const x of [3, 9, 4]) {
  if (x > best) { var best = x; }
}
console.log(best);
