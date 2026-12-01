// kept: 0
// switch, do-while, break and continue, and errors.

function kind(n) {
    switch (n % 3) {
        case 0:
            return "fizz";
        case 1:
            return "one";
        default:
            return "other";
    }
}

for (let i = 0; i < 5; i++) {
    if (i === 3) {
        continue;
    }
    console.log(i, kind(i));
}

let n = 0;
do {
    n += 2;
} while (n < 7);
console.log("n", n);

let found = -1;
const list = [4, 8, 15, 16, 23, 42];
for (let i = 0; i < list.length; i++) {
    if (list[i] > 15) {
        found = i;
        break;
    }
}
console.log("found", found);

function half(x) {
    if (x % 2 !== 0) {
        throw new Error(`${x} is odd`);
    }
    return x / 2;
}

try {
    console.log(half(10));
    console.log(half(7));
} catch (e) {
    console.log("caught:", e.message);
}

let count = 10;
while (true) {
    count -= 3;
    if (count < 0) {
        break;
    }
}
console.log(count);
const ok = count < 0 ? "below" : "above";
console.log(ok);
