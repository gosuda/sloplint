def move_to(x, y):
    return place(y, x)


def place(x, y):
    return x + y


def empty_list():
    return []


def fresh():
    return empty_list()


def welcome(name):
    return str(name)


def make_display(names):
    def display():
        return list(map(welcome, names))

    return display
