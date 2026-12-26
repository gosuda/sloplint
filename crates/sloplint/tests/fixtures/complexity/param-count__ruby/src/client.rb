def connect(host, port, user, password, database, schema, timezone, region)
  [host, port, user, password, database, schema, timezone, region].join(" ")
end
