# cli-tar

A from-scratch POSIX USTAR `.tar` archive utility in Rust with zero external archive crates. Encodes and verifies 512-byte USTAR headers, octal metadata fields, unsigned header checksums, 512-byte payload padding, and ZipSlip path-traversal protection on extraction.

---

## Architecture

```text
  512-Byte POSIX USTAR Block Layout:
  +----------+------+-----+-----+------+-------+----------+------+-------+--------+
  | name     | mode | uid | gid | size | mtime | checksum | type | ustar | prefix |
  | [0..100] | 8B   | 8B  | 8B  | 12B  | 12B   | 8B octal | 1B   | 8B    | 155B   |
  +----------+------+-----+-----+------+-------+----------+------+-------+--------+
       |
       +--> Followed by file payload padded to 512-byte boundary
       +--> Terminated by two 512-byte zero blocks (1024 zero bytes)
```

---

## Module Responsibilities

| File | Responsibility |
| --- | --- |
| `src/lib.rs` | `TarHeader` binary encoder/decoder, octal parser, checksum verifier, `create_archive`, `list_archive`, `extract_archive`, and path sanitizer. |
| `src/main.rs` | `clap` subcommands (`create`, `list`, `extract`) supporting both files (`-f`) and stdin/stdout pipes (`-`). |
| `tests/cli.rs` | End-to-end round-trip archive creation, listing, and extraction tests. |

---

## Design Decisions & Trade-Offs

- **Path-Traversal Guard (`sanitize_relative_path`):** Rejects `..`, root `/`, and Windows drive prefixes inside tar headers so malicious archives cannot overwrite files outside `-C`.
- **Strict Header Checksum Validation:** Recomputes the unsigned byte sum (with bytes `148..156` treated as ASCII spaces `0x20`) on every header read to detect corrupt archives immediately.
- **Streaming `list` & `extract`:** Uses `Read::take` + `io::copy` so multi-gigabyte archives never load entry payloads into RAM.

---

## Complexity & Performance Profile

| Metric | Complexity / Value | Notes |
| --- | --- | --- |
| Time Complexity | `O(N)` | Single streaming pass over archive bytes. |
| Space Complexity | `O(1)` | Fixed 512-byte header block + stream copy buffer on list/extract. |

---

## Usage & Testing

```bash
cargo build --release
./target/release/cli-tar create -f backup.tar src/ Cargo.toml
./target/release/cli-tar list -f backup.tar
./target/release/cli-tar extract -f backup.tar -C ./out

make test && make lint
```

---

## Key Engineering Learnings

- **USTAR Checksum Quirk:** The 8-byte checksum field at offset `148..156` must be filled with ASCII spaces (`0x20`) before summing all 512 header bytes, then overwritten with the 6-digit octal sum followed by `\0 `.
- **Block Alignment Arithmetic:** `size.div_ceil(512) * 512` cleanly computes padded payload boundaries without off-by-one errors on exact multiples of 512 bytes.
