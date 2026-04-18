use anyhow::Result;
use std::env;

use libcastle::runtime;
use libcastle::compiler;
use libcastle::syntax::parser::ModuleParser;

fn main() -> Result<()> {
    let mut args = env::args().skip(1);

    let input_path = if let Some(input_path) = args.next() {
        input_path
    } else {
        eprintln!("Usage: chs <file.chs>");
        eprintln!("ERROR: no input is provided");
        return Ok(());
    };

    let module = ModuleParser::run(input_path.into())?;

    let wasm_bytes = compiler::compile_wasm_module(&module).map_err(|e| anyhow::anyhow!(e))?;

    if false && cfg!(debug_assertions) {
        std::fs::write("output.wasm", &wasm_bytes).expect("Failed to write to disk");
        println!("Successfully compiled binary to output.wasm!");
    }

    runtime::run(wasm_bytes)?;

    Ok(())
}
