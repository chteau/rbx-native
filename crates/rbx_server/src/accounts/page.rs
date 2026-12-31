//! What the server shows in a player's browser. Plain pages: no scripts, and
//! nothing from anywhere else.

use rbx_player::together::Login;

pub const STYLE: &str = "\
:root{color-scheme:light dark;--back:#f4f4f6;--card:#fff;--text:#1c1c22;--quiet:#5c5c68;--line:#d9d9e0;--press:#1c1c22;--on:#fff}\
@media(prefers-color-scheme:dark){:root{--back:#131318;--card:#1d1d24;--text:#f2f2f5;--quiet:#a3a3b0;--line:#33333d;--press:#f2f2f5;--on:#131318}}\
*{box-sizing:border-box}\
body{margin:0;min-height:100vh;display:flex;align-items:center;justify-content:center;padding:24px;background:var(--back);color:var(--text);font:16px/1.5 system-ui,sans-serif}\
main{width:100%;max-width:440px;padding:32px;background:var(--card);border:1px solid var(--line);border-radius:14px}\
h1{margin:0 0 12px;font-size:22px;line-height:1.3}\
p,ul{margin:0 0 16px;color:var(--quiet)}\
ul{padding-left:20px}\
.code{margin:20px 0;color:var(--text);font:700 40px/1.2 ui-monospace,monospace;letter-spacing:.16em}\
.press{display:block;width:100%;margin:0 0 10px;padding:13px 16px;border:0;border-radius:9px;background:var(--press);color:var(--on);font:600 16px/1.3 system-ui,sans-serif;text-align:center;text-decoration:none;cursor:pointer}\
.press:focus-visible{outline:3px solid #6a8cff;outline-offset:2px}\
small{color:var(--quiet)}";

pub fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// `inside` is HTML; `title` is text.
fn page(title: &str, inside: &str) -> String {
    let title = escaped(title);
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <meta name=\"robots\" content=\"noindex\"><title>{title}</title>\
         <link rel=\"stylesheet\" href=\"/style.css\"></head>\
         <body><main><h1>{title}</h1>{inside}</main></body></html>"
    )
}

/// A heading and a line, for when something is over or went wrong.
pub fn says(title: &str, text: &str) -> String {
    page(title, &format!("<p>{}</p>", escaped(text)))
}

/// The code to type in `game`.
pub fn code(game: &str, code: &str) -> String {
    let game = escaped(game);
    page(
        "Almost there",
        &format!(
            "<p>Go back to {game} and type this code there:</p>\
             <p class=\"code\">{code}</p>\
             <p>Only type it in your own game, and don't tell it to anybody. Whoever asks you \
             for it wants your account.</p>\
             <small>You didn't press \"Log in\" in {game}? Then close this page.</small>"
        ),
    )
}

/// The page to delete an account from outside of the game.
pub fn delete(game: &str, contact: &str, logins: &[Login]) -> String {
    let buttons: String = (logins.iter())
        .map(|login| {
            format!(
                "<a class=\"press\" href=\"/delete/{}\">Log in with {}</a>",
                login.name().to_lowercase(),
                login.name()
            )
        })
        .collect();
    let who = match contact {
        "" => String::new(),
        contact => format!("<small>{}: {}</small>", escaped(game), escaped(contact)),
    };
    page(
        &format!("Delete your {game} account"),
        &format!(
            "<p>Log in the way you do in the game. You're asked once more before anything is \
             deleted. You don't need the game installed.</p>\
             <p>This deletes:</p>\
             <ul><li>the link between your login and your player</li>\
             <li>everything the game saved for your player</li></ul>\
             <p>Nothing of the account is kept. It can take until the next time the game's \
             server runs until the saves are gone.</p>{buttons}{who}"
        ),
    )
}

/// The last question; `word` is what makes the press this browser's.
pub fn sure(game: &str, login: Login, word: &str) -> String {
    page(
        &format!("Delete your {game} account?"),
        &format!(
            "<p>Your {} login is unlinked, and everything the game saved for your player is \
             deleted. Nobody can bring it back.</p>\
             <form method=\"post\" action=\"/delete/yes\">\
             <input type=\"hidden\" name=\"word\" value=\"{}\">\
             <button class=\"press\">Delete it</button></form>\
             <small>Close this page to keep it.</small>",
            login.name(),
            escaped(word)
        ),
    )
}
