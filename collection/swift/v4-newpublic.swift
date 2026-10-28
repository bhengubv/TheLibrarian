public struct Catalogue {
    private var entries: [String: String] = [:]
    public init() {}
    public var count: Int { entries.count }
    public mutating func add(key: String, value: String) {
        entries[key] = value
    }
    public mutating func clear() { entries.removeAll() }
    public func describe() -> String {
        return "Catalogue with \(entries.count) entries"
    }
}
