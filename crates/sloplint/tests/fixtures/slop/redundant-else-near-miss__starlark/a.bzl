def decision_chain(value):
    if value < 0:
        return -1
    elif value == 0:
        return 0
    else:
        consume(value)


def nested_exit(stop, ready):
    if stop:
        if ready:
            return True
    else:
        finish()


def call_then_else(stop):
    if stop:
        finish()
    else:
        proceed()


def loop_body_exits(values):
    if values:
        for v in values:
            return v
    else:
        finish()
