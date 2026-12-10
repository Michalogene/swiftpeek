if #available(iOS 17, *) { print("17") }
if #unavailable(iOS 18) { print("old") }
@available(iOS 16, *) struct New {}
