int scale(int value) {
    // NOLINTNEXTLINE(cppcoreguidelines-avoid-magic-numbers): the protocol fixes this factor
    return value * 42;
}

// The C API exports this name.
// NOLINTBEGIN(readability-identifier-naming)
int Timeout_Seconds() {
    return 30;
}
// NOLINTEND(readability-identifier-naming)

int port() {
    // NOLINT the port is part of the wire contract
    return 8080;
}
