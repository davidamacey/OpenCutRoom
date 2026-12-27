//! The engine's client against a fake engine on loopback.

use std::fmt::Write as _;
use std::path::Path;

use sha2::{Digest, Sha256};

#[test]
fn the_copied_contract_is_the_one_the_pin_names() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("proto");
    let pin = std::fs::read_to_string(folder.join("engine.pin")).unwrap();
    let files: Vec<_> = pin.lines().filter_map(|line| line.split_once("  ")).collect();
    assert_eq!(files.len(), 2, "{files:?}");
    for (sum, file) in files {
        let digest = Sha256::digest(std::fs::read(folder.join(file)).unwrap());
        let hex = digest.iter().fold(String::new(), |mut hex, byte| {
            write!(hex, "{byte:02x}").unwrap();
            hex
        });
        assert_eq!(sum, hex, "{file}");
    }
}
