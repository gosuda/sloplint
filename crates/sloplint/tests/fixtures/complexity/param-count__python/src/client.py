def connect(host, port, user, password, database, schema, timezone, region):
    return " ".join([host, port, user, password, database, schema, timezone, region])
