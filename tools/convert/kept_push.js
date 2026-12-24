// kept: 4
// A kept function that changes the array it is given keeps the array with it (decisions 156.18; audit convert-js-java-1).
function addAll(list, more) { list.push(...more); }
const names = ["a"];
addAll(names, ["b", "c"]);
console.log(names.length);
