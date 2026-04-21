:i count 9
:b shell 33
cargo -q run -- tests/test_if.cas
:i returncode 0
:b stdout 4
1
2

:b stderr 0

:b shell 37
cargo -q run -- tests/test_locals.cas
:i returncode 0
:b stdout 5
10
5

:b stderr 0

:b shell 43
cargo -q run -- tests/test_locals_error.cas
:i returncode 1
:b stdout 0

:b stderr 30
Error: Undeclared variable: x

:b shell 36
cargo -q run -- tests/test_loops.cas
:i returncode 0
:b stdout 5
6
16

:b stderr 0

:b shell 38
cargo -q run -- tests/test_strings.cas
:i returncode 1
:b stdout 0

:b stderr 39
Error: Unknown function 'print_string'

:b shell 35
cargo -q run -- tests/test_poly.cas
:i returncode 0
:b stdout 37
10
Hello from polymorphic core!
true

:b stderr 0

:b shell 40
cargo -q run -- tests/test_functions.cas
:i returncode 0
:b stdout 6
30
55

:b stderr 0

:b shell 43
cargo -q run -- tests/test_polymorphism.cas
:i returncode 0
:b stdout 10
30
60
105

:b stderr 0

:b shell 37
cargo -q run -- tests/test_arrays.cas
:i returncode 0
:b stdout 13
10
30
50
200

:b stderr 0

