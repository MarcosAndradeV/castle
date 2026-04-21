use anyhow::Result;
use wasmtime::*;

pub fn run(wasm_bytes: Vec<u8>) -> Result<()> {
    let engine = Engine::default();

    let module = Module::from_binary(&engine, &wasm_bytes)?;

    // Host functionality can be arbitrary Rust functions and is provided
    // to guests through a `Linker`.
    let mut linker = Linker::new(&engine);
    linker.func_wrap("core", "print_i32", |param: i32| {
        println!("{}", param);
    })?;
    linker.func_wrap("core", "print_bool", |param: i32| {
        println!("{}", param != 0);
    })?;
    linker.func_wrap(
        "core",
        "print_string",
        |mut caller: Caller<'_, ()>, param: i32| {
            if let Some(mem) = caller.get_export("memory").and_then(|e| e.into_memory()) {
                let data = mem.data(&caller);
                let ptr = param as usize;
                if ptr + 4 <= data.len() {
                    let len = u32::from_le_bytes(data[ptr..ptr + 4].try_into().unwrap()) as usize;
                    if ptr + 4 + len <= data.len() {
                        if let Ok(s) = std::str::from_utf8(&data[ptr + 4..ptr + 4 + len]) {
                            println!("{}", s);
                            return;
                        }
                    }
                }
            }
        },
    )?;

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
