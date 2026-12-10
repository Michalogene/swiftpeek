struct FileHandle: ~Copyable {
    let fd: Int32
    consuming func close() {}
    borrowing func read() -> Int { 0 }
}
