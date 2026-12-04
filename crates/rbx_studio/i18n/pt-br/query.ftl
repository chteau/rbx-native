# Erros de seleção por consulta
query-error-column = { $message } (coluna { $column })

# Lexer
query-unexpected = "{ $text }" inesperado
query-unterminated-string = string não terminada

# Parser
query-empty = digite uma consulta
query-trailing = "{ $text }" inesperado após a consulta
query-expected-path = esperado um caminho após "under"
query-expected-name-after-dot = esperado um nome após "."
query-expected-condition = esperada uma condição
query-expected-close = esperado ")" para fechar este "("
query-has-needs-kind = "has" deve ser seguido de "tag" ou "attr"
query-expected-tag-name = esperado um nome de tag
query-expected-attribute-name = esperado um nome de atributo
query-expected-value = esperado um valor após "{ $operator }"

# Avaliação
query-unknown-class = classe desconhecida "{ $name }"
query-nothing-called = nada chamado "{ $path }"
query-either-kind = { $first } ou { $second }
query-not-item = "{ $item }" não é um item de { $kind }
query-not-item-suggest = "{ $item }" não é um item de { $kind }; você quis dizer "{ $near }"?
