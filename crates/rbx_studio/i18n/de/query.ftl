# Fehler bei der abfragebasierten Auswahl
query-error-column = { $message } (Spalte { $column })

# Lexer
query-unexpected = unerwartet: "{ $text }"
query-unterminated-string = nicht abgeschlossene Zeichenfolge

# Parser
query-empty = Abfrage eingeben
query-trailing = unerwartet: "{ $text }" nach der Abfrage
query-expected-path = nach "under" wird ein Pfad erwartet
query-expected-name-after-dot = nach "." wird ein Name erwartet
query-expected-condition = Bedingung erwartet
query-expected-close = ")" erwartet, um diese "(" zu schließen
query-has-needs-kind = auf "has" muss "tag" oder "attr" folgen
query-expected-tag-name = Tag-Name erwartet
query-expected-attribute-name = Attributname erwartet
query-expected-value = nach "{ $operator }" wird ein Wert erwartet

# Auswertung
query-unknown-class = unbekannte Klasse "{ $name }"
query-nothing-called = nichts mit dem Namen "{ $path }"
query-either-kind = { $first } oder { $second }
query-not-item = "{ $item }" ist kein { $kind }-Element
query-not-item-suggest = "{ $item }" ist kein { $kind }-Element; meinten Sie "{ $near }"?
