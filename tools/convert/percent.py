# kept: 0
# Texts that `%` puts values into.
name = "Ada"
age = 36
price = 3.14159
count = 7
print("x=%d" % count)
print("%s is %d years old" % (name, age))
print("price %.2f, again %8.3f, left %-8.1f|" % (price, price, price))
print("[%5d] [%-5d] [%05d]" % (count, count, count))
print("[%10s] [%-10s]" % (name, name))
print("hex %x %X, 100%%" % (255, 255))
print("%s and %s" % (price, [1, 2]))
print("fixed %f" % age)
print("%i items" % len([1, 2, 3]))
label = "total: %d" % (count * 2,)
print(label)
print("tab\t%s" % "end")
