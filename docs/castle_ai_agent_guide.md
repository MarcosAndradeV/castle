# Castle Codebase Guide for AI Agents

Welcome, AI Agent! This guide is designed to provide you with the necessary context, architectural understanding, and development priorities to effectively assist the user with the `castle` project.

## 1. Project Overview

**Castle** is a custom programming language prototype currently in active development. It features a modern, statically typed syntax (resembling Go/Rust) and is being built to compile directly to **WebAssembly (WASM)**.

While the frontend (lexer/parser) is relatively robust and capable of parsing many language constructs, the backend (compiler/code generator) is in its infancy.

## 2. Directory Structure & Architecture

The project is structured as a Rust Cargo workspace. The core logic resides in the `libcastle` crate.

### `libcastle/src/syntax/` (Frontend)
- **Lexer**: Relies on a crate called `lex_just_parse`.
- **`ast.rs`**: Defines the Abstract Syntax Tree. It contains a complete definition of the language's expected structures, including:
  - Declarations (`Decl`): Directives, Imports, Functions.
  - Statements (`Stmt`): Variable declarations, if/else, for loops, return statements.
  - Expressions (`Expr`): Binary/Unary operations, function calls, method calls, literals, arrays.
- **`parser.rs`**: Transforms the token stream into the AST. The parser currently supports most of the syntax outlined in the project's `README.md`.

### `libcastle/src/compiler/` (Backend)
- **`mod.rs`**: Handles the translation from the AST to a WebAssembly binary.
- **Dependencies**: Uses the `wasm-encoder` crate to build the WASM module sections (Types, Imports, Functions, Exports, Codes, etc.).
- **Current State**: Highly incomplete. The vast majority of AST nodes in `compile_stmt` and `compile_expr` are currently stubbed out with `todo!()` macros. It currently only successfully compiles:
  - Integer constants (`I64Const`).
  - Binary addition (`I64Add`).
  - Function calls (specifically an imported `print` function).

## 3. Immediate Development Priorities

As an AI agent, if the user asks you to implement a feature or "make a code work", your primary focus will likely be on **WASM Code Generation**.

### The Missing Pieces (`compiler/mod.rs`)
The biggest immediate task is replacing the `todo!()` macros in the compiler with actual WebAssembly instructions. Be prepared to implement:
- **Local Variables**: Mapping string identifiers from `VarDeclStmt` to WASM local indices, and emitting `LocalGet` / `LocalSet` instructions.
- **Control Flow**: Translating `IfStmt`, `ForStmt`, and `BlockStmt` into WASM `Block`, `Loop`, `Br` (branch), and `BrIf` (branch if) instructions.
- **Functions**: Supporting user-defined functions by translating `FunctionDecl` into `wasm_encoder::Function` objects and managing their parameter and local definitions.
- **Memory**: The language supports structs and arrays, which will require setting up linear memory, managing a stack pointer or heap, and emitting `I32Load`/`I32Store` instructions.

## 4. Workflows for Common Tasks

### Adding a New Language Feature
When asked to introduce new syntax or capabilities:
1. **Update AST**: Add the new structures to `libcastle/src/syntax/ast.rs` and update precedence if necessary.
2. **Update Parser**: Implement the parsing logic in `libcastle/src/syntax/parser.rs`.
3. **Update Compiler**: Add the WASM generation logic in `libcastle/src/compiler/mod.rs`.
4. **Documentation**: Ensure the `README.md` syntax examples are updated.

### Compiling and Testing
- A sample file is provided at `examples/hello.cas`.
- The user runs the compiler using `cargo run <path_to_file.cas>`.
- The output is written to `output.wasm` in the root directory.

## 5. WebAssembly Specifics to Remember
- Currently, the compiler treats basic numeric operations as 64-bit integers (`I64`).
- WebAssembly is a stack machine. You must ensure that expressions leave the correct number of values on the stack, and statements leave the stack clean.
- The `CompilerContext` struct manages the state of the WASM module being built. You will need to mutate it to add new functions, locals, or imports.
