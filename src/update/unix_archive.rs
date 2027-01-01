//! Read only the single-file tar.gz emitted by scripts/hmux_native.py.
//! No archive paths, links, owners or permissions are applied to the filesystem.
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::Path;

use flate2::bufread::GzDecoder;

const MAX_BINARY: u64 = 512 * 1024 * 1024;
const BLOCK: usize = 512;

/// Legacy manifests deliver an executable. Never replace it with a compressed
/// package if a publisher accidentally omits the new format field.
pub(super) fn reject_unmarked_archive(package: &Path) -> Result<(), String> {
    let mut magic = [0u8; 4];
    File::open(package)
        .and_then(|mut file| file.read_exact(&mut magic))
        .map_err(|e| format!("read update header: {e}"))?;
    if magic.starts_with(&[0x1f, 0x8b]) || &magic == b"PK\x03\x04" {
        return Err("unexpected archive in raw executable update".into());
    }
    Ok(())
}

pub(super) fn unpack(archive: &Path, executable: &Path) -> Result<(), String> {
    let input = File::open(archive).map_err(|e| format!("open update archive: {e}"))?;
    let mut out = File::create_new(executable).map_err(|e| format!("create staged update: {e}"))?;
    extract(BufReader::new(input), &mut out)
        .map_err(|e| format!("invalid herdr update archive: {e}"))
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn octal(field: &[u8]) -> io::Result<u64> {
    let digits = std::str::from_utf8(field)
        .map_err(|_| invalid("invalid tar header"))?
        .trim_matches([' ', '\0']);
    u64::from_str_radix(digits, 8).map_err(|_| invalid("invalid tar number"))
}

fn extract(reader: impl BufRead, out: &mut impl Write) -> io::Result<()> {
    let mut stream = GzDecoder::new(reader);
    let mut header = [0u8; BLOCK];
    stream.read_exact(&mut header)?;
    let checksum = octal(&header[148..156])?;
    header[148..156].fill(b' ');
    if header.iter().map(|&b| u64::from(b)).sum::<u64>() != checksum {
        return Err(invalid("tar header checksum mismatch"));
    }

    // Require the canonical regular file, not a general tar extractor. Reject
    // prefixes, extended headers, sparse members and link targets.
    if &header[..5] != b"herdr"
        || header[5..100].iter().any(|&b| b != 0)
        || !matches!(header[156], b'0' | 0)
        || header[157..257].iter().any(|&b| b != 0)
        || &header[257..262] != b"ustar"
        || header[345..].iter().any(|&b| b != 0)
        || octal(&header[100..108])? & 0o100 == 0
    {
        return Err(invalid("expected one executable named herdr"));
    }
    let size = octal(&header[124..136])?;
    if !(1..=MAX_BINARY).contains(&size) {
        return Err(invalid("invalid herdr size"));
    }
    if io::copy(&mut stream.by_ref().take(size), out)? != size {
        return Err(invalid("truncated herdr"));
    }
    // Consume the checksum-checked gzip stream, including tar block padding
    // and two zero end blocks. Reject appended archives and excessive padding.
    let padding = (BLOCK - size as usize % BLOCK) % BLOCK;
    let mut tail = Vec::new();
    const MAX_TAIL: usize = 1024 * 1024;
    stream
        .by_ref()
        .take(MAX_TAIL as u64 + 1)
        .read_to_end(&mut tail)?;
    if tail.len() < padding + 2 * BLOCK
        || tail.len() > MAX_TAIL
        || !(tail.len() - padding).is_multiple_of(BLOCK)
        || tail.iter().any(|&b| b != 0)
        || !stream.into_inner().fill_buf()?.is_empty()
    {
        return Err(invalid("unexpected data after herdr"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::update::{
        install_downloaded_update, stage_update, ReleaseInfo, UpdateChannel, Version,
    };
    use flate2::{write::GzEncoder, Compression};
    use std::fs;

    fn gzip(data: &[u8]) -> Vec<u8> {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(data).unwrap();
        encoder.finish().unwrap()
    }

    fn checksum(tar: &mut [u8]) {
        tar[148..156].fill(b' ');
        let sum = tar[..BLOCK].iter().map(|&b| u32::from(b)).sum::<u32>();
        tar[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    }

    fn single_file(payload: &[u8]) -> Vec<u8> {
        let mut tar = vec![0u8; 3 * BLOCK + payload.len().next_multiple_of(BLOCK)];
        tar[..5].copy_from_slice(b"herdr");
        tar[100..108].copy_from_slice(b"0000755\0");
        tar[124..136].copy_from_slice(format!("{:011o}\0", payload.len()).as_bytes());
        tar[156] = b'0';
        tar[257..265].copy_from_slice(b"ustar\x0000");
        tar[BLOCK..BLOCK + payload.len()].copy_from_slice(payload);
        checksum(&mut tar);
        tar
    }

    fn unpack_bytes(bytes: &[u8]) -> io::Result<Vec<u8>> {
        let mut result = Vec::new();
        extract(bytes, &mut result)?;
        Ok(result)
    }

    #[test]
    fn accepts_only_one_executable_and_checks_the_end_of_the_stream() {
        for size in [1, BLOCK, BLOCK + 1, 48 * BLOCK] {
            let payload = vec![42; size];
            assert_eq!(
                unpack_bytes(&gzip(&single_file(&payload))).unwrap(),
                payload
            );
        }
        let tar = single_file(b"herdr");
        let package = gzip(&tar);
        let mut corrupt = package.clone();
        let crc = corrupt.len() - 8;
        corrupt[crc] ^= 1;
        let mut extra = tar.clone();
        extra[2 * BLOCK..3 * BLOCK].copy_from_slice(&tar[..BLOCK]);
        let mut bad_header = tar.clone();
        bad_header[0] ^= 1;
        for bad in [
            gzip(&extra),
            gzip(&bad_header),
            corrupt,
            gzip(&tar[..2 * BLOCK]),
            [package.as_slice(), &package].concat(),
            package[..crc].to_vec(),
            gzip(&single_file(b"")),
            b"not gzip".to_vec(),
        ] {
            assert!(unpack_bytes(&bad).is_err());
        }
    }

    #[test]
    fn rejects_links_traversal_extended_headers_and_oversized_payloads() {
        for (offset, value) in [
            (0, &b"../x"[..]),
            (345, b".."),
            (157, b"dest"),
            (156, b"1"),
            (156, b"2"),
            (156, b"x"),
            (156, b"S"),
            (100, b"0000644\0"),
            (124, b"04000000001\0"),
        ] {
            let mut tar = single_file(b"test");
            tar[offset..offset + value.len()].copy_from_slice(value);
            checksum(&mut tar);
            assert!(unpack_bytes(&gzip(&tar)).is_err(), "offset {offset}");
        }
    }

    #[test]
    fn only_verified_matching_binary_replaces_the_existing_executable() {
        let dir = std::env::temp_dir().join(format!("herdr-package-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let current = dir.join("herdr");
        fs::write(&current, b"previous").unwrap();
        let binary = b"#!/bin/sh\necho 'herdr 0.10.13'\n";
        let package = gzip(&single_file(binary));
        let source = dir.join("input");
        fs::write(&source, &package).unwrap();
        let mut release = ReleaseInfo {
            version: Version::parse("0.10.13").unwrap(),
            identity: "0.10.13".into(),
            channel: UpdateChannel::Stable,
            build_id: None,
            commit: None,
            target_protocol: Some(22),
            target_endpoint_generation: Some(1),
            download_url: "https://example.com/herdr.tar.gz".into(),
            fallback_download_url: None,
            sha256: None,
            is_tar_gz: true,
            notes_body: "notes".into(),
        };
        let stage = |r: &ReleaseInfo| {
            stage_update(current.clone(), r, |dest| {
                fs::write(dest, &package).map_err(|e| e.to_string())
            })
        };
        assert!(stage_update(current.clone(), &release, |dest| {
            fs::write(dest, b"partial").unwrap();
            Err("interrupted".into())
        })
        .is_err());
        assert!(stage(&release).is_err());
        release.sha256 = Some("0".repeat(64));
        assert!(stage(&release).is_err());
        release.sha256 = Some(crate::checksum::file_sha256(&source).unwrap());
        release.is_tar_gz = false;
        assert!(stage(&release).is_err());
        release.is_tar_gz = true;
        release.identity = "0.10.14".into();
        assert!(stage(&release).is_err());
        release.identity = "0.10.13".into();
        drop(stage(&release).unwrap());
        assert_eq!(fs::read(&current).unwrap(), b"previous");
        assert_eq!(dir.read_dir().unwrap().count(), 2);
        let prepared = stage(&release).unwrap();
        assert_eq!(fs::read(&current).unwrap(), b"previous");
        install_downloaded_update(prepared).unwrap();
        assert_eq!(fs::read(&current).unwrap(), binary);
        assert_eq!(dir.read_dir().unwrap().count(), 2);
        // Original raw Unix manifests still deliver executable bytes.
        release.is_tar_gz = false;
        let raw = b"#!/bin/sh\necho legacy\n";
        fs::write(&source, raw).unwrap();
        release.sha256 = Some(crate::checksum::file_sha256(&source).unwrap());
        let prepared = stage_update(current.clone(), &release, |dest| {
            fs::write(dest, raw).map_err(|e| e.to_string())
        })
        .unwrap();
        install_downloaded_update(prepared).unwrap();
        assert_eq!(fs::read(&current).unwrap(), raw);
        fs::remove_file(&current).unwrap();
        fs::remove_file(source).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
