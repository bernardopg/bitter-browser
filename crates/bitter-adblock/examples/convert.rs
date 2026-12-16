//! Converts an Adblock Plus list to WebKit content blocker JSON: the network
//! rules on standard output, the element hiding rules in a second file.
//! `cargo run -p bitter-adblock --example convert -- list.txt hiding.json > rules.json`
fn main() {
    let mut args = std::env::args().skip(1);
    let path = args
        .next()
        .expect("usage: convert <list.txt> [hiding.json]");
    let list = std::fs::read_to_string(&path).expect("readable list");
    let conversion = bitter_adblock::convert(&list);
    eprintln!(
        "{} rules, {} hiding rules, {} filters skipped",
        conversion.rules, conversion.hiding.rules, conversion.skipped
    );
    if let Some(hiding) = args.next() {
        std::fs::write(hiding, &conversion.hiding.json).expect("writable hiding file");
    }
    println!("{}", conversion.json);
}
