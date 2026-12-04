# Query-based selection errors
query-error-column = { $message } (colonne { $column })

# Lexer
query-unexpected = « { $text } » inattendu
query-unterminated-string = chaîne non terminée

# Parser
query-empty = saisissez une requête
query-trailing = « { $text } » inattendu après la requête
query-expected-path = chemin attendu après « under »
query-expected-name-after-dot = nom attendu après « . »
query-expected-condition = condition attendue
query-expected-close = « ) » attendu pour fermer cette « ( »
query-has-needs-kind = « has » doit être suivi de « tag » ou « attr »
query-expected-tag-name = nom de balise attendu
query-expected-attribute-name = nom d’attribut attendu
query-expected-value = valeur attendue après « { $operator } »

# Evaluation
query-unknown-class = classe « { $name } » inconnue
query-nothing-called = rien ne s’appelle « { $path } »
query-either-kind = { $first } ou { $second }
query-not-item = « { $item } » n’est pas un élément de { $kind }
query-not-item-suggest = « { $item } » n’est pas un élément de { $kind } ; vouliez-vous dire « { $near } » ?
