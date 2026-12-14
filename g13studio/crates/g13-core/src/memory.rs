//! The G13's 64 KiB onboard memory: page handling and the chunked container
//! format Logitech Gaming Software stores there.
//!
//! Feature report 6 is a sequential page reader: each GET returns
//! `[0x06][page][256 data bytes]`. A container is a run of chunks
//! `[4-char tag, byte-reversed][u32 LE length][data]`, starting with
//! `LGS\0` and ending with `STOP`. LGS keeps profiles as zlib-compressed XML
//! (`ZXML`); G13 Studio stores its own profiles as zlib-compressed JSON (`ZJSN`).

use crate::lgs;
use crate::model::Profile;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use std::io::{Read, Write};

pub const PAGE_SIZE: usize = 256;
pub const PAGE_COUNT: usize = 256;
pub const MEMORY_SIZE: usize = PAGE_SIZE * PAGE_COUNT;
/// Each of the two slots LGS uses (offset 0x0000 and 0x8000).
pub const SLOT_SIZE: usize = MEMORY_SIZE / 2;

/// Build the 64 KiB image from page replies (`[page][256 bytes]` each, report
/// id already removed). Returns None unless every page 0..=255 is present.
pub fn image_from_pages(pages: &[Vec<u8>]) -> Option<Vec<u8>> {
    let mut slots: Vec<Option<&[u8]>> = vec![None; PAGE_COUNT];
    for p in pages {
        if p.len() >= 1 + PAGE_SIZE {
            slots[p[0] as usize] = Some(&p[1..1 + PAGE_SIZE]);
        }
    }
    let mut img = Vec::with_capacity(MEMORY_SIZE);
    for s in slots {
        img.extend_from_slice(s?);
    }
    Some(img)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Chunk {
    pub tag: String,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Container {
    pub offset: usize,
    pub chunks: Vec<Chunk>,
}

impl Container {
    pub fn chunk(&self, tag: &str) -> Option<&[u8]> {
        self.chunks.iter().find(|c| c.tag == tag).map(|c| c.data.as_slice())
    }

    pub fn name(&self) -> Option<String> {
        self.chunk("NAME").map(utf16_le)
    }

    /// The STOP chunk's first u16, which looks like a save counter.
    pub fn generation(&self) -> Option<u16> {
        self.chunk("STOP").filter(|d| d.len() >= 2).map(|d| u16::from_le_bytes([d[0], d[1]]))
    }
}

fn utf16_le(b: &[u8]) -> String {
    let u: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    String::from_utf16_lossy(&u).trim_end_matches('\0').to_string()
}

/// Tags are multi-character constants stored little-endian: "NAME" is
/// stored as "EMAN" and the three-letter "LGS" as "SGL\0".
fn tag_bytes(tag: &str) -> [u8; 4] {
    let mut t = [0u8; 4];
    for (i, b) in tag.bytes().take(4).rev().enumerate() {
        t[i] = b;
    }
    t
}

/// Find every container in a memory image.
pub fn find_containers(img: &[u8]) -> Vec<Container> {
    let magic = tag_bytes("LGS");
    let mut out = Vec::new();
    let mut pos = 0;
    while pos + 8 <= img.len() {
        if img[pos..pos + 4] != magic {
            pos += 1;
            continue;
        }
        let mut chunks = Vec::new();
        let mut i = pos + 8; // LGS header: tag + total length
        let mut ok = false;
        while i + 8 <= img.len() {
            let mut t = [img[i], img[i + 1], img[i + 2], img[i + 3]];
            t.reverse();
            let tag: String = t.iter().filter(|b| **b != 0).map(|b| *b as char).collect();
            let len = u32::from_le_bytes([img[i + 4], img[i + 5], img[i + 6], img[i + 7]]) as usize;
            if !tag.chars().all(|c| c.is_ascii_alphanumeric()) || i + 8 + len > img.len() {
                break;
            }
            chunks.push(Chunk { tag: tag.clone(), data: img[i + 8..i + 8 + len].to_vec() });
            i += 8 + len;
            if tag == "STOP" {
                ok = true;
                break;
            }
        }
        if ok {
            out.push(Container { offset: pos, chunks });
            pos = i;
        } else {
            pos += 4;
        }
    }
    out
}

/// Serialise a container (inverse of [`find_containers`] for one container).
pub fn build_container(chunks: &[Chunk]) -> Vec<u8> {
    let mut body = Vec::new();
    for c in chunks {
        body.extend_from_slice(&tag_bytes(&c.tag));
        body.extend_from_slice(&(c.data.len() as u32).to_le_bytes());
        body.extend_from_slice(&c.data);
    }
    let mut out = Vec::with_capacity(body.len() + 8);
    out.extend_from_slice(&tag_bytes("LGS"));
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    out
}

pub fn zlib_compress(data: &[u8]) -> Vec<u8> {
    let mut e = ZlibEncoder::new(Vec::new(), Compression::best());
    e.write_all(data).expect("in-memory write");
    e.finish().expect("in-memory finish")
}

pub fn zlib_decompress(data: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    ZlibDecoder::new(data).read_to_end(&mut out).map_err(|e| e.to_string())?;
    Ok(out)
}

/// Encode G13 Studio profiles as a container for one memory slot.
pub fn encode_studio_container(profiles: &[Profile], generation: u16) -> Result<Vec<u8>, String> {
    let json = serde_json::to_vec(profiles).map_err(|e| e.to_string())?;
    let name: Vec<u8> = "G13 Studio\0".encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    let mut stop = generation.to_le_bytes().to_vec();
    stop.extend_from_slice(&[0, 0]);
    let bytes = build_container(&[
        Chunk { tag: "NAME".into(), data: name },
        Chunk { tag: "ZJSN".into(), data: zlib_compress(&json) },
        Chunk { tag: "STOP".into(), data: stop },
    ]);
    if bytes.len() > SLOT_SIZE {
        return Err(format!("Profiles are too big for the G13 memory ({} of {} bytes)", bytes.len(), SLOT_SIZE));
    }
    Ok(bytes)
}

/// Profiles found in the device memory.
#[derive(Clone, Debug, Default)]
pub struct MemoryContents {
    pub profiles: Vec<Profile>,
    pub warnings: Vec<String>,
    /// One line per container found, for display.
    pub containers: Vec<String>,
}

/// Decode every container in a memory image into profiles.
pub fn read_profiles(img: &[u8]) -> MemoryContents {
    let mut out = MemoryContents::default();
    for c in find_containers(img) {
        let label = format!(
            "0x{:04X}: \"{}\" (save #{})",
            c.offset,
            c.name().unwrap_or_default(),
            c.generation().map_or("?".into(), |g| g.to_string())
        );
        if let Some(z) = c.chunk("ZJSN") {
            match zlib_decompress(z).and_then(|j| serde_json::from_slice::<Vec<Profile>>(&j).map_err(|e| e.to_string())) {
                Ok(ps) => {
                    out.containers.push(format!("{label}: {} G13 Studio profile(s)", ps.len()));
                    out.profiles.extend(ps);
                }
                Err(e) => out.warnings.push(format!("{label}: {e}")),
            }
        } else if let Some(z) = c.chunk("ZXML") {
            match zlib_decompress(z).map(|x| String::from_utf8_lossy(&x).into_owned()) {
                Ok(xml) => match lgs::import_xml(&xml) {
                    Ok(r) => {
                        out.containers.push(format!("{label}: {} Logitech profile(s)", r.profiles.len()));
                        out.profiles.extend(r.profiles);
                        out.warnings.extend(r.warnings);
                    }
                    Err(e) => out.warnings.push(format!("{label}: {e}")),
                },
                Err(e) => out.warnings.push(format!("{label}: {e}")),
            }
        } else {
            out.containers.push(format!("{label}: no profile data"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::G13Key;
    use crate::model::{Action, Mapping};

    #[test]
    fn container_round_trip() {
        let mut p = Profile::new("Round trip");
        p.banks[1].map.insert(G13Key::G7, Mapping { action: Action::Keys { keys: vec!["Ctrl".into(), "V".into()] }, ..Default::default() });
        let bytes = encode_studio_container(std::slice::from_ref(&p), 9).unwrap();
        let mut img = vec![0xFFu8; MEMORY_SIZE];
        img[0x8000..0x8000 + bytes.len()].copy_from_slice(&bytes);
        let found = find_containers(&img);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].offset, 0x8000);
        assert_eq!(found[0].name().as_deref(), Some("G13 Studio"));
        assert_eq!(found[0].generation(), Some(9));
        let contents = read_profiles(&img);
        assert_eq!(contents.profiles, vec![p]);
    }

    #[test]
    fn pages_to_image() {
        let pages: Vec<Vec<u8>> = (0..256).rev().map(|i| {
            let mut v = vec![i as u8];
            v.extend(std::iter::repeat_n(i as u8, 256));
            v
        }).collect();
        let img = image_from_pages(&pages).unwrap();
        assert_eq!(img.len(), MEMORY_SIZE);
        assert_eq!(img[0], 0);
        assert_eq!(img[0x8000], 0x80);
        assert!(image_from_pages(&pages[1..]).is_none());
    }

    /// Uses the real dump from this G13 when it is present next to the workspace.
    #[test]
    fn reads_real_dump_if_available() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../g13_memory.bin");
        let Ok(raw) = std::fs::read(path) else { return };
        // The dump keeps the page byte: 256 pages of 257 bytes.
        let pages: Vec<Vec<u8>> = raw.chunks(257).map(|c| c.to_vec()).collect();
        let img = image_from_pages(&pages).unwrap();
        let c = read_profiles(&img);
        assert_eq!(c.containers.len(), 2, "{:?}", c.containers);
        let names: Vec<&str> = c.profiles.iter().map(|p| p.name.as_str()).collect();
        assert!(names.contains(&"World of Warcraft"), "{names:?}");
    }
}
