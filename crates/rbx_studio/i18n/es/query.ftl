# Query-based selection errors
query-error-column = { $message } (columna { $column })

# Lexer
query-unexpected = "{ $text }" inesperado
query-unterminated-string = cadena sin terminar

# Parser
query-empty = escribe una consulta
query-trailing = "{ $text }" inesperado después de la consulta
query-expected-path = se esperaba una ruta después de "under"
query-expected-name-after-dot = se esperaba un nombre después de "."
query-expected-condition = se esperaba una condición
query-expected-close = se esperaba ")" para cerrar este "("
query-has-needs-kind = "has" debe ir seguido de "tag" o "attr"
query-expected-tag-name = se esperaba un nombre de etiqueta
query-expected-attribute-name = se esperaba un nombre de atributo
query-expected-value = se esperaba un valor después de "{ $operator }"

# Evaluation
query-unknown-class = clase desconocida "{ $name }"
query-nothing-called = no hay nada llamado "{ $path }"
query-either-kind = { $first } o { $second }
query-not-item = "{ $item }" no es un elemento de { $kind }
query-not-item-suggest = "{ $item }" no es un elemento de { $kind }; ¿quisiste decir "{ $near }"?

