use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};

#[cfg(feature = "wasm")]
pub mod wasm;

pub const BLOCK_SIZE: usize = 512;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TarHeader {
    pub name: String,
    pub mode: u32,
    pub size: u64,
    pub mtime: u64,
    pub typeflag: u8,
}

impl TarHeader {
    /// Encodes a 512-byte POSIX USTAR header with unsigned byte checksum.
    pub fn encode(&self) -> io::Result<[u8; BLOCK_SIZE]> {
        let mut buf = [0u8; BLOCK_SIZE];
        let name_bytes = self.name.as_bytes();
        if name_bytes.len() > 100 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("path exceeds 100-byte USTAR name limit: {}", self.name),
            ));
        }

        buf[0..name_bytes.len()].copy_from_slice(name_bytes);
        write_octal(&mut buf[100..108], self.mode as u64);
        write_octal(&mut buf[108..116], 0); // uid
        write_octal(&mut buf[116..124], 0); // gid
        write_octal(&mut buf[124..136], self.size);
        write_octal(&mut buf[136..148], self.mtime);

        // Checksum field is treated as 8 ASCII spaces during calculation.
        buf[148..156].fill(b' ');
        buf[156] = self.typeflag;
        buf[257..263].copy_from_slice(b"ustar\0");
        buf[263..265].copy_from_slice(b"00");

        let checksum: u64 = buf.iter().map(|&b| b as u64).sum();
        let chk_str = format!("{checksum:06o}\0 ");
        buf[148..156].copy_from_slice(chk_str.as_bytes());

        Ok(buf)
    }

    /// Parses and validates a 512-byte POSIX USTAR header block.
    pub fn decode(block: &[u8; BLOCK_SIZE]) -> io::Result<Option<Self>> {
        if block.iter().all(|&b| b == 0) {
            return Ok(None);
        }

        let stored_chk = parse_octal(&block[148..156])?;
        let computed_chk: u64 = block
            .iter()
            .enumerate()
            .map(|(i, &b)| {
                if (148..156).contains(&i) {
                    b' ' as u64
                } else {
                    b as u64
                }
            })
            .sum();

        if stored_chk != computed_chk {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "tar header checksum mismatch: stored={stored_chk}, computed={computed_chk}"
                ),
            ));
        }

        let name = read_cstr(&block[0..100]);
        let prefix = read_cstr(&block[345..500]);
        let full_name = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };

        let mode = parse_octal(&block[100..108])? as u32;
        let size = parse_octal(&block[124..136])?;
        let mtime = parse_octal(&block[136..148])?;
        let typeflag = block[156];

        Ok(Some(Self {
            name: full_name,
            mode,
            size,
            mtime,
            typeflag,
        }))
    }
}

fn write_octal(dst: &mut [u8], value: u64) {
    let width = dst.len() - 1;
    let formatted = format!("{value:0width$o}");
    let bytes = formatted.as_bytes();
    let start = bytes.len().saturating_sub(width);
    let slice = &bytes[start..];
    dst[..slice.len()].copy_from_slice(slice);
    dst[dst.len() - 1] = 0;
}

fn parse_octal(slice: &[u8]) -> io::Result<u64> {
    let s = std::str::from_utf8(slice)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "non-utf8 octal field"))?
        .trim_matches(|c: char| c == '\0' || c.is_ascii_whitespace());
    if s.is_empty() {
        return Ok(0);
    }
    u64::from_str_radix(s, 8)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, format!("invalid octal '{s}'")))
}

fn read_cstr(slice: &[u8]) -> String {
    let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
    String::from_utf8_lossy(&slice[..end]).into_owned()
}

fn sanitize_relative_path(raw: &str) -> io::Result<PathBuf> {
    let mut clean = PathBuf::new();
    for comp in Path::new(raw).components() {
        match comp {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("unsafe path traversal in archive entry: {raw}"),
                ));
            }
        }
    }
    Ok(clean)
}

/// Writes files into a POSIX USTAR tar stream.
pub fn create_archive<W: Write>(writer: &mut W, inputs: &[PathBuf]) -> io::Result<()> {
    for path in inputs {
        append_path(writer, path)?;
    }
    // Two 512-byte zero blocks mark EOF in tar format.
    writer.write_all(&[0u8; BLOCK_SIZE * 2])?;
    Ok(())
}

