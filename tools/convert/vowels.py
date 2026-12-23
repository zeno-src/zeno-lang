# kept: 0
# Sets written out, `{1, 2}`, and sets made from a loop, `{x for x in xs}`.

VOWELS = {"a", "e", "i", "o", "u"}


def vowel_count(text):
    count = 0
    for ch in text:
        if ch in VOWELS:
            count += 1
    return count


primes = {2, 3, 5, 7,}
print(vowel_count("convert"), len(VOWELS))
print(sorted(primes | {11}), 4 not in primes)
words = "a bb a ccc bb".split()
sizes = {len(w) for w in words}
long_words = {w for w in words if len(w) > 1}
print(sorted(sizes), len(long_words), "ccc" in long_words)
