def return_early(stop):
    if stop:
        return True
    else:
        finish()


def break_early(values):
    for v in values:
        if v == 0:
            break
        else:
            consume(v)


def continue_early(values):
    for v in values:
        if v < 0:
            continue
        else:
            consume(v)
