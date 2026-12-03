import { useEffect } from "react";

// The builder's markup. builder.js fills and drives it imperatively, so it is
// loaded once the island has hydrated and React never re-renders it.
export default function ThemeBuilder() {
  useEffect(() => {
    import("./builder.js");
  }, []);
  return (
    <div className="tb">
      <aside className="tb-side" aria-label="Theme settings">
        <header className="tb-head">
          <h1>Theme builder</h1>
          <p>Pick colours, sizes and effects, watch the editor change on the right, then download the theme as a .zip.</p>
          <div className="tb-row">
            <span className="tb-label" id="base-label" title="Your own changes stay on top when you switch">Start from</span>
            <div className="seg" role="group" aria-labelledby="base-label" id="base">
              <button type="button" data-base="default">Default</button>
              <button type="button" data-base="light">Light</button>
              <button type="button" data-base="high-contrast">High contrast</button>
              <button type="button" data-base="roblox-studio-dark">Roblox Studio Dark</button>
              <button type="button" data-base="roblox-studio-light">Roblox Studio Light</button>
            </div>
          </div>
          <div className="tb-actions">
            <label className="btn ghost" htmlFor="open-zip">Open a theme .zip</label>
            <input type="file" id="open-zip" accept=".zip,application/zip" hidden />
            <button type="button" className="btn ghost" id="reset">Start over</button>
          </div>
          <p className="tb-msg" id="msg" role="status" aria-live="polite"></p>
        </header>

        <section className="tb-sec">
          <h2>Details</h2>
          <div className="tb-grid">
            <label>Name<input id="m-name" maxLength="60" autoComplete="off" /></label>
            <label>Author<input id="m-author" maxLength="60" placeholder="@you" autoComplete="off" /></label>
          </div>
          <label>Description<textarea id="m-description" rows="2" maxLength="300"></textarea></label>
          <div className="tb-grid">
            <label>Version<input id="m-version" maxLength="20" autoComplete="off" /></label>
            <label>Folder name<input id="m-id" maxLength="60" autoComplete="off" spellCheck={false} /></label>
          </div>
        </section>

        <section className="tb-sec">
          <h2>Colours</h2>
          <div id="essentials" className="tokens"></div>
          <details className="tb-more" id="all-colours">
            <summary>Every colour <span className="count" id="colour-count"></span></summary>
            <input type="search" id="colour-filter" className="filter" placeholder="Filter tokens" aria-label="Filter colour tokens" />
            <div id="colour-groups"></div>
          </details>
        </section>

        <section className="tb-sec">
          <h2>Sizes</h2>
          <div className="slider-row">
            <label htmlFor="corners">Corners</label>
            <input type="range" id="corners" min="0" max="14" step="0.5" />
            <output id="corners-out"></output>
          </div>
          <div className="slider-row">
            <label htmlFor="textsize">Text size</label>
            <input type="range" id="textsize" min="10" max="15" step="0.5" />
            <output id="textsize-out"></output>
          </div>
          <div className="slider-row">
            <label htmlFor="density">Row height</label>
            <input type="range" id="density" min="20" max="36" step="1" />
            <output id="density-out"></output>
          </div>
          <details className="tb-more">
            <summary>Every size <span className="count" id="size-count"></span></summary>
            <div id="size-list" className="sizes"></div>
          </details>
        </section>

        <section className="tb-sec">
          <h2>Look</h2>
          <div className="tb-row">
            <span className="tb-label" id="mode-label">Mode</span>
            <div className="seg" role="group" aria-labelledby="mode-label" id="mode">
              <button type="button" data-v="dark">Dark</button>
              <button type="button" data-v="light">Light</button>
            </div>
          </div>
          <p className="hint">Picks the text boxes, menus and code colours that match your background.</p>
          <div className="tb-row">
            <span className="tb-label" id="icons-label">Ribbon icons</span>
            <div className="seg" role="group" aria-labelledby="icons-label" id="icons">
              <button type="button" data-v="outline">Outline</button>
              <button type="button" data-v="colour">Full colour</button>
            </div>
          </div>
          <p className="hint">Full colour draws the ribbon with RbxNative's two-tone icon set, like the Roblox Studio themes. Settings › Appearance › Icon style can still override it per person.</p>
          <div className="tb-row">
            <span className="tb-label" id="window-label">Window</span>
            <div className="seg" role="group" aria-labelledby="window-label" id="window">
              <button type="button" data-v="opaque">Solid</button>
              <button type="button" data-v="transparent">See-through</button>
              <button type="button" data-v="blurred">Blurred</button>
            </div>
          </div>
          <p className="hint" id="window-hint">See-through lets your desktop show through the panels, Blurred frosts it: on Windows, macOS, KDE and GNOME on X11. Other Linux desktops show it see-through.</p>
          <div className="slider-row">
            <label htmlFor="panel-alpha" title="The opacity of Background and Panels">Panel opacity</label>
            <input type="range" id="panel-alpha" min="0.2" max="1" step="0.01" />
            <output id="panel-alpha-out"></output>
          </div>
          <p className="hint">Below 100%, whatever is behind the panels (your desktop, a background image) shows through.</p>
          <div className="tb-row">
            <label className="check"><input type="checkbox" id="glow-on" /> Glow on hover</label>
          </div>
          <div id="glow-box" className="sub-box" hidden>
            <div id="glow-colour" className="tokens"></div>
            <div className="slider-row">
              <label htmlFor="glow-radius">Glow size</label>
              <input type="range" id="glow-radius" min="0" max="64" step="1" />
              <output id="glow-radius-out"></output>
            </div>
          </div>
          <div className="tb-row">
            <span className="tb-label">Background image</span>
            <div className="tb-actions tight">
              <label className="btn ghost small" htmlFor="bg-file">Choose</label>
              <input type="file" id="bg-file" accept="image/png,image/jpeg,image/webp,image/gif" hidden />
              <button type="button" className="btn ghost small" id="bg-clear" hidden>Remove</button>
            </div>
          </div>
          <div id="bg-box" className="sub-box" hidden>
            <p className="hint" id="bg-name"></p>
            <div className="slider-row">
              <label htmlFor="bg-opacity">Opacity</label>
              <input type="range" id="bg-opacity" min="0" max="1" step="0.05" />
              <output id="bg-opacity-out"></output>
            </div>
            <div className="tb-row">
              <span className="tb-label" id="fit-label">Fit</span>
              <div className="seg" role="group" aria-labelledby="fit-label" id="bg-fit">
                <button type="button" data-v="cover">Cover</button>
                <button type="button" data-v="contain">Contain</button>
                <button type="button" data-v="fill">Stretch</button>
              </div>
            </div>
            <div className="slider-row">
              <label htmlFor="bg-blur">Blur</label>
              <input type="range" id="bg-blur" min="0" max="64" step="1" />
              <output id="bg-blur-out"></output>
            </div>
            <div className="tb-row">
              <span className="tb-label" id="layer-label">Layer</span>
              <div className="seg" role="group" aria-labelledby="layer-label" id="bg-layer">
                <button type="button" data-v="behind">Behind panels</button>
                <button type="button" data-v="over">Over everything</button>
              </div>
            </div>
            <p className="hint">Behind sits under the panels and shows through as much as Panel opacity lets it. Blur frosts the image so text on the panels stays readable.</p>
          </div>
        </section>

        <section className="tb-sec">
          <h2>Fonts</h2>
          <p className="hint">Optional. Upload each weight you want (regular, medium, semibold, bold) as .ttf or .otf. Without files the editor keeps Manrope and JetBrains Mono.</p>
          <div className="font-slot" data-slot="ui">
            <div className="tb-row"><span className="tb-label">Interface</span><label className="btn ghost small" htmlFor="font-ui">Add files</label><input type="file" id="font-ui" accept=".ttf,.otf,.ttc,font/ttf,font/otf" multiple hidden /></div>
            <ul className="files" id="font-ui-list"></ul>
          </div>
          <div className="font-slot" data-slot="mono">
            <div className="tb-row"><span className="tb-label">Code</span><label className="btn ghost small" htmlFor="font-mono">Add files</label><input type="file" id="font-mono" accept=".ttf,.otf,.ttc,font/ttf,font/otf" multiple hidden /></div>
            <ul className="files" id="font-mono-list"></ul>
          </div>
        </section>

        <section className="tb-sec">
          <h2>Installing it</h2>
          <details className="tb-more" open>
            <summary>After you download</summary>
            <ol className="steps">
              <li>Unzip it into the themes folder, so you get <code>themes/<span className="theme-id"></span>/manifest.json</code>:
                <ul>
                  <li>Linux and macOS: <code>~/.config/rbx-native/themes/</code></li>
                  <li>Windows: <code>%APPDATA%\rbx-native\themes\</code></li>
                </ul>
              </li>
              <li>In RbxNative, open Settings › Appearance › Theme and click its card. No restart needed.</li>
              <li>To share it, put the folder's files in a GitHub repository. Anyone can then use <strong>Install from GitHub</strong> with the repository link.</li>
            </ol>
          </details>
        </section>
        <div className="tb-export">
          <p className="tb-msg" id="export-msg" role="status" aria-live="polite"></p>
          <button type="button" className="btn primary" id="download">Download theme .zip</button>
        </div>
      </aside>

      <main className="tb-main" aria-label="Live preview">
        <div className="pv-bar">
          <span className="pv-title">Live preview</span>
          <span className="pv-tools"><button type="button" className="btn ghost small" id="wallpaper" hidden title="Pick another made-up desktop">New wallpaper</button>
          <div className="seg small" role="group" aria-label="Preview view" id="pv-view">
            <button type="button" data-v="place">Place</button>
            <button type="button" data-v="script">Script</button>
          </div></span>
        </div>
        <div className="pv-stage" id="stage">
          <div className="pv-scale" id="scale">
            <div className="desk" id="desk">
              <div className="ed" id="ed"></div>
            </div>
          </div>
        </div>
        <p className="pv-note">A close copy of the editor drawn in the browser. Text boxes, menus and code colours follow the mode you pick, as in the editor.</p>
      </main>
    </div>
  );
}
