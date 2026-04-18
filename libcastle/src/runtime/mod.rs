use anyhow::Result;
use wasmtime::*;

pub fn run(wasm_bytes: Vec<u8>) -> Result<()> {
    let engine = Engine::default();

    let module = Module::from_binary(&engine, &wasm_bytes)?;

    // Host functionality can be arbitrary Rust functions and is provided
    // to guests through a `Linker`.
    let mut linker = Linker::new(&engine);
    linker.func_wrap("core", "print", |param: i64| {
        println!("{param}");
    })?;

    // All wasm objects operate within the context of a "store". Each
    // `Store` has a type parameter to store host-specific data
    let mut store: Store<()> = Store::new(&engine, ());

    // Instantiation of a module requires specifying its imports and then
    // afterwards we can fetch exports by name, as well as asserting the
    // type signature of the function with `get_typed_func`.
    let instance = linker.instantiate(&mut store, &module)?;
    let main = instance.get_typed_func::<(), ()>(&mut store, "main")?;

    // And finally we can call the wasm!
    main.call(&mut store, ())?;

    Ok(())
}
