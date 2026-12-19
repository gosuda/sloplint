enum class Color { Red, Green, Blue };
const char* name_of(Color color) {
    switch (color) {
        case Color::Red: return "red";
        case Color::Green: return "green";
        default: return "other";
    }
}
int describe(int code) {
    switch (code) {
        case 0: return "zero";
        case 1: return "one";
        default: return "many";
    }
}
const char* label(Color color) {
    switch (color) {
        case Color::Red: return "red";
        case Color::Green: return "green";
        case Color::Blue: return "blue";
    }
    return "unreachable";
}
