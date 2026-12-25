#include <string>

std::string connect(const std::string& host, const std::string& port, const std::string& user, const std::string& password, const std::string& database, const std::string& schema, const std::string& timezone, const std::string& region) {
    return host + port + user + password + database + schema + timezone + region;
}
