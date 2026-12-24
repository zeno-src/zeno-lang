// kept: 2
// A template literal over two lines in a kept statement keeps its spaces (audit convert-js-java-15).
const o = { a: 1 };
console.log(`first
second ${JSON.stringify(o)}`);
