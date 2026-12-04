# UI translations

The editor's own text, one folder per language: `en/` is the source and the
fallback; `fr/` French, `de/` German, `es/` Spanish (neutral Latin
American), `pt-br/` Brazilian Portuguese, `br/` Breton and `en-x-pirate/`
Pirate English. Roblox's names (classes, properties, enums, services), Luau
and the user's place are never translated.

Each folder holds `.ftl` files in a small subset of
[Project Fluent](https://projectfluent.org/): `# comments`, `key = text`
messages, indented continuation lines (joined with a newline) and
`{ $name }` placeables. Files are split by area of the editor; the file a key
sits in doesn't matter, only the key. `build/i18n.rs` compiles them into the
binary and fails the build on a malformed line or a key defined twice.

In code, `t!("key")` is the text, `t!("key", name = value)` fills in
placeables and `tn!(count, "key")` picks the count's plural form
(see `src/i18n.rs`).

## Plurals

English writes a plural as two keys, `key-one` and `key-other`. `tn!` picks
the form by the language's
[CLDR rule](https://www.unicode.org/cldr/charts/latest/supplemental/language_plural_rules.html)
(`category` in `src/i18n.rs`), so a language with more forms adds keys
next to the pair, each filling the same placeables as `-other`:

| Language | Forms | Notes |
|---|---|---|
| en, de, en-x-pirate | one, other | one is exactly 1 |
| fr, pt-br | one, many, other | one is 0 and 1; many is a whole number of millions (`1 000 000 de …`) |
| es | one, many, other | one is 1; many as above |
| br | one, two, few, many, other | one 1, 21, 31… (not 11, 71, 91); two 2, 22…; few 3, 4, 9, 23…; many millions |

A missing form falls back to the language's `-other`, then to English. The
tests fail if a translated plural lacks a form its language uses.

## Languages that need a reviewer

- **Breton** (`br`) was translated without a native speaker, from Ofis
  Publik ar Brezhoneg's terminology. The picker shows it as
  "Brezhoneg (beta)" until a Breton speaker has read it through; if that's
  you, fix what reads wrong and drop the "(beta)" from `language-name`.
- **German, Spanish and Brazilian Portuguese** were written from the
  glossary below and checked on screen for clipping, but not yet read by a
  native speaker either.
- **Pirate English** (`en-x-pirate`) is a joke and stays one. It's never
  picked from the OS locale, only from the picker.

## Adding a language

1. Copy `en/` to a folder named after the language's code, the way the OS
   spells it: `de`, `pt-br`. `LANG=pt_BR.UTF-8` picks `pt-br`, falls back
   to `pt`, and a lone `pt-br` also covers `pt_PT`. A private-use code
   (`en-x-pirate`) is never picked from the OS.
2. Set `language-name` in `core.ftl` to the language's own name for itself
   (`Deutsch`). That's what the picker in Settings › Appearance › Language
   lists; nothing in the code needs to change.
3. Translate the values, never the keys, and keep each message's `{ $name }`
   placeables. A message you leave out shows in English.
4. If the language's plural rule isn't one of the table above, add it to
   `category` in `src/i18n.rs` with a case in the
   `plural_categories_follow_cldr` test, and write the extra forms.
5. Run `cargo test -p rbx_studio i18n`: it fails on a key English doesn't
   have, on a placeable that doesn't match English's, or on a missing
   plural form.
6. Run the editor with `LANG=<code>` and look at the ribbon, Settings, Home,
   Properties and a dialog: longer text must not clip. Shorten the
   translation rather than widening the layout.

French puts a no-break space (U+00A0) before `:` `;` `?` `!` and inside
`« »`; a test checks it.

## Machine-translated drafts

`scripts/i18n-draft.py` drafts a new language from `en/` through a
[LibreTranslate](https://libretranslate.com) server you run yourself
(`pip install libretranslate`, then `libretranslate --load-only en,it`):

```sh
scripts/i18n-draft.py --languages              # what the server covers
scripts/i18n-draft.py --name Italiano it       # writes i18n/it/
```

The server is `--url`, else `$LIBRETRANSLATE_URL`, else
`http://localhost:5000`. Placeables, Roblox's names (CamelCase words,
`Class:Method`, backticked code), shortcuts, URLs and the glossary's kept
names go through untouched; a message whose protected parts don't come back
whole stays in English and is listed at the end. Every file starts with a
"Draft" comment and `language-name` ends in "(machine translated)", which is
what the picker shows until someone has reviewed the catalog and removed it.
The editor never talks to LibreTranslate. A draft has only `-one` and
`-other` plural forms, so a language with more needs them written by hand.
Its tests run with `python3 -m unittest scripts/test_i18n_draft.py`.

LibreTranslate (Argos models) translates English into German, Spanish,
French and Portuguese, including Brazilian Portuguese (`pt-BR`, `pb` on
older servers), but has no Breton.

## Adding a string

Add the English message to the area's file in `en/`, name it in code, and
add the translations to the same file in each other folder (a message left
out shows in English). The tests fail if the code names a key English
doesn't have, or if English has one nothing uses.

## Glossary

Roblox's own words for its core concepts, as its localized Creator Hub and
site use them (create.roblox.com/docs/<locale>/studio/ui-overview and the
publishing page). Breton has no Roblox localization: its column follows
Ofis Publik ar Brezhoneg's computing terms (TermOfis) where it has one.
Class, property, enum and service names (`Part`, `Workspace`,
`Anchored`) stay in English everywhere; this table is for the words around
them. Pirate (`en-x-pirate`) is for fun and free to play with anything but
Roblox's names.

| English | fr | de | es | pt-br | br |
|---|---|---|---|---|---|
| Place | emplacement | Ort | lugar | lugar | lec'h |
| Experience | expérience | Erlebnis | experiencia | experiência | c'hoari |
| Part | pièce | Teil | pieza | parte | pezh |
| Model | modèle | Modell | modelo | modelo | patrom |
| Script | script | Skript | script | script | skript |
| Explorer | Explorateur | Explorer | Explorador | Explorer | Ergerzher |
| Properties | Propriétés | Eigenschaften | Propiedades | Propriedades | Perzhioù |
| Toolbox | Boîte à outils | Toolbox | Caja de herramientas | Caixa de Ferramentas | Boest ostilhoù |
| Output | Sortie | Ausgabe | Salida | Saída | Ec'hankad |
| Command Bar | Barre de commande | Befehlszeile | Barra de comandos | Barra de Comandos | Barrenn urzhioù |
| Script Editor | éditeur de script | Skripteditor | Editor de scripts | Editor de Scripts | Aozer skriptoù |
| Asset | ressource | Asset | activo | ativo | danvez |
| Asset Manager | Gestionnaire de ressources | Asset-Manager | Administrador de activos | Gerenciador de Ativos | Merour danvezioù |
| Plugin | plugin | Plugin | plugin | plugin | lugant |
| Package | paquet | Paket | paquete | pacote | pakad |
| Terrain | terrain | Terrain | terreno | terreno | tirenn |
| Team Create | Team Create | Team Create | Team Create | Team Create | Team Create |
| Collaborate | collaborer | zusammenarbeiten | colaborar | colaborar | kenlabourat |
| Publish | Publier | Veröffentlichen | Publicar | Publicar | Embann |
| Save to Roblox | Enregistrer sur Roblox | Speichern bei Roblox | Guardar en Roblox | Salvar no Roblox | Enrollañ war Roblox |
| Publish to Roblox | Publier sur Roblox | Veröffentlichen bei Roblox | Publicar en Roblox | Publicar no Roblox | Embann war Roblox |
| Start place | emplacement de départ | Startort | lugar de inicio | lugar inicial | lec'h loc'hañ |
| Game Settings | Paramètres du jeu | Spieleinstellungen | Configuración del juego | Configurações do jogo | Arventennoù ar c'hoari |
| Creator Hub | Creator Hub | Creator Hub | Hub del Creador | Creator Hub | Creator Hub |
| Home (tab) | Accueil | Start | Inicio | Início | Degemer |
| Model (tab) | Modèle | Modell | Modelo | Modelo | Patrom |
| Toolbar | barre d’outils | Werkzeugleiste | barra de herramientas | barra de ferramentas | barrenn ostilhoù |
| Ribbon | ruban | Menüband | cinta | faixa de opções | seizenn |
| Play | Jouer | Spielen | Jugar | Jogar | C'hoari |
| Run | Exécuter | Ausführen | Ejecutar | Executar | Lañsañ |
| Stop | Arrêter | Stoppen | Detener | Parar | Paouez |
| Test | Tester | Testen | Probar | Testar | Amprouiñ |
| Group (verb) | Grouper | Gruppieren | Agrupar | Agrupar | Strollañ |
| Group (Roblox group) | groupe | Gruppe | grupo | grupo | strollad |
| Anchor | Ancrer | Verankern | Anclar | Ancorar | Eoriañ |
| Selection | sélection | Auswahl | selección | seleção | diuzad |
| Settings | Paramètres | Einstellungen | Configuración | Configurações | Arventennoù |
| Beta Features | Fonctionnalités bêta | Beta-Funktionen | Funciones beta | Recursos beta | Arc'hweladurioù beta |
| Undo / Redo | Annuler / Rétablir | Rückgängig / Wiederholen | Deshacer / Rehacer | Desfazer / Refazer | Dizober / Adober |

Address the user as French does with `vous`: German uses `Sie` (as Roblox's
German docs do), Spanish uses `tú` in neutral Latin American Spanish (no
`vosotros`), Brazilian Portuguese uses `você`, Breton uses `c'hwi`.
