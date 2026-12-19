def greet(name, loud):
    return render_greeting(name, loud)


def render_greeting(name, loud):
    if loud:
        return name.upper()
    return name


def make_display(greet, names):
    def display():
        return list(map(greet, names))

    return display
