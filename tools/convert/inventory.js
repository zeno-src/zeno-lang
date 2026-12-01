// kept: 0
// A shop's stock: a Map of counts, a class, and lists of records.

class Item {
    constructor(name, price, count) {
        this.name = name;
        this.price = price;
        this.count = count;
    }

    worth() {
        return this.price * this.count;
    }

    label() {
        return `${this.name} x${this.count}`;
    }
}

const stock = [
    new Item("pen", 3, 40),
    new Item("book", 12, 5),
    new Item("lamp", 30, 2),
];

let total = 0;
for (const item of stock) {
    total += item.worth();
}
console.log("worth", total);

const cheap = stock.filter((item) => item.price < 20).map((item) => item.name);
console.log(cheap.join(", "));

const counts = new Map();
const words = "the cat and the dog and the bird".split(" ");
for (const word of words) {
    counts.set(word, (counts.get(word) || 0) + 1);
}
console.log(counts.get("the"), counts.get("and"), counts.has("fish"));
console.log(counts.size);

const names = stock.map((item) => item.label());
names.sort();
console.log(names.join(" | "));

const order = { name: "pen", wanted: 3 };
console.log(order.name, order.wanted);

const sorted = [5, 3, 9, 1];
sorted.sort((a, b) => a - b);
console.log(sorted, sorted.length, sorted.includes(9), sorted.indexOf(3));
console.log([1, 2, 3].reduce((sum, n) => sum + n, 0));
