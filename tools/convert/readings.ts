// kept: 0
// Arrays, `Map`s and `Set`s of TypeScript's `number`.

function total(xs: number[]): number {
  let t = 0;
  for (const x of xs) {
    t += x;
  }
  return t;
}

function mean(xs: number[]): number {
  let t = 0;
  for (const x of xs) {
    t += x;
  }
  return t / xs.length;
}

function scale(xs: number[], k: number): number[] {
  return xs.map((x) => x * k);
}

function evens(xs: number[]): number[] {
  const out: number[] = [];
  for (const x of xs) {
    if (x % 2 === 0) {
      out.push(x);
    }
  }
  return out;
}

function seen(xs: number[]): Set<number> {
  const s = new Set<number>();
  for (const x of xs) {
    s.add(x);
  }
  return s;
}

const counts: number[] = [3, 4, 3, 8];
console.log(total(counts), evens(counts).join(" "));
console.log(scale(counts, 2).join(" "), scale([1, 3], 0.5).join(" "));
const unique = seen(counts);
console.log(unique.size, unique.has(8), unique.has(5));
const byRoom = new Map<string, number[]>();
byRoom.set("hall", [20.5, 21]);
byRoom.set("shed", [12, 13]);
for (const [room, temps] of byRoom) {
  console.log(room, mean(temps));
}
