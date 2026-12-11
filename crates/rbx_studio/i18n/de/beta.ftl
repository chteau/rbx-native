# Settings › Beta features: one name and description per feature
beta-coedit-name = Live-Co-Bearbeitung
beta-coedit-describe = Teilt Änderungen live mit anderen im Team-Presence-Raum des Orts (nur gehostetes Relay). Fremde Änderungen sind eigene Rückgängig-Schritte; gleichzeitige Skriptänderungen werden zusammengeführt, Konflikte nebeneinander behalten.
beta-update-planning-name = Update-Planung
beta-update-planning-describe = Countdown-Symbole auf Autopilot: Timer über dem aktuellen Symbol, früh zur Prüfung hochgeladen und zur passenden Zeit vom Editor oder von einem Hintergrundhelfer eingesetzt, den das Betriebssystem ausführt, solange der PC läuft. Noch nicht gegen Roblox getestet: Der Symboltausch benötigt die Berechtigung legacy-universe:manage des Schlüssels.
beta-luau-exports-name = Luau-Exports und zyklische Requires
beta-luau-exports-describe = export local, export const und export function in einem ModuleScript, wie die gleichnamige Beta in Studio: Das Modul gibt eine Tabelle seiner Exporte zurück, und zwei exportierende Module können sich gegenseitig per require laden. export mit einem return auf oberster Ebene zu mischen, ist auch dort ein Kompilierfehler.
beta-orthographic-name = Orthografische Kamera
beta-orthographic-describe = Die 3D-Ansicht folgt ProjectionType, OrthographicSize und OrthographicMode der Kamera des Orts, wie die gleichnamige Beta in Studio: Setzen Sie workspace.CurrentCamera.ProjectionType auf Orthographic, wird die Ansicht in dieser Größe flach, und Zoomen schreibt die Größe zurück.
beta-camera-controls-name = Neue Studio-Kamerasteuerung
beta-camera-controls-describe = Die Bearbeitungskamera fliegt wie in der gleichnamigen Beta in Studio: die Modi Adaptive, FPS und Orbit unter dem View Selector, eine Fluggeschwindigkeit, die dem Fokusabstand folgt, Mausrad-Zoom zum Cursor, Alt + Rechtsziehen für Dolly sowie Fokus, der sanft hingleitet und die Auswahl auf 70 % der Ansicht einrahmt.
beta-draggers-name = Next-Gen-Draggers
beta-draggers-describe = Verschiebe- und Drehgriffe im Look der gleichnamigen Beta in Studio: deren Farben, kleinere und dünnere Griffe, nur positive Pfeile mit einem Quadrat zum Ziehen entlang jeder Ebene sowie Ringe, die auf ihrer nahen Hälfte innerhalb eines weißen Ansichtsrings gezeichnet werden, mit einem Trackball darin für freies Drehen.
beta-ui-blur-name = UIBlur
beta-ui-blur-describe = Führt UIBlur in der Einfügeauswahl des Explorers und im + des UI-Editors auf und zeichnet es wie die gleichnamige Beta von Studio: alles, was auf dem Bildschirm hinter dem übergeordneten Frame liegt, die 3D-Ansicht eingeschlossen, weichgezeichnet als Light, Medium oder Heavy, mit Color eingefärbt und mit Transparency ausgeblendet, in der UICorner-Form des Frames. Höchstens 10 Unschärfen über 1,5 Bildschirme werden gleichzeitig gezeichnet, die oberste zuerst. Aus zeichnet ein UIBlur nichts, wie in Studio.
beta-ugc-visual-name = UGC-Validierung visualisieren
beta-ugc-visual-describe = Klicken Sie in Check Avatar Item auf einen Befund, und die 3D-Ansicht zeichnet in den Farben von Studio ein, wo er am Item fehlgeschlagen ist: offene Kanten eines nicht wasserdichten Mesh und die Vertices eines Cage, dessen UVs von der Vorlage abgewichen sind. Andere Prüfungen haben keine Stelle zum Zeigen und zeichnen nichts, wie in Studio.
beta-alpha-mode-name = MaterialVariant-Alphamodus
beta-alpha-mode-describe = Zeigt AlphaMode an einem MaterialVariant und zeichnet jeden Modus so wie die gleichnamige Beta in Studio: Overlay zeigt die Teilfarbe, wo die Farbkarte transparent ist, TintMask färbt nur dort, wo sie deckend ist, und Transparency schneidet die Oberfläche unterhalb halbem Alpha aus. Ausgeschaltet wird das Alpha ignoriert, wie in Studio, die Eigenschaft wird aber trotzdem gespeichert.
beta-particle-layers-name = ParticleEmitter-Detail- und Warp-Effekte
beta-particle-layers-describe = Zeigt die Detail-, Warp- und AlphaErosion-Eigenschaften von ParticleEmitter und ParticleEmitter2D an und zeichnet sie wie die gleichnamige Beta in Studio: ein zweites, scrollendes Bild über jedem Partikel, ein Warp-Feld, das beide Bilder verzerrt, und ein Auflösen über die Lebensdauer des Partikels. Aus werden sie ignoriert, wie in Studio, aber trotzdem gespeichert.
beta-video-uploads-name = Video-Uploads
beta-video-uploads-describe = Der Import akzeptiert .mp4 und .mov, wie die gleichnamige Beta in Studio: Zuerst werden die Limits von Roblox geprüft (5 Minuten, 4096x2160, 3.75 GB), vor dem Hochladen wird nach dem Preis von 2,000 Robux gefragt, und das Video landet als VideoFrame. Roblox nimmt Videos nur von ID-verifizierten Konten ab 13+ an.
beta-auto-reimport-name = Auto-Reimport
beta-auto-reimport-describe = Reimport für importierte 3D-Modelle, wie die gleichnamige Beta in Studio: Das Menü des Explorers kann ein Modell aus seiner Datei neu importieren, die Datei wählen und Auto-Reimport einschalten, das für diese Sitzung bei jedem Speichern der Datei neu importiert. Jeder Reimport lädt die Datei erneut hoch, sodass die Meshes neue Asset-IDs erhalten.
beta-solid-meshes-name = Solid Modeling auf Meshes
beta-solid-meshes-describe = Union, Intersect und Negate akzeptieren MeshParts, wie die gleichnamige Beta in Studio: Ein Mesh wird mit seinen eigenen Dreiecken ausgeschnitten, und ein nicht geschlossenes wird mit den Worten von Studio abgelehnt. Studio erzeugt einen MeshPart, der nur als Quader speichert und nicht getrennt werden kann; hier entsteht eine Union, sodass die Form gespeichert wird und Separate den MeshPart zurückgibt. Ausgeschaltet wird ein MeshPart als sein Quader ausgeschnitten.
beta-if-local-name = If-Local/Const-Bindungen
beta-if-local-describe = if local, if const und while local/while const, wie die gleichnamige Beta in Studio: eine Bindung, deren Gültigkeit auf den Block beschränkt ist, der nur läuft, wenn ihr Wert wahr ist. Vorerst ein Name und ein Wert, wie in Studio. Die Script Analysis kennt die Syntax ebenfalls.
beta-sample-name = Beispielfunktion
beta-sample-describe = Schaltet nichts frei. Wird nur aufgeführt, wenn RBX_STUDIO_BETA_SAMPLE gesetzt ist, um die Seite auszuprobieren.

# Errors
beta-error-no-config-dir = kein Konfigurationsverzeichnis für beta.json
