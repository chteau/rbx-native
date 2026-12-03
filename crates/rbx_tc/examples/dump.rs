//! `dump <relay.txt> [id]`: lists the server's lane-1 packets of a relay capture
//! (decompressed), or hex-dumps those with the given id.
use rbx_tc::packet;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let want = a
        .get(2)
        .map(|s| u8::from_str_radix(s.trim_start_matches("0x"), 16).unwrap());
    let mut n = 0;
    for l in std::fs::read_to_string(&a[1]).unwrap().lines() {
        if !l.contains("S>C MSG 4 [0, 0, 0, 1]") {
            continue;
        }
        let h = l.rsplit(' ').next().unwrap();
        let m: Vec<u8> = (0..h.len() / 2)
            .map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap())
            .collect();
        let p = match packet::unwrap(&m) {
            Ok(p) => p,
            Err(e) => {
                println!("#{n} unwrap error {e}");
                n += 1;
                continue;
            }
        };
        match want {
            None => println!("#{n} id {:#04x} {} bytes (wire {})", p[0], p.len(), m.len()),
            Some(0x97) if p[0] == 0x97 => {
                let raw = packet::zstd(&p[9..]).unwrap();
                println!("header {:02x?} decompressed {} bytes", &p[..9], raw.len());
                std::fs::write("/tmp/claude-1000/schema.bin", &raw).ok();
            }
            Some(w) if p[0] == w => println!(
                "#{n} {}",
                p.iter().map(|x| format!("{x:02x}")).collect::<String>()
            ),
            _ => {}
        }
        n += 1;
    }
}
