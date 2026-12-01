// kept: 2
// A class with a base is kept, and the Zeno makes and uses its objects.

export class Animal {
    name: string;

    constructor(name: string) {
        this.name = name;
    }

    sound(): string {
        return "...";
    }
}

export class Dog extends Animal {
    sound(): string {
        return "woof";
    }
}

type Size = "small" | "large";

function sizeOf(weight: number): Size {
    return weight > 10 ? "large" : "small";
}

export function greet(who: string, times: number): string {
    let out = "";
    for (let i = 0; i < times; i++) {
        out += `hi ${who} `;
    }
    return out.trim();
}

const rex = new Dog("rex");
console.log(rex.name, rex.sound());
console.log(sizeOf(4), sizeOf(30));
console.log(greet("ann", 2));

const scores: Map<string, number> = new Map();
scores.set("ann", 3);
scores.set("bob", 5);
let best = "";
let top = -1;
for (const [name, score] of scores) {
    if (score > top) {
        top = score;
        best = name;
    }
}
console.log(best, top);
