# kept: 0
# A field given a float and a whole number is a float (audit convert-py-c-29).
class Item:
    def __init__(self, name, price):
        self.name = name
        self.price = price
items = [Item("a", 2.5), Item("b", 1)]
print(items[0].price + items[1].price)
