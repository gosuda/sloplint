enum Branch {
    case stop, go
}

func returned(stop: Bool) -> Int {
    if stop {
        return 0
    } else {
        return 1
    }
}

func thrown(stop: Bool) throws -> Int {
    if stop {
        throw CancellationError()
    } else {
        return 1
    }
}

func looped(values: [Int]) -> Int {
    for value in values {
        if value < 0 {
            break
        } else {
            print(value)
        }
    }
    return values.count
}

func continued(values: [Int]) {
    for value in values {
        if value % 2 == 0 {
            continue
        } else {
            print(value)
            print(value * 2)
        }
    }
}

func bound(stop: Bool, value: Int?) -> Int {
    if stop, let value {
        return value
    } else {
        return 0
    }
}

func commented(stop: Bool) -> Int {
    if stop {
        // Nothing left to do.
        return 0
    } else {
        return 1
    }
}
