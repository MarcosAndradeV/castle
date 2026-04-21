# Castle Language Guide

Welcome to the Castle Language Guide! This document provides an overview of Castle's syntax, data types, and control flow. Castle is designed to be a simple, statically typed language that compiles directly to WebAssembly (WASM).

> [!NOTE]
> Castle is currently a prototype. While the parser understands a broad range of syntax, the WebAssembly compiler backend is actively under development. Some features described here might not yet be fully executable.

## Table of Contents
1. [Hello World](#hello-world)
2. [Data Types](#data-types)
3. [Variables](#variables)
4. [Control Flow](#control-flow)
5. [Functions](#functions)
6. [Data Structures](#data-structures)

---

## Hello World

A simple program in Castle looks like this:

```castle
import std/io

fn main() int {
    print("Hello, World!")
    return 0
}
```

## Data Types

Castle supports a core set of primitive types and arrays.

### Primitives
- **`int`**: 32-bit signed integer.
- **`int64`**: 64-bit signed integer.
- **`uint`**: 32-bit unsigned integer.
- **`uint64`**: 64-bit unsigned integer.
- **`string`**: A UTF-8 string literal.
- **`bool`**: A boolean value (`true` or `false`).

### Arrays
Arrays are declared using square brackets. All elements in an array must be of the same type.

```castle
var numbers = [1, 2, 3, 4, 5]
var strings = ["apple", "banana"]
```

You can access array elements using the index operator (0-indexed):
```castle
var first = numbers[0]
```

## Variables

Variables are declared using the `var` keyword. You can optionally specify the type, or let the compiler infer it from the expression on the right-hand side.

```castle
// Inferred type (int)
var age = 30

// Explicit type
var name string = "Alice"
```

## Control Flow

### If / Else Statements

Castle supports standard `if` and `else` blocks. The condition must evaluate to a `bool`.

```castle
if age >= 18 {
    print("Adult")
} else {
    print("Minor")
}
```

### Loops

Castle uses the `for` keyword for all loops.

#### Infinite Loop
A `for` loop without a condition will loop infinitely until a `break` statement is encountered.

```castle
var i = 0
for {
    if i == 5 {
        break
    }
    i += 1
}
```

#### Conditional Loop
Equivalent to a `while` loop in other languages.

```castle
var count = 10
for count > 0 {
    print("%\n", count)
    count -= 1
}
```

#### For-Each Loop
You can iterate over an array using `foreach ... in`.

```castle
var items = [10, 20, 30]
foreach item in items {
    print("%\n", item)
}
```

## Functions

Functions are declared using the `fn` keyword.

```castle
fn add(a int, b int) int {
    return a + b
}
```

### Recursion
By default, functions are not recursive. If you need a function to call itself, use the `fn rec` syntax.

```castle
fn rec factorial(n int) int {
    if n == 0 {
        return 1
    }
    return n * factorial(n - 1)
}
```

## Data Structures

> [!WARNING]
> Structs and methods are currently parsed by the frontend but are pending implementation in the WebAssembly compiler backend.

Castle allows defining custom data structures using the `struct` keyword.

```castle
struct Person {
    name string
    age int
}
```
