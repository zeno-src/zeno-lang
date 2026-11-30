// kept: all
// A program with no `;` at all: JavaScript puts each one in where a line
// ends, and the converter must cut the file where it does.
const words = ["zeno", "of", "elea"]
const shout = (word) => word.toUpperCase()

let total = 0
for (const word of words)
  total += word.length

const loud = words
  .map(shout)
  .filter((word) => word.length > 2)

let count = 1
count
++count

function describe(n) {
  return n > 5
    ? "long"
    : "short"
}

if (require.main === module) {
  console.log(total, loud.join(" "), count)
  console.log(describe(total), `${total / 2}`)
  ;[1, 2].forEach((n) => console.log(n))
}
