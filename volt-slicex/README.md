# volt-slicex

[![CI](https://github.com/efbx/volt/actions/workflows/ci.yml/badge.svg)](https://github.com/efbx/volt/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-MIT-blue.svg)](../LICENSE)

One extension trait for `Vec<T>`: remove repeats while keeping the first occurrence of each item in its original position.

`Vec::dedup` only removes consecutive repeats and sorting first would lose the order. `DedupStable` keeps order and removes every later repeat, in place. Items need `Eq` and `Hash`.

## Features

- **`unique_stable`**: removes every repeated item from a `Vec<T>` in place, keeping the first occurrence in its original position.
- **`dedup_stable`**: appends a second vector and then deduplicates the whole, so an existing list can absorb new items without picking up repeats.
- **Short vectors allocate nothing**: up to 64 items are compared by scanning, longer vectors through a hash set.

## Installation

```toml
[dependencies]
volt-slicex = { git = "https://github.com/efbx/volt", tag = "v0.6.6" }
```

Requires Rust 1.95 or newer.

## Example

```rust
use volt_slicex::DedupStable;

let mut greetings = vec!["Hi", "Hello", "Hi", "Hey", "Hello"];
greetings.unique_stable();
assert_eq!(greetings, ["Hi", "Hello", "Hey"]);

let merged = vec!["Hi", "Hello"].dedup_stable(vec!["Hey", "Hi", "Yo"]);
assert_eq!(merged, ["Hi", "Hello", "Hey", "Yo"]);
```

## License

[MIT](../LICENSE)
