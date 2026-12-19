enum class Mode { Fast, Slow };
const char* describe(int code) {
    switch (code) {
        case 0: return "zero";
        case 1: return "one";
        default: return "many";
    }
}
const char* single(Mode mode) {
    switch (mode) {
        case Mode::Fast: return "fast";
        default: return "other";
    }
}
const char* exhaustive(Mode mode) {
    switch (mode) {
        case Mode::Fast: return "fast";
        case Mode::Slow: return "slow";
    }
    return "unreachable";
}
