# kept: 0
# `zip` and `enumerate` from a number, in a `for`.

names = ["ann", "bob", "cy"]
years = [2019, 2021]
for name, year in zip(names, years):
    print(name, year)
for a, b, c in zip("xyz", [1, 2, 3], names):
    print(a, b, c)
for i, n in enumerate(names, 1):
    print(i, n)
for i, n in enumerate(names, start=10):
    print(i, n)
total = 0
for p, q in zip(years, years[1:]):
    total += q - p
print(total)

letters = ["a", "b"]
for place, letter in enumerate(letters, 1):
    pass
print(place, letter)
for word, size in zip(letters, [5, 6]):
    if size == 5:
        break
print(word, size)
