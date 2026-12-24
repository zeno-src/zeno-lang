// kept: 1
// A replacement held in a variable may hold $$ (audit convert-js-java-19).
function put(text, from, to) {
    return text.replace(from, to);
}
console.log(put("price 5", "5", "$$5"));
console.log("a-b".replace("-", "+"));
