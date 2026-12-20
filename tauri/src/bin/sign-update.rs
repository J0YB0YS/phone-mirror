// Signs latest.json for publish.ps1. The private key arrives on stdin as 64 hex characters and is never
// written to disk by this tool.
//   sign-update pub                  (key on stdin)  -> prints the public key
//   sign-update sign <file>          (key on stdin)  -> prints the signature of <file>
//   sign-update verify <file> <sig> [public key]     -> exit code 0 if the signature is good
#[path = "../updsig.rs"]
mod updsig;
use std::io::Read;

fn seed() -> [u8; 32] {
    let mut s = String::new();
    std::io::stdin().read_to_string(&mut s).expect("no key on stdin");
    let h: String = s.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    assert!(h.len() == 64, "key must be 64 hex characters");
    let mut k = [0u8; 32];
    for i in 0..32 { k[i] = u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).unwrap(); }
    k
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    match a.get(1).map(|s| s.as_str()) {
        Some("pub") => println!("{}", updsig::public_from_seed(&seed())),
        Some("sign") => {
            let data = std::fs::read(&a[2]).expect("can't read file");
            println!("{}", updsig::sign(&data, &seed()));
        }
        Some("verify") => {
            let data = std::fs::read(&a[2]).expect("can't read file");
            let sig = std::fs::read_to_string(&a[3]).unwrap_or_else(|_| a[3].clone());
            let ok = match a.get(4) { Some(pk) => updsig::verify_with(&data, &sig, pk), None => updsig::verify(&data, &sig) };
            println!("{}", if ok { "GOOD" } else { "BAD" });
            std::process::exit(if ok { 0 } else { 1 });
        }
        _ => { eprintln!("usage: sign-update pub | sign <file> | verify <file> <sig> [public key]"); std::process::exit(2); }
    }
}
