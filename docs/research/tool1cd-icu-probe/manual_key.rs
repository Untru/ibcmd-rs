use ibcmd_filedb::{index::config_key, Collation};
use std::io::{self, BufRead, Write};
fn main() {
    let input = io::stdin();
    let mut output = io::BufWriter::new(io::stdout());
    for line in input.lock().lines() {
        let line = line.unwrap();
        let fields: Vec<&str> = line.split('\t').collect();
        assert_eq!(fields.len(), 4);
        let bytes: Vec<u8> = fields[2].as_bytes().chunks_exact(2)
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap()).collect();
        let name = String::from_utf8(bytes).unwrap();
        let part_no: u32 = fields[3].parse().unwrap();
        match Collation::for_locale(fields[1]) {
            None => writeln!(output, "{}\tREFUSED_LOCALE", fields[0]).unwrap(),
            Some(collation) => match config_key(collation, &name, part_no) {
                Err(error) => writeln!(output, "{}\tREFUSED_NAME\t{}", fields[0], error).unwrap(),
                Ok(key) => {
                    let hex: String = key.iter().map(|b| format!("{b:02x}")).collect();
                    writeln!(output, "{}\tKEY\t{}", fields[0], hex).unwrap();
                }
            }
        }
    }
}
