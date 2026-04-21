# castle

A custom programming language (prototype) compiling to WebAssembly (WASM).

## Documentation

- [Language Guide](docs/LANGUAGE_GUIDE.md): Overview of Castle syntax, data types, and features.
- [Architecture Guide](docs/ARCHITECTURE.md): Details on the Lexer, Parser, and Compiler backend.
- **Internal API:** Generate rustdoc for `libcastle` by running `cargo doc --no-deps --open`.

## Example Syntax

```castle
import std/io

struct Person {
    name string
    age  int
}

fn make_person(name string, age int) Person {
  return Person {
    name: name
    age: age
  }
}

fn main() int {
    var message = "Hello, world!"
    var numbers = [1, 2, 3, 4, 5]

    var p = make_person("Alice", 30)
    
    print("%", p)

    for n in numbers {
      print("%\n", n)
    }

    var i = 0
    for i < 10 {
        i += 1
    }

    if i == 10 {
        return 0
    } else {
        return 1
    }
}
```

## Features

- **Types**: Base types (e.g. `int`, `string`, `bool`) and custom structs.
- **Arrays**: Denoted by `[]`, e.g., `int[]` and `[1, 2, 3]`.
- **Variables**: Declared with `var` (e.g., `var x = 5;`).
- **Structs**: Can contain fields and methods.
- **Control Flow**:
  - `if` / `else`
  - `for` loops (condition-based like `while`, or infinite loops)
  - `for ... in ...` for iteration
- **Functions**: Declared with `fn`. Can be standalone.
- **Imports**: Modules can be imported via `import path/to/module`.

## Usage

To run a `.cas` file:

```bash
cargo run <path_to_file.cas>
```
