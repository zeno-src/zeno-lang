// kept: 3
// for (var i ...) leaves i after the loop, at the top and in a function (156.20; audit convert-js-java-4).
for (var i = 0; i < 3; i++) {}
console.log(i);
function f() {
    var t = 1;
    for (var k = 0; k < 2; k++) { t += k; }
    return t + k;
}
console.log(f());
