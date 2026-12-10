enum ParseError: Error { case bad }
func load() throws(ParseError) -> Int { throw .bad }
