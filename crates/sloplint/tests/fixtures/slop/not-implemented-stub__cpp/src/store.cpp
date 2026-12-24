#include <stdexcept>
#include <string>

std::string load(const std::string& key) {
    throw std::logic_error("not implemented");
}

void save(const std::string& key, const std::string& value) {
    // TODO: write to disk
    throw std::runtime_error("save is not implemented yet");
}
