// kept: 0
// Grades: averages, letters and a report, with numbers and texts.

function average(scores) {
  let total = 0
  for (const s of scores) {
    total += s
  }
  return total / scores.length
}

function letter(score) {
  if (score >= 90) {
    return "A"
  } else if (score >= 80) {
    return "B"
  } else if (score >= 70) {
    return "C"
  }
  return "F"
}

const names = ["ada", "grace", "linus"]
const scores = [[95, 88, 92], [72, 65, 80], [85, 91, 78]]

for (let i = 0; i < names.length; i++) {
  const avg = average(scores[i])
  const name = names[i]
  console.log(`${name.toUpperCase()}: ${avg.toFixed(1)} ${letter(avg)}`)
}

// The best of them.
let best = 0
let bestName = ""
for (let i = 0; i < names.length; i++) {
  const avg = average(scores[i])
  if (avg > best) {
    best = avg
    bestName = names[i]
  }
}
console.log("best:", bestName, Math.round(best))
console.log(Math.max(3, 7, 2), Math.floor(7 / 2), 7 % 3, -7 % 3, 2 ** 10)
console.log(10 / 4, 0.1 + 0.2, String(42) + "!", parseInt("17") * 2)
