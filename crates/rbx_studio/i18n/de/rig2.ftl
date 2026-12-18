# Avatar-Import › Download-Protokoll
rig2-route-anonymous = Asset-Downloads: zuerst anonym, dann nichts (nicht angemeldet)
rig2-served-anonymous = Asset { $id }: anonym geliefert
rig2-asset-failed = Asset { $id }: { $why }
# Download-Fehler
rig2-download-auth = HTTP 401: Roblox liefert dies nur an ein angemeldetes Konto. Melden Sie sich unter Einstellungen › Konto an
rig2-download-no-access = HTTP { $status }: nicht öffentlich herunterladbar, und das angemeldete Konto darf es nicht lesen: Roblox gibt Kleidung und Gegenstände nur an Konten heraus, die sie besitzen oder erstellt haben ({ $detail })
rig2-download-forbidden = HTTP { $status }: nicht öffentlich herunterladbar, und das angemeldete Konto darf es auch nicht lesen
rig2-download-gone = HTTP 404: gelöscht oder moderiert
rig2-download-rate-limited = HTTP 429: Roblox begrenzt derzeit die Download-Rate
# Fehler bei Avatar-Anfragen
rig2-empty-this-avatar = Dieser Avatar trägt keine Assets, es gibt also nichts zu importieren (Roblox liefert denselben leeren Avatar für nicht existierende IDs, private Avatare und nie eingekleidete Konten)
rig2-empty-user-avatar = Der Avatar von Benutzer { $user } trägt keine Assets, es gibt also nichts zu importieren (Roblox liefert denselben leeren Avatar für nicht existierende IDs, private Avatare und nie eingekleidete Konten)
rig2-user-unknown = Kein Roblox-Benutzer hat die ID { $user }
rig2-user-no-avatar = Roblox hat keinen Avatar für Benutzer { $user } (HTTP { $status }): Die ID existiert möglicherweise nicht, oder das Konto ist gesperrt
rig2-user-rate-limited = Roblox begrenzt derzeit Avatar-Anfragen (HTTP 429). Warten Sie kurz und fügen Sie erneut ein
rig2-user-rate-limited-retry = Roblox begrenzt derzeit Avatar-Anfragen (HTTP 429), erneuter Versuch in { $seconds }s. Warten Sie kurz und fügen Sie erneut ein
rig2-user-unreachable = Roblox ist nicht erreichbar ({ $message }). Prüfen Sie Ihre Verbindung
rig2-user-unreadable = Roblox hat für Benutzer { $user } einen nicht lesbaren Avatar gesendet ({ $error }); das Konto ist möglicherweise gesperrt oder privat
# Was aus getragenen Assets wurde
rig2-asset-note = { $name } (ID { $id }, { $kind }): { $why }
rig2-keeps-stock-head = { $error }; das Rig behält Standardkopf und -gesicht
rig2-no-step = Kein Importschritt hat es übernommen
rig2-no-place = Das Rig hat keinen Platz für: { $kind }
rig2-r6-package = ein R6-Paket (CharacterMeshes); das R15-Rig benötigt R15-Teile
rig2-no-complete-part = Kein R15-Teil im Paket trägt alle Rig-Attachments des Standardteils
rig2-no-head-mesh = kein Kopf-Mesh im Modell gefunden
rig2-no-animation = Keine Animation darin passt zu einem Zustand des Animate-Skripts
rig2-dynamic-head-r15 = Ein dynamischer Kopf geht nur mit R15; das R6-Rig behält seinen Blockkopf
rig2-unreadable-model-error = kein lesbares Modell: { $error }
rig2-unreadable-model = unlesbares Modell
rig2-no-clothing = kein Shirt, Pants oder ShirtGraphic im Modell
rig2-clothing-no-texture = Die Kleidung hat keine Textur
rig2-clothing-empty-texture = Die Kleidung hat eine leere Textur
rig2-no-decal = kein Decal im Modell
rig2-face-no-texture = Das Gesicht hat keine Textur
rig2-no-head = Das Rig hat keinen Head
rig2-r15-package = ein R15-Paket (Teile, keine CharacterMeshes); das R6-Rig hat Blockteile
rig2-layered-note = Das Kleidungsstück wird Cage an Cage angepasst, nah an Roblox, aber nicht mit dessen exaktem Deformer: Puffiness, ShrinkFactor und BindOffset werden nicht angewendet, und ein Körper, der sich in Roblox unter dem Stoff verbirgt, kann an einigen Stellen durchscheinen
rig2-layered-r15 = Mehrschichtige Kleidung wird an den R15-Körper-Cage angepasst; das R6-Rig hat keinen
rig2-no-accessory = kein Accessory oder Hat im Modell
rig2-copy-failed = konnte nicht hineinkopiert werden
rig2-no-handle = Es hat keinen Handle
rig2-no-part = Das Rig hat kein Teil { $part }
rig2-makeup-r15 = Make-up wird in die UVs des R15-Kopfs gemalt; der R6-Kopf ist ein Block
rig2-no-makeup-decal = kein Decal mit WrapTextureTransfer im Modell
rig2-no-attachment = Das Rig hat kein { $attachment }, um es daran zu tragen
rig2-attachment-no-part = Das Attachment hat kein Teil
