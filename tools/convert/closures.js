// kept: 2
// What Zeno does not write is kept as JavaScript and called.
const path = require("path");

function counter() {
    let count = 0;
    return () => {
        count += 1;
        return count;
    };
}

const next = counter();
next();
console.log(next());

const words = "one two three".match(/\w+/g);
console.log(words.length);

console.log(path.basename("/a/b/c.txt"));

function total(list) {
    let sum = 0;
    for (const n of list) {
        sum += n;
    }
    return sum;
}

console.log(total([1, 2, 3]));
