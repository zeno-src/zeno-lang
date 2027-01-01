# kept: 0
# A number on the left of an object's `-` and `/`: `__rsub__` and
# `__rtruediv__` are written as Zeno's `subtracted_from` and `divided_into`.


class Level:
    def __init__(self, db):
        self.db = db

    def __sub__(self, other):
        return Level(self.db - other.db)

    def __rsub__(self, number):
        return Level(number - self.db)

    def __truediv__(self, k):
        return Level(self.db / k)

    def __rtruediv__(self, number):
        return Level(number / self.db)


FULL = 100.0
quiet = Level(20.0)
print((FULL - quiet).db, (1.5 - quiet).db, (quiet - Level(5.0)).db)
print((FULL / quiet).db, (quiet / 2.0).db)
