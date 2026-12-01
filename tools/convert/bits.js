// kept: 0
// Bits: and, or, shifts, and numbers written in hex.

const flags = 0x0f;
console.log(flags & 0x05, flags | 0x30, flags ^ 0xff);
console.log(1 << 4, 256 >> 2, -16 >> 2);
console.log(-1 >>> 28);
console.log(~5);

function popcount(x) {
    let count = 0;
    while (x !== 0) {
        count += x & 1;
        x = x >>> 1;
    }
    return count;
}

console.log(popcount(255), popcount(1023));
console.log((255).toString(16), (5).toString(2));
console.log(Math.imul(3, 4));
