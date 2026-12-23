// kept: 1
// var in a block is the whole function's (decisions 156.20; audit convert-js-java-4).
function sign(n) {
    var s = "plus";
    if (n < 0) {
        var s = "minus";
    }
    return s;
}
console.log(sign(-1));
