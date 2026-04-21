# Castle Architecture Guide

This guide provides an overview of how the Castle programming language is parsed and compiled into WebAssembly (WASM). It is intended for contributors and developers working on the `libcastle` codebase.

## Overview

The Castle compilation pipeline follows a standard two-stage process:
1. **Frontend (Syntax):** Lexing the source code into tokens, and parsing those tokens into an Abstract Syntax Tree (AST).
2. **Backend (Compiler):** Traversing the AST and emitting WebAssembly instructions using the `wasm-encoder` crate.

---

## 1. Frontend (`libcastle/src/syntax/`)

The frontend is responsible for understanding Castle source code.

### 1.1 Lexer
Castle relies on the external `lex_just_parse` crate for lexical analysis. The lexer reads the raw string source and converts it into a stream of `Token`s, handling whitespace, comments, and identifiers. Keywords are configured during the initialization of the `ModuleParser`.

### 1.2 Abstract Syntax Tree (`ast.rs`)
The AST represents the hierarchical structure of a Castle program.
- **`Decl`**: Top-level constructs like function definitions and imports.
- **`Stmt`**: Executable statements like variable declarations (`VarDeclStmt`), loops (`ForStmt`), conditionals (`IfStmt`), and return statements.
- **`Expr`**: Expressions that evaluate to a value, such as literals, function calls, and binary operations.
- **`Type`**: The type system representation, including primitives (e.g., `Int`, `String`) and compound types (e.g., `Array`).

### 1.3 Parser (`parser.rs`)
The parser is a recursive descent parser that consumes the token stream from the lexer and builds the AST. It uses Pratt parsing (via `parse_expr_with_precedence` and `parse_infix`) to handle operator precedence correctly.

**Key Entry Points:**
- `ModuleParser::run(file_path)`: Opens a file, lexes it, and runs the parser.
- `parse_decl`: Routes tokens to specific parsers (e.g., `parse_fn` for functions).
- `parse_stmt`: Parses block statements, variable declarations, and control flow.

---

## 2. Backend (`libcastle/src/compiler/`)

The backend takes the AST and translates it into a WebAssembly binary. It is completely housed in `compiler/mod.rs`.

### 2.1 WebAssembly Encoding
We use the `wasm-encoder` crate from the Bytecode Alliance. This crate allows us to build WebAssembly modules section by section (Types, Imports, Functions, Memory, Globals, Exports, Code, Data).

### 2.2 `CompilerContext`
The `CompilerContext` struct holds the state of the compilation process. It maintains:
- The `wasm_encoder::Module` being built.
- The next available local variable index and data offsets.
- **Scopes:** A stack of `HashMap`s mapping Castle variable names to their `VariableInfo` (WASM local index, and type info).
- **Control Stack:** A stack of `ControlBlock`s (Loop, Block, If) used to resolve `break` and `continue` jumps.
- **Registry:** A map of function signatures to resolve function calls and validate arguments.

### 2.3 Compilation Phases

#### Module Compilation (`compile_wasm_module`)
1. Iterates over all top-level declarations in the `AstModule`.
2. First, registers function signatures (for recursion support).
3. Then, compiles each function body, creating locals and pushing WASM instructions.
4. Assembles the final `Module` and returns the bytes.

#### Statement Compilation (`compile_stmt`)
Translates AST statements into WASM control flow.
- **`VarDecl`**: Evaluates the right-hand side, allocates a local index via `ctx.declare_var`, and emits `LocalSet`.
- **`IfStmt` / `ForStmt`**: Uses WASM's structured control flow (`Block`, `Loop`, `If`, `Else`, `Br`, `BrIf`). The context tracks the depth of loops so `break` and `continue` know which block to jump to.

#### Expression Compilation (`compile_expr`)
Evaluates expressions and leaves the result on the WASM stack. Returns the inferred Castle `Type` to facilitate type checking.
- **Literals**: Emits `I32Const` or `I64Const`.
- **Strings**: Writes the UTF-8 bytes to the WebAssembly Data section and leaves the data offset (a pointer) on the stack.
- **Variables**: Looks up the local index and emits `LocalGet`.
- **Binary Ops**: Compiles the left side, compiles the right side, and emits the corresponding arithmetic or comparison instruction (e.g., `I32Add`).

### 2.4 Linear Memory
WASM does not have a garbage collector. We use a single Memory section. 
Currently, the compiler sets up a `heap_ptr` global variable. 
When an array or string is allocated dynamically, the heap pointer is incremented. There is currently no `free()` equivalent.

---

## 3. Adding a New Feature

To add a new language construct (e.g., a `while` loop):

1. **AST:** Add a new variant to `Stmt` in `ast.rs`.
2. **Parser:** Update `parse_stmt` in `parser.rs` to recognize the keyword and parse the condition and body.
3. **Compiler:** Update `compile_stmt` in `compiler/mod.rs` to match the new AST node and emit the appropriate `Block`/`Loop` WASM instructions.
4. **Documentation:** Add the new syntax to `LANGUAGE_GUIDE.md` and `README.md`.
