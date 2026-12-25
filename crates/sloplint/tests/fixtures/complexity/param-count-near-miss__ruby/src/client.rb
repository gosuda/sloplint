def connect(host, port, user, password, database, schema, timezone)
  [host, port, user, password, database, schema, timezone].join(" ")
end

def open_session(host, port, user:, password:, database:, schema:, timezone:, region:)
  host
end
