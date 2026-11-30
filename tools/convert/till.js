// kept: all
/* A till: prices in an object, a basket, and a receipt. The walkthrough's
   example, kept whole until the converter writes JavaScript as Zeno. */
"use strict";

const prices = { tea: 2.5, cake: 3.25, bread: 1.1 };

class Basket {
  constructor(owner) {
    this.owner = owner;
    this.lines = [];
  }

  add(name, count = 1) {
    if (!(name in prices)) {
      throw new Error(`no price for ${name}`);
    }
    this.lines.push({ name, count });
  }

  total() {
    return this.lines.reduce((sum, line) => sum + prices[line.name] * line.count, 0);
  }
}

function receipt(basket) {
  const rows = basket.lines.map((line) => `${line.name.padEnd(6)} x${line.count}`);
  return [`Receipt for ${basket.owner}`, ...rows, `total ${basket.total().toFixed(2)}`].join("\n");
}

const basket = new Basket("Meera");
basket.add("tea", 2);
basket.add("cake");
console.log(receipt(basket));
try {
  basket.add("milk");
} catch (error) {
  console.log(`refused: ${error.message}`);
}
console.log(0.1 + 0.2, 6 / 2, [1, 2, 3], { tea: prices.tea });
