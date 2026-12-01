# OMG IDL examples

Open [all.idl](language/all.idl) and press F12 on an include path to jump to that chapter. You can also open any chapter directly. Each file includes the declarations it needs. When you open the repository root, the examples use [language/omgidl.yaml](language/omgidl.yaml).

| File | Language features |
| --- | --- |
| [data.idl](language/data.idl) | Primitive types and fixed-width integers, string and character literals, fixed-point literals, escapes, constant operators and precedence, arrays, sequences, maps, declarator lists, forward declarations, inline types, struct inheritance, enums, unions, bitsets, bitmasks, and annotation declarations and applications. |
| [contracts.idl](language/contracts.idl) | Interfaces and multiple inheritance, abstract and local interfaces, attribute exceptions, parameter directions, oneway operations, raises and context clauses, boxed, abstract, and custom value types, state members, factories, supports and truncatable clauses, typeid, and typeprefix. |
| [components.idl](language/components.idl) | Event types, component and home inheritance, facets, receptacles, event publishing and consumption, ports, mirror ports, connectors, manages and primarykey clauses, and finders. |
| [templates.idl](language/templates.idl) | Template module parameters, aliases, instantiation, absolute scoped names, and imports by string or scoped name. |
| [preprocessing.idl](language/preprocessing.idl) | Object-like and function-like macros, line continuation, stringification, token pasting, macro-expanded includes, conditional branches, an inactive `#error`, `#undef`, `#pragma once`, `#line`, and predefined macros. |
| [workspace/api/shapes.idl](workspace/api/shapes.idl) | Angle-bracket includes across two module directories and navigation to a type defined in another file. |

`mise run test` preprocesses and parses each language chapter independently. It also checks that the combined example reaches every chapter and that every reserved word in the Rust lexer appears as a token in active code. Profile-specific OMG semantic conformance requires separate validation.
