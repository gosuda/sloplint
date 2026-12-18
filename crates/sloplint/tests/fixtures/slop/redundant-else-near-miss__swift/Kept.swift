func notExiting(stop: Bool) -> Int {
    if stop {
        fatalError("unsupported")
    } else {
        return 1
    }
}

func elseIf(stop: Bool, retry: Bool) -> Int {
    if stop {
        return 0
    } else if retry {
        return 1
    } else {
        return 2
    }
}

func escapingDeclaration(stop: Bool) -> Int {
    if stop {
        return 0
    } else {
        let limit = 10
        return limit
    }
}

func nestedClosureExit(stop: Bool, work: () -> Int) -> Int {
    if stop {
        DispatchQueue.global().async { return 0 }
    } else {
        return work()
    }
}

var closure = { (stop: Bool) -> Int in
    if stop {
        return 0
    } else {
        return 1
    }
}

let selected = if Bool.random() {
    1
} else {
    2
}

func continued(values: [Int]) {
    for value in values {
        if value % 2 == 0 {
            continue
        } else {
            let doubled = value * 2
            print(doubled)
        }
    }
}
