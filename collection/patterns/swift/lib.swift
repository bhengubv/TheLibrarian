public let LIMIT: Int = 10

private func helper(_ a: Int) -> Int {
    return a
}

public func add(_ a: Int, _ b: Int) -> Int {
    return helper(a) + b
}

public func scaled(_ n: Int) -> Int {
    return n * LIMIT
}
