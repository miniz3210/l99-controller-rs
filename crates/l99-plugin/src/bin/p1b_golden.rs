//! Read-only P1b Golden B gate. No firmware writes or device access.
use l99_fw::hash::sha256_hex;
use l99_fw::interface::{InterfaceFile,Profile};
fn main(){if let Err(e)=run(){eprintln!("P1B_GOLDEN_RESULT=BLOCKED: {}",e);std::process::exit(3)}}
fn run()->Result<(),String>{
 let args:Vec<String>=std::env::args().skip(1).collect();
 if args.len()!=6 || args[0]!="--r4" || args[2]!="--golden" || args[4]!="--report" {return Err("usage: --r4 <R4.bin> --golden <GoldenB.bin> --report <file>".into());}
 let r4=std::fs::read(&args[1]).map_err(|e|e.to_string())?;
 let b=std::fs::read(&args[3]).map_err(|e|e.to_string())?;
 const R4:&str="10147E76763EFFC30E0428FB94243FEA6D7D8E59352E34DFD40B7D5CB196BDC7";
 const GOLD:&str="2C23E18D16C25B8E8FCCE51A513419131EAC5943140ADB19D666E440247E70AE";
 if sha256_hex(&r4)!=R4 || sha256_hex(&b)!=GOLD{return Err("image SHA-256 mismatch (R4 or Golden B)".into());}
 let mut profile=Profile::screen_a();profile.stock_sha256=None;profile.anchor=None;
 let a=InterfaceFile::open_with(r4,profile.clone()).map_err(|e|e.to_string())?;
 let z=InterfaceFile::open_with(b,profile).map_err(|e|e.to_string())?;
 let lines=l99_fw::p1b_gate::golden_b_gate(&a,&z).map_err(|e|e.to_string())?;
 let mut text=lines.join("\n");text.push_str("\nP1B_GOLDEN_RESULT=PASS\n");
 std::fs::write(&args[5],text).map_err(|e|e.to_string())?;
 println!("P1B_GOLDEN_RESULT=PASS");Ok(())
}
