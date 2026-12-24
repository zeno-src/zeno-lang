// kept: 1
// process.exitCode set in kept code is the program's status (audit convert-js-java-20).
function check(v) {
    if (v > 3) {
        console.log("bad");
        process.exitCode = 1;
    }
}
check(5);
