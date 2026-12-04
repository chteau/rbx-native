# Query-based selection errors
query-error-column = { $message } (column { $column })

# Lexer
query-unexpected = unexpected "{ $text }"
query-unterminated-string = unterminated string

# Parser
query-empty = type a query
query-trailing = unexpected "{ $text }" after the query
query-expected-path = expected a path after "under"
query-expected-name-after-dot = expected a name after "."
query-expected-condition = expected a condition
query-expected-close = expected ")" to close this "("
query-has-needs-kind = "has" must be followed by "tag" or "attr"
query-expected-tag-name = expected a tag name
query-expected-attribute-name = expected a attribute name
query-expected-value = expected a value after "{ $operator }"

# Evaluation
query-unknown-class = unknown class "{ $name }"
query-nothing-called = nothing called "{ $path }"
query-either-kind = { $first } or { $second }
query-not-item = "{ $item }" is not a { $kind } item
query-not-item-suggest = "{ $item }" is not a { $kind } item; did you mean "{ $near }"?
