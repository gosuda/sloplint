def connect(host, port, user, password, database, schema, timezone):
    return " ".join([host, port, user, password, database, schema, timezone])


def open_session(host, port, *, user, password, database, schema, timezone, region):
    return host


def render(host, port, user, password, database, schema, timezone, **options):
    return host
