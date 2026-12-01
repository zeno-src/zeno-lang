// kept: 1
// Counts the words of a text, and the share of each.

const text = "the cat saw the dog and the dog saw the cat";

function count(words) {
    const counts = new Map();
    for (const word of words) {
        counts.set(word, (counts.get(word) || 0) + 1);
    }
    return counts;
}

const words = text.split(" ");
const counts = count(words);
for (const [word, n] of counts) {
    const share = (100 * n) / words.length;
    console.log(`${word.padEnd(4)} ${n} ${share.toFixed(1)}%`);
}

function vowels(of) {
    return of.match(/[aeiou]/g).length;
}

console.log("vowels:", vowels(text));
