# Play sandbox
misc7-sandbox-setting = Einstellungen › Konto › Spielen
misc7-sandbox-origin = „Spielen“ veröffentlicht Testkopien in Ihrem Sandbox-Erlebnis (Ort { $place }): { $url }. Sie können das unter { $setting } ändern.
misc7-sandbox-list-failed = Es konnte nicht nach einer vorhandenen Sandbox gesucht werden ({ $err }). Fügen Sie stattdessen unter { $setting } einen Ortslink ein.
misc7-sandbox-no-key = „Spielen“ benötigt einen API-Schlüssel, um die Sandbox zu erstellen. Fügen Sie unter Einstellungen › Konto einen hinzu oder unter { $setting } einen Ortslink ein.
misc7-sandbox-no-sign-in = Zum Erstellen der Sandbox ist Ihre Roblox-Anmeldung erforderlich. Melden Sie sich unter Einstellungen › Konto an oder fügen Sie unter { $setting } einen Ortslink ein.
misc7-sandbox-sign-in-expired = Ihre Roblox-Anmeldung ist abgelaufen: Melden Sie sich unter Einstellungen › Konto erneut an.
misc7-sandbox-refused = Roblox hat das Erstellen der Sandbox abgelehnt ({ $err }). Fügen Sie stattdessen unter { $setting } einen Ortslink ein.
misc7-sandbox-name-refused = Roblox hat das Erlebnis { $id } erstellt, aber den Namen abgelehnt ({ $err }). Benennen Sie es in den Spieleinstellungen in „{ $name }“ um.
misc7-sandbox-not-private = Das Sandbox-Erlebnis { $id } ist nicht privat. Stellen Sie es in den Spieleinstellungen auf privat.

# Pre-publish dock
misc7-prepublish-rule-broken-asset = Content-IDs, die keine `rbxassetid://`-Verweise sind oder die laut Roblox nicht existieren bzw. abgelehnt werden, sowie leere IDs, die ein MeshPart, FileMesh, Animation, Sound oder Decal benötigt.
misc7-prepublish-rule-not-checked = IDs, zu denen der Asset-Dienst nicht befragt werden konnte (offline). Nur lesende Anfragen, einmal pro ID und Sitzung.
misc7-prepublish-rule-deprecated = `wait`, `spawn`, `delay`, `Instance.new(class, parent)`, `:connect`, `game.Workspace` und Methoden, die der API-Dump als Deprecated markiert.
misc7-prepublish-rule-unanchored = Nicht verankerte Teile im Workspace ohne Schweißnaht oder Constraint zu einem verankerten Teil, außerhalb von Charakteren und Werkzeugen, pro Modell gezählt.
misc7-prepublish-rule-pcall = DataStore- und MemoryStore-Aufrufe, die nicht in `pcall`, `xpcall` oder einem Promise stehen.
misc7-prepublish-rule-geometry = MeshParts über Roblox’ Limit von { $mesh } Dreiecken (Fehler), Unions über { $union } Dreiecken.
misc7-prepublish-rule-budget = Mehr als { $parts } Teile oder { $instances } Instanzen im Ort.
misc7-prepublish-rule-streaming = Bei aktiviertem StreamingEnabled: Clientcode, der mit `.` statt mit `WaitForChild` auf ein Teil zugreift.
misc7-prepublish-rule-audit = Alles, was das Sicherheitsaudit findet, wird ebenfalls unter dessen eigenen Regeln aufgeführt.
misc7-prepublish-options = Optionen der Vorab-Prüfung
misc7-prepublish-checking = Prüfen…
misc7-prepublish-ask = Vor Veröffentlichen fragen
misc7-prepublish-hide-rules = Regeln ausblenden
misc7-prepublish-rules = Regeln
misc7-prepublish-check-now = Jetzt prüfen
misc7-prepublish-errors-one = { $n } Fehler
misc7-prepublish-errors-other = { $n } Fehler
misc7-prepublish-warnings-one = { $n } Warnung
misc7-prepublish-warnings-other = { $n } Warnungen
misc7-prepublish-infos-one = { $n } Info
misc7-prepublish-infos-other = { $n } Infos
misc7-prepublish-clean = Keine Probleme gefunden
misc7-prepublish-security-audit = Sicherheitsaudit

# Copy / Paste Properties
misc7-clipboard-copy = Eigenschaften kopieren
misc7-clipboard-paste = Eigenschaften einfügen
misc7-clipboard-copied-one = { $n } Eigenschaft von { $class } „{ $name }“ kopiert
misc7-clipboard-copied-other = { $n } Eigenschaften von { $class } „{ $name }“ kopiert
misc7-clipboard-nothing = Keine der kopierten { $class }-Eigenschaften ist hier anwendbar, oder sie stimmen bereits überein
misc7-clipboard-pasted = { $properties } in { $instances } eingefügt
misc7-clipboard-properties-one = { $n } Eigenschaft
misc7-clipboard-properties-other = { $n } Eigenschaften
misc7-clipboard-instances-one = { $n } Instanz
misc7-clipboard-instances-other = { $n } Instanzen

# Properties rows
misc7-property-pick-object = Objekt im Explorer wählen
misc7-ref-clear-none = Leeren (keins)
misc7-ref-clear-nil = Leeren (nil)
misc7-ref-selecting = Auswählen…
misc7-ref-select-class = { $class } wählen…

# Explorer query mode and drag
misc7-query-selected = { $matches } ausgewählt
misc7-query-mode = Abfragemodus
misc7-query-select = Auswählen
misc7-query-search = Suchen
misc7-query-matches-one = { $n } Treffer
misc7-query-matches-other = { $n } Treffer
misc7-drag-instances-one = { $n } Instanz
misc7-drag-instances-other = { $n } Instanzen

# Require Graph
misc7-require-title = Require-Graph
misc7-require-graphing = Graph wird erstellt…
misc7-require-summary = { $scripts } · { $requires } · { $cycles } · { $unknown }
misc7-require-scripts-one = { $n } Skript
misc7-require-scripts-other = { $n } Skripte
misc7-require-requires-one = { $n } Require
misc7-require-requires-other = { $n } Requires
misc7-require-cycles-one = { $n } Zyklus
misc7-require-cycles-other = { $n } Zyklen
misc7-require-unknowns-one = { $n } unbekannt
misc7-require-unknowns-other = { $n } unbekannt
misc7-require-rerun = Neu starten
misc7-require-modules-one = { $n } Modul
misc7-require-modules-other = { $n } Module
misc7-require-never-received = Z. { $line }, der Client empfängt { $name } nie
misc7-require-name-line = { $name } · Z. { $line }
misc7-require-line = Z. { $line }
misc7-require-section-cycles = ZYKLEN
misc7-require-section-crossing = CLIENT REQUIRT SERVER
misc7-require-section-unknown = UNBEKANNTE REQUIRES
misc7-require-section-unused = UNGENUTZTE MODULE
misc7-require-no-issues = Keine Zyklen, Grenzübertritte, unbekannten Requires oder ungenutzten Module.
misc7-require-legend-unknown = unbekannt
misc7-require-legend-crossing = Client → Server
misc7-require-legend-cycle = Zyklus
misc7-require-empty = Keine ModuleScripts, und kein Skript verwendet require.
misc7-require-tag-unused = ungenutzt
misc7-require-tag-client = Client
