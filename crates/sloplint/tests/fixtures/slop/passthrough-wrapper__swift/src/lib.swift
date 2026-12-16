public func greet(name: String, loud: Bool) -> String {
    return renderGreeting(name, loud)
}

public func renderGreeting(_ name: String, _ loud: Bool) -> String {
    return name
}

@_extern(c, "sqrt")
public func cSquareRoot(_ value: Double) -> Double

public func squareRoot(_ value: Double) -> Double {
    return cSquareRoot(value)
}

public func doubledRoot(_ value: Double) -> Double {
    return 2 * cSquareRoot(value)
}
