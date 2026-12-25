use canonical_core::journal::{Record,State};
use std::io::BufRead;
fn main() -> Result<(),Box<dyn std::error::Error>> {
    let path=std::env::args().nth(1).ok_or("journal path required")?;
    let mut reader=std::io::BufReader::new(std::fs::File::open(path)?);
    let mut bytes=vec![];let mut state=State::default();
    loop {
        bytes.clear();if reader.read_until(b'\n',&mut bytes)?==0 {break;}
        state.apply(&Record::from_line(&bytes)?);
        println!("{}",serde_json::to_string(&state)?);
    }
    Ok(())
}
