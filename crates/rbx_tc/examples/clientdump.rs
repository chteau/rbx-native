//! `clientdump <relay.txt>`: decodes what Studio itself sent (C>S, lane 1)
//! with the same item decoder, to learn the outgoing layouts.

use rbx_tc::items::Decoder;

fn main() {
    let log = std::fs::read_to_string(std::env::args().nth(1).expect("relay.txt")).unwrap();
    let mut d = Decoder::default();
    for l in log.lines().filter(|l| l.contains("MSG 4 [0, 0, 0, 1]")) {
        let hex = l.rsplit(' ').next().unwrap();
        let m: Vec<u8> = (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
            .collect();
        let c2s = l.contains(if std::env::var_os("SIDE_S").is_some() {
            "S>C"
        } else {
            "C>S"
        });
        if c2s && m.len() < 40 && m[0] == 0x83 && m.get(1) == Some(&0x23) {
            continue;
        }
        if c2s && !matches!(m[0], 0x83 | 0xa9 | 0x97 | 0x81) {
            continue;
        }
        let ms = l.split_whitespace().next().unwrap();
        match d.message(&m) {
            Ok(items) if !items.is_empty() && c2s => {
                let s = format!("{items:?}");
                println!("{ms} {} {}", m.len(), &s[..s.len().min(260)]);
                println!("   raw {}", &hex[..hex.len().min(200)]);
            }
            Err(e) if c2s => println!("{ms} ERR {e} raw {}", &hex[..hex.len().min(120)]),
            _ => {}
        }
    }
}
