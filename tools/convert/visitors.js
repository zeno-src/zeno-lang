// kept: 0
// JavaScript's `Set`: written with the module `sets` of Zeno.

function uniqueWords(text) {
  const seen = new Set();
  for (const w of text.split(" ")) {
    seen.add(w);
  }
  return seen;
}

function inBoth(a, b) {
  const out = [];
  for (const x of a) {
    if (b.has(x)) {
      out.push(x);
    }
  }
  return out;
}

const words = uniqueWords("red green red blue green");
console.log(words.size, words.has("red"), !words.has("pink"));
for (const w of words) {
  console.log(w);
}
const ids = new Set([3, 1, 3, 2]);
ids.delete(1);
ids.delete(9);
ids.add(7);
let total = 0;
for (const id of ids) {
  total += id;
}
console.log(ids.size, total);
const more = new Set([2, 5, 7]);
console.log(inBoth(ids, more).join(" "));
const listed = Array.from(more);
console.log(listed.length, [...ids].length);
const seenNames = new Set();
if (seenNames.size === 0) {
  console.log("none yet");
}
seenNames.add("ada");
console.log(seenNames.has("ada"));
seenNames.clear();
console.log(seenNames.size, seenNames.has("ada"));
