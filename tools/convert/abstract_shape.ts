// kept: 2
// A class that extends an abstract class (audit convert-js-java-10).
abstract class Shape {
    abstract area(): number;
    text(): string { return "area " + this.area(); }
}
class Square extends Shape {
    area(): number { return 4; }
}
console.log(new Square().text());
