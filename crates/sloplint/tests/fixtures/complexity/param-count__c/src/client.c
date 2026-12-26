int connect_all(const char *host, const char *port, const char *user, const char *password, const char *database, const char *schema, const char *timezone, const char *region) {
    return host[0] + port[0] + user[0] + password[0] + database[0] + schema[0] + timezone[0] + region[0];
}
