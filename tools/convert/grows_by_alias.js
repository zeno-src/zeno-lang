// kept: 1
// A counting loop over an array that grows under another name (audit convert-js-java-14).
function grow(a) {
    const b = a;
    let c = 0;
    for (let i = 0; i < a.length; i++) {
        if (b.length < 5) b.push(0);
        c++;
    }
    return c;
}
console.log(grow([1]));
