//! `build_entry <capture dir> <release>` prints the `builds.json` entry for a
//! Studio join recorded with `tools/tc-capture` (`relay.txt` and `tap.hex`).
//! Paste it at the end of `crates/rbx_tc/builds.json`. Prints no tickets.

use std::path::Path;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (Some(dir), Some(release)) = (a.get(1), a.get(2)) else {
        eprintln!("usage: build_entry <capture dir> <release, like 0.751>");
        std::process::exit(2);
    };
    let release: String = release.split('.').take(2).collect::<Vec<_>>().join(".");
    match rbx_tc::capture::build(Path::new(dir), &release) {
        Ok(b) => {
            if let Some(old) = rbx_tc::builds::Builds::compiled().get(&release) {
                // Bytes 26..29 of the hello block change with every connection.
                let mut hello = b.hello;
                hello[26..29].copy_from_slice(&old.hello[26..29]);
                if *old != (rbx_tc::builds::Build { hello, ..b.clone() }) {
                    eprintln!("note: builds.json already has different {release} values");
                }
            }
            println!("{}", serde_json::to_string_pretty(&b.entry()).unwrap());
        }
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
