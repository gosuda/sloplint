#include <map>
#include <stdexcept>
#include <string>

std::string load(const std::map<std::string, std::string>& entries, const std::string& key) {
    return entries.at(key);
}

std::logic_error not_implemented(const std::string& what) {
    return std::logic_error(what + " is not implemented");
}

void remove(const std::string& key) {
    throw std::invalid_argument("cannot remove " + key);
}
