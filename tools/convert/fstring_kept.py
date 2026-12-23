# kept: 4
# A kept print with an f-string sees the variables named in its braces (156.16; audit convert-py-c-16).
total = count = 0
total = 12
print(f"total {total}", end="\n")
width = 7
print(f"{total:>{width}} {count != 1}", end="|\n")
