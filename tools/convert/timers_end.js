// kept: 1
// What timers print after the last line is printed (156.21; audit convert-js-java-8).
console.log("now");
setTimeout(() => { console.log("later"); setTimeout(() => console.log("last"), 20); }, 30);
