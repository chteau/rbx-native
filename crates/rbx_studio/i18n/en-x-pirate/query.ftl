# Query-based selection errors
query-error-column = { $message } (column { $column })

# Lexer
query-unexpected = blimey, unexpected "{ $text }"
query-unterminated-string = string with no end in sight

# Parser
query-empty = scribble a query
query-trailing = blimey, unexpected "{ $text }" after the query
query-expected-path = expected a path after "under", matey
query-expected-name-after-dot = expected a name after ".", matey
query-expected-condition = expected a condition, matey
query-expected-close = expected ")" to close this here "("
query-has-needs-kind = "has" must be followed by "tag" or "attr", arr
query-expected-tag-name = expected a tag name, matey
query-expected-attribute-name = expected an attribute name, matey
query-expected-value = expected a value after "{ $operator }", matey

# Evaluation
query-unknown-class = unknown class "{ $name }", arr
query-nothing-called = nothin’ called "{ $path }" aboard
query-either-kind = { $first } or { $second }
query-not-item = "{ $item }" be no { $kind } item
query-not-item-suggest = "{ $item }" be no { $kind } item; did ye mean "{ $near }"?
