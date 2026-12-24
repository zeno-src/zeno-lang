// kept: 2
// A kept function's change to a file variable stays, beside an inner variable of that name (audit convert-js-java-29).
let mode = "off";
function set(xs) {
    mode = "on";
    for (const x of xs) {
        if (/z/.test(x)) {
            let mode = "z";
            console.log(mode);
        }
    }
}
set(["z"]);
console.log(mode);
