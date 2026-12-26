use std::io::Cursor;

use wasm_bindgen::prelude::*;

use crate::{BLOCK_SIZE, TarHeader, list_archive};

fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out
}

/// Builds an in-memory POSIX USTAR tar archive from `name:content` lines and parses it back with `list_archive`.
#[wasm_bindgen]
pub fn build_and_inspect_tar(entries_text: &str) -> String {
    let mut archive: Vec<u8> = Vec::new();
    let mut file_count = 0usize;

    for raw in entries_text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let Some((name, content)) = line.split_once(':') else {
            continue;
        };
        let data = content.as_bytes();
        let hdr = TarHeader {
            name: name.trim().to_string(),
            mode: 0o644,
            size: data.len() as u64,
            mtime: 1_766_400_000,
            typeflag: b'0',
        };
        match hdr.encode() {
            Ok(block) => archive.extend_from_slice(&block),
            Err(e) => {
                return format!(
                    "{{\"ok\":false,\"error\":\"{}\"}}",
                    escape_json(&e.to_string())
                );
            }
        }
        archive.extend_from_slice(data);
        let rem = data.len() % BLOCK_SIZE;
        if rem != 0 {
            archive.resize(archive.len() + (BLOCK_SIZE - rem), 0);
        }
        file_count += 1;
    }
    archive.extend_from_slice(&[0u8; BLOCK_SIZE * 2]);

    let headers = match list_archive(Cursor::new(&archive)) {
        Ok(h) => h,
        Err(e) => {
            return format!(
                "{{\"ok\":false,\"error\":\"{}\"}}",
                escape_json(&e.to_string())
            );
        }
    };

    let mut report = String::new();
    for h in &headers {
        report.push_str(&format!("{:04o}  {:>8}  {}\n", h.mode, h.size, h.name));
    }
    report.push_str(&format!(
        "\n--- USTAR archive stats ---\nentries       : {file_count}\ntotal bytes   : {} ({} x 512-byte blocks)\n",
        archive.len(),
        archive.len() / BLOCK_SIZE
    ));

    format!(
        "{{\"ok\":true,\"entries\":{},\"bytes\":{},\"blocks\":{},\"report\":\"{}\"}}",
        headers.len(),
        archive.len(),
        archive.len() / BLOCK_SIZE,
        escape_json(&report)
    )
}
