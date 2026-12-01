// kept: 0
// Interfaces, typed functions and a class with typed fields.

interface Point {
    x: number;
    y: number;
}

function distance(a: Point, b: Point): number {
    const dx = a.x - b.x;
    const dy = a.y - b.y;
    return Math.sqrt(dx * dx + dy * dy);
}

class Rect {
    width: number;
    height: number;

    constructor(width: number, height: number) {
        this.width = width;
        this.height = height;
    }

    area(): number {
        return this.width * this.height;
    }

    isSquare(): boolean {
        return this.width === this.height;
    }
}

const origin: Point = { x: 0, y: 0 };
const corner: Point = { x: 3, y: 4 };
console.log(distance(origin, corner));
console.log(distance(corner, { x: 6, y: 8 }));

const rects: Rect[] = [new Rect(2, 3), new Rect(4, 4)];
for (const r of rects) {
    console.log(r.area(), r.isSquare());
}

function describe(n: number): string {
    if (n < 0) {
        return "negative";
    } else if (n === 0) {
        return "zero";
    }
    return "positive";
}

const values: number[] = [-2, 0, 5];
for (const v of values) {
    console.log(v, describe(v));
}

let label: string = "shapes";
label = label.toUpperCase();
console.log(label, label.length);
