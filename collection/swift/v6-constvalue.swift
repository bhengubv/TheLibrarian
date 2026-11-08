public struct Catalogue {
    public static let limit: Int = 2
    private var entries: [String: String] = [:]
    public init() {}
    public var count: Int { entries.count }
    public mutating func add(key: String, value: String) {
        entries[key] = value
    }
    public func describe() -> String {
        return "Catalogue with \(entries.count) entries"
    }
}
