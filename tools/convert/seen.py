# kept: 0
# Python's sets: written with the module `sets` of Zeno.


def unique_words(text):
    seen = set()
    for word in text.split():
        seen.add(word)
    return seen


words = unique_words("red green red blue green")
print(len(words), "red" in words, "pink" not in words)
print(sorted(words))
ids = set([3, 1, 3, 2])
more = set([2, 5])
print(sorted(ids | more), sorted(ids & more), sorted(ids - more))
print(sorted(ids.union(more)), sorted(ids.intersection(more)), sorted(ids.difference(more)))
print(set([1, 2]).issubset(ids), more.issubset(ids))
ids.discard(3)
ids.discard(9)
total = 0
for n in ids:
    total += n
print(total, len(ids))
if more:
    print("some")
none_yet = set()
none_yet.add(0)
none_yet.discard(0)
if not none_yet:
    print("none yet")
ids.clear()
print(len(ids), 3 in ids)