fn append_path<W: Write>(writer: &mut W, path: &Path) -> io::Result<()> {
    let meta = fs::metadata(path)?;
    let name = path
        .to_string_lossy()
        .trim_start_matches("./")
        .replace('\\', "/");

    if meta.is_dir() {
        let dir_name = if name.ends_with('/') {
            name
        } else {
            format!("{name}/")
        };
        let hdr = TarHeader {
            name: dir_name,
            mode: 0o755,
            size: 0,
            mtime: 0,
            typeflag: b'5',
        };
        writer.write_all(&hdr.encode()?)?;
        let mut entries: Vec<_> = fs::read_dir(path)?.collect::<Result<Vec<_>, _>>()?;
        entries.sort_by_key(|e| e.path());
        for entry in entries {
            append_path(writer, &entry.path())?;
        }
        return Ok(());
    }

    let data = fs::read(path)?;
    let hdr = TarHeader {
        name,
        mode: 0o644,
        size: data.len() as u64,
        mtime: 0,
        typeflag: b'0',
    };
    writer.write_all(&hdr.encode()?)?;
    writer.write_all(&data)?;

    let rem = data.len() % BLOCK_SIZE;
    if rem != 0 {
        let pad = BLOCK_SIZE - rem;
        writer.write_all(&vec![0u8; pad])?;
    }
    Ok(())
}

/// Lists entry headers from a tar stream.
pub fn list_archive<R: Read>(mut reader: R) -> io::Result<Vec<TarHeader>> {
    let mut headers = Vec::new();
    let mut block = [0u8; BLOCK_SIZE];

    loop {
        if !read_block(&mut reader, &mut block)? {
            break;
        }
        let Some(hdr) = TarHeader::decode(&block)? else {
            break;
        };
        let padded = padded_size(hdr.size);
        let mut skip = reader.by_ref().take(padded);
        io::copy(&mut skip, &mut io::sink())?;
        headers.push(hdr);
    }
    Ok(headers)
}

/// Extracts all entries safely into `dest_dir`, blocking ZipSlip/path-traversal attacks.
pub fn extract_archive<R: Read>(mut reader: R, dest_dir: &Path) -> io::Result<Vec<PathBuf>> {
    fs::create_dir_all(dest_dir)?;
    let mut extracted = Vec::new();
    let mut block = [0u8; BLOCK_SIZE];

    loop {
        if !read_block(&mut reader, &mut block)? {
            break;
        }
        let Some(hdr) = TarHeader::decode(&block)? else {
            break;
        };

        let rel = sanitize_relative_path(&hdr.name)?;
        let target = dest_dir.join(&rel);
        let padded = padded_size(hdr.size);

        if hdr.typeflag == b'5' || hdr.name.ends_with('/') {
            fs::create_dir_all(&target)?;
            let mut skip = reader.by_ref().take(padded);
            io::copy(&mut skip, &mut io::sink())?;
        } else {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut out = File::create(&target)?;
            let mut data_reader = reader.by_ref().take(hdr.size);
            io::copy(&mut data_reader, &mut out)?;
            let pad_len = padded - hdr.size;
            if pad_len > 0 {
                let mut skip = reader.by_ref().take(pad_len);
                io::copy(&mut skip, &mut io::sink())?;
            }
            extracted.push(target);
        }
    }
    Ok(extracted)
}

fn padded_size(size: u64) -> u64 {
    size.div_ceil(BLOCK_SIZE as u64) * (BLOCK_SIZE as u64)
}

fn read_block<R: Read>(reader: &mut R, block: &mut [u8; BLOCK_SIZE]) -> io::Result<bool> {
    let mut read_so_far = 0;
    while read_so_far < BLOCK_SIZE {
        let n = reader.read(&mut block[read_so_far..])?;
        if n == 0 {
            return if read_so_far == 0 {
                Ok(false)
            } else {
                Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "truncated tar block",
                ))
            };
        }
        read_so_far += n;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use tempfile::tempdir;

    #[test]
    fn creates_lists_and_extracts_ustar_archive() {
        let src = tempdir().unwrap();
        let file_path = src.path().join("hello.txt");
        fs::write(&file_path, b"tar payload 12345").unwrap();

        let prev = std::env::current_dir().unwrap();
        std::env::set_current_dir(src.path()).unwrap();

        let mut archive = Vec::new();
        create_archive(&mut archive, &[PathBuf::from("hello.txt")]).unwrap();
        std::env::set_current_dir(prev).unwrap();

        let entries = list_archive(Cursor::new(&archive)).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "hello.txt");
        assert_eq!(entries[0].size, 17);

        let dst = tempdir().unwrap();
        extract_archive(Cursor::new(&archive), dst.path()).unwrap();
        assert_eq!(
            fs::read(dst.path().join("hello.txt")).unwrap(),
            b"tar payload 12345"
        );
    }

    #[test]
    fn blocks_path_traversal_on_extract() {
        let hdr = TarHeader {
            name: "../evil.txt".into(),
            mode: 0o644,
            size: 0,
            mtime: 0,
            typeflag: b'0',
        };
        let mut archive = Vec::new();
        archive.extend_from_slice(&hdr.encode().unwrap());
        archive.extend_from_slice(&[0u8; BLOCK_SIZE * 2]);

        let dst = tempdir().unwrap();
        let err = extract_archive(Cursor::new(&archive), dst.path()).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }
}
