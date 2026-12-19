//! `cargo xtask dist <swiftpeek.exe>`: the release artifacts of one target, built locally or by
//! `.github/workflows/release.yml` (publishing them is a separate, manual step).
//!
//! Writes to `target/dist/` (or `--out`):
//! - `swiftpeek-<version>-<target>.zip`: `swiftpeek.exe`, `README.md`, both licenses,
//!   `THIRD_PARTY_NOTICES.md` and the font / icon licenses under `licenses/`, at the root of the
//!   archive (what winget's and Scoop's portable installs expect). The archive is reproducible:
//!   fixed file order and timestamps (1980-01-01), deflate at level 9;
//! - `<zip>.sha256` (`<hash>  <file name>`, as `sha256sum` writes it);
//! - `release-notes.md`: the section of `CHANGELOG.md` about this version, the text of the draft
//!   release. A changelog without that section is an error;
//! - `scoop/swiftpeek.json` and `winget/<id>.*.yaml`, filled in from the templates in
//!   `packaging/` with the version, the download URL (`--repo owner/name`, the GitHub
//!   repository the release lives in) and the hash.
//!
//! The executable must report the workspace version (`swiftpeek --version`).

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Options of `cargo xtask dist`.
#[derive(Debug, Clone)]
pub(crate) struct DistOptions {
    pub(crate) exe: PathBuf,
    pub(crate) out: PathBuf,
    pub(crate) target: String,
    pub(crate) repo: String,
}

impl DistOptions {
    pub(crate) fn parse(root: &Path, args: &[&str]) -> Option<Self> {
        let (exe, rest) = args.split_first()?;
        let mut o = Self {
            exe: PathBuf::from(exe),
            out: root.join("target").join("dist"),
            target: "x86_64-pc-windows-msvc".to_owned(),
            repo: "OWNER/swiftpeek".to_owned(),
        };
        let mut it = rest.iter();
        while let Some(&flag) = it.next() {
            let value = *it.next()?;
            match flag {
                "--out" => o.out = PathBuf::from(value),
                "--target" => o.target = value.to_owned(),
                "--repo" => o.repo = value.to_owned(),
                _ => return None,
            }
        }
        Some(o)
    }
}

/// The workspace version (every crate shares it).
pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The files of the archive: (path in the archive, source path relative to the repository).
pub(crate) const PAYLOAD: &[(&str, &str)] = &[
    ("README.md", "README.md"),
    ("LICENSE-MIT", "LICENSE-MIT"),
    ("LICENSE-APACHE", "LICENSE-APACHE"),
    ("THIRD_PARTY_NOTICES.md", "THIRD_PARTY_NOTICES.md"),
    ("licenses/Inter-OFL.txt", "assets/fonts/inter/LICENSE.txt"),
    ("licenses/Noto-OFL.txt", "assets/fonts/noto/LICENSE.txt"),
    (
        "licenses/Phosphor-LICENSE.txt",
        "assets/symbols/phosphor/LICENSE",
    ),
    (
        "licenses/Lucide-LICENSE.txt",
        "assets/symbols/lucide/LICENSE",
    ),
];

/// Builds the artifacts; returns an error message on failure.
pub(crate) fn run(root: &Path, o: &DistOptions) -> Result<(), String> {
    let exe = std::fs::read(&o.exe).map_err(|e| format!("cannot read {}: {e}", o.exe.display()))?;
    let reported = Command::new(&o.exe)
        .arg("--version")
        .output()
        .map_err(|e| format!("cannot run {}: {e}", o.exe.display()))?;
    let reported = String::from_utf8_lossy(&reported.stdout);
    if !reported.split_whitespace().any(|w| w == VERSION) {
        return Err(format!(
            "{} reports `{}`, expected version {VERSION}",
            o.exe.display(),
            reported.trim()
        ));
    }
    let mut files: Vec<(String, Vec<u8>)> = vec![("swiftpeek.exe".to_owned(), exe)];
    for (name, src) in PAYLOAD {
        let bytes = std::fs::read(root.join(src)).map_err(|e| format!("cannot read {src}: {e}"))?;
        files.push(((*name).to_owned(), bytes));
    }
    let changelog = std::fs::read_to_string(root.join("CHANGELOG.md"))
        .map_err(|e| format!("cannot read CHANGELOG.md: {e}"))?;
    let notes = release_notes(&changelog, VERSION)
        .ok_or_else(|| format!("CHANGELOG.md has no `## [{VERSION}]` section"))?;
    let zip = write_zip(&files);
    let name = format!("swiftpeek-{VERSION}-{}.zip", o.target);
    std::fs::create_dir_all(&o.out)
        .map_err(|e| format!("cannot create {}: {e}", o.out.display()))?;
    let zip_path = o.out.join(&name);
    std::fs::write(&zip_path, &zip)
        .map_err(|e| format!("cannot write {}: {e}", zip_path.display()))?;
    let hash = hex(&sha256(&zip));
    std::fs::write(
        o.out.join(format!("{name}.sha256")),
        format!("{hash}  {name}\n"),
    )
    .map_err(|e| format!("cannot write the checksum: {e}"))?;
    std::fs::write(o.out.join("release-notes.md"), notes)
        .map_err(|e| format!("cannot write the release notes: {e}"))?;
    let url = format!(
        "https://github.com/{}/releases/download/v{VERSION}/{name}",
        o.repo
    );
    let vars = [
        ("{{version}}", VERSION),
        ("{{url}}", url.as_str()),
        ("{{sha256}}", hash.as_str()),
        ("{{SHA256}}", &hash.to_ascii_uppercase()),
        ("{{repo}}", o.repo.as_str()),
    ];
    let packaging = root.join("packaging");
    let mut manifests = Vec::new();
    for (dir, sub) in [("scoop", "scoop"), ("winget", "winget")] {
        let Ok(entries) = std::fs::read_dir(packaging.join(dir)) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        paths.sort();
        for path in paths {
            let Some(file) = path.file_name().and_then(|f| f.to_str()) else {
                continue;
            };
            if !(file.ends_with(".json") || file.ends_with(".yaml")) {
                continue;
            }
            let text = std::fs::read_to_string(&path)
                .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
            let filled = fill(&text, &vars);
            let dest = o.out.join(sub);
            std::fs::create_dir_all(&dest)
                .map_err(|e| format!("cannot create {}: {e}", dest.display()))?;
            std::fs::write(dest.join(file), filled)
                .map_err(|e| format!("cannot write {file}: {e}"))?;
            manifests.push(format!("{sub}/{file}"));
        }
    }
    println!("{}  {} bytes", zip_path.display(), zip.len());
    println!("sha256 {hash}");
    for m in manifests {
        println!("{}", o.out.join(m).display());
    }
    if o.repo.starts_with("OWNER/") {
        println!("note: manifests point to github.com/OWNER/swiftpeek; pass --repo owner/name");
    }
    Ok(())
}

/// The body of the `## [version]` section of `changelog`, without its heading; `None` when there
/// is no such section or it is empty.
pub(crate) fn release_notes(changelog: &str, version: &str) -> Option<String> {
    let heading = format!("## [{version}]");
    let body: Vec<&str> = changelog
        .lines()
        .skip_while(|l| !l.starts_with(&heading))
        .skip(1)
        .take_while(|l| !l.starts_with("## ") && !l.starts_with('['))
        .collect();
    let body = body.join("\n");
    let body = body.trim();
    (!body.is_empty()).then(|| format!("{body}\n"))
}

/// Replaces every `{{key}}` of `vars` in `text`.
pub(crate) fn fill(text: &str, vars: &[(&str, &str)]) -> String {
    vars.iter()
        .fold(text.to_owned(), |acc, (k, v)| acc.replace(k, v))
}

// ---------------------------------------------------------------------------------------------
// ZIP (PKWARE APPNOTE 6.3: local headers, deflate, central directory; no ZIP64 — every file and
// the archive stay far below 4 GiB)
// ---------------------------------------------------------------------------------------------

/// DOS date of 1980-01-01, time 00:00:00 (reproducible archives).
const DOS_DATE: u16 = (1 << 5) | 1;

fn u16le(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn u32le(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn len32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// A deflated archive of `files` (names use `/`).
pub(crate) fn write_zip(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in files {
        let crc = crc32fast::hash(data);
        let packed = miniz_oxide::deflate::compress_to_vec(data, 9);
        let (method, body) = if packed.len() < data.len() {
            (8u16, packed.as_slice())
        } else {
            (0u16, data.as_slice())
        };
        let offset = len32(out.len());
        let name_bytes = name.as_bytes();
        // Local file header.
        u32le(&mut out, 0x0403_4b50);
        u16le(&mut out, 20); // version needed
        u16le(&mut out, 1 << 11); // UTF-8 names
        u16le(&mut out, method);
        u16le(&mut out, 0); // time
        u16le(&mut out, DOS_DATE);
        u32le(&mut out, crc);
        u32le(&mut out, len32(body.len()));
        u32le(&mut out, len32(data.len()));
        u16le(
            &mut out,
            u16::try_from(name_bytes.len()).unwrap_or(u16::MAX),
        );
        u16le(&mut out, 0); // extra
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(body);
        // Central directory record.
        u32le(&mut central, 0x0201_4b50);
        u16le(&mut central, 20); // made by: MS-DOS, 2.0
        u16le(&mut central, 20);
        u16le(&mut central, 1 << 11);
        u16le(&mut central, method);
        u16le(&mut central, 0);
        u16le(&mut central, DOS_DATE);
        u32le(&mut central, crc);
        u32le(&mut central, len32(body.len()));
        u32le(&mut central, len32(data.len()));
        u16le(
            &mut central,
            u16::try_from(name_bytes.len()).unwrap_or(u16::MAX),
        );
        u16le(&mut central, 0); // extra
        u16le(&mut central, 0); // comment
        u16le(&mut central, 0); // disk
        u16le(&mut central, 0); // internal attributes
        u32le(&mut central, 0); // external attributes
        u32le(&mut central, offset);
        central.extend_from_slice(name_bytes);
    }
    let cd_offset = len32(out.len());
    let cd_len = len32(central.len());
    out.extend_from_slice(&central);
    let count = u16::try_from(files.len()).unwrap_or(u16::MAX);
    u32le(&mut out, 0x0605_4b50);
    u16le(&mut out, 0);
    u16le(&mut out, 0);
    u16le(&mut out, count);
    u16le(&mut out, count);
    u32le(&mut out, cd_len);
    u32le(&mut out, cd_offset);
    u16le(&mut out, 0);
    out
}

// ---------------------------------------------------------------------------------------------
// SHA-256 (FIPS 180-4), for the checksum file and the manifests
// ---------------------------------------------------------------------------------------------

const K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

/// SHA-256 of `data`.
pub(crate) fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];
    let mut msg = data.to_vec();
    let bits = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_be_bytes());
    for block in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (slot, word) in w.iter_mut().zip(block.as_chunks::<4>().0) {
            *slot = u32::from_be_bytes(*word);
        }
        for i in 16..64 {
            let at = |j: usize| w.get(j).copied().unwrap_or(0);
            let s0 = at(i - 15).rotate_right(7) ^ at(i - 15).rotate_right(18) ^ (at(i - 15) >> 3);
            let s1 = at(i - 2).rotate_right(17) ^ at(i - 2).rotate_right(19) ^ (at(i - 2) >> 10);
            let v = at(i - 16)
                .wrapping_add(s0)
                .wrapping_add(at(i - 7))
                .wrapping_add(s1);
            if let Some(slot) = w.get_mut(i) {
                *slot = v;
            }
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for (k, wi) in K.iter().zip(w.iter()) {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(*k)
                .wrapping_add(*wi);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, v) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(v);
        }
    }
    let mut out = [0u8; 32];
    for (chunk, v) in out.as_chunks_mut::<4>().0.iter_mut().zip(h) {
        *chunk = v.to_be_bytes();
    }
    out
}

/// Lowercase hexadecimal.
pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn sha256_known_answers() {
        assert_eq!(
            hex(&sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            hex(&sha256(
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
            )),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        let million = vec![b'a'; 1_000_000];
        assert_eq!(
            hex(&sha256(&million)),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }

    #[test]
    fn zip_layout_and_determinism() {
        let files = vec![
            (
                "a.txt".to_owned(),
                b"hello hello hello hello hello".to_vec(),
            ),
            ("dir/b.bin".to_owned(), vec![0u8, 1, 2]),
        ];
        let z = write_zip(&files);
        assert_eq!(z, write_zip(&files), "reproducible");
        assert_eq!(&z[..4], &[0x50, 0x4b, 0x03, 0x04]);
        // End of central directory: 2 entries.
        let eocd = z.len() - 22;
        assert_eq!(&z[eocd..eocd + 4], &[0x50, 0x4b, 0x05, 0x06]);
        assert_eq!(u16::from_le_bytes([z[eocd + 10], z[eocd + 11]]), 2);
        // The compressible file is deflated, the tiny one stored; both inflate back.
        assert_eq!(u16::from_le_bytes([z[8], z[9]]), 8);
        let name_len = usize::from(u16::from_le_bytes([z[26], z[27]]));
        let packed = u32::from_le_bytes([z[18], z[19], z[20], z[21]]) as usize;
        let body = &z[30 + name_len..30 + name_len + packed];
        let inflated = miniz_oxide::inflate::decompress_to_vec(body).unwrap();
        assert_eq!(inflated, files[0].1);
        assert_eq!(
            u32::from_le_bytes([z[14], z[15], z[16], z[17]]),
            crc32fast::hash(&files[0].1)
        );
    }

    /// What the draft release says, and the archive the README tells people to download.
    #[test]
    fn changelog_and_readme_describe_this_version() {
        let root = crate::workspace_root();
        let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
        let changelog = read("CHANGELOG.md");
        let notes = release_notes(&changelog, VERSION).expect("a section for this version");
        assert!(notes.starts_with("### ") || notes.len() > 40, "{notes}");
        assert!(!notes.contains("\n## "), "only this version");
        assert!(changelog.contains(&format!("[{VERSION}]: https://github.com/")));
        assert!(!changelog.contains("OWNER"), "placeholder repository");
        let archive = format!("swiftpeek-{VERSION}-x86_64-pc-windows-msvc.zip");
        assert!(read("README.md").contains(&archive), "README: {archive}");
    }

    #[test]
    fn release_notes_are_one_section() {
        let log = "# Log\n\n## [0.2.0] - x\n\n### Added\n- b\n\n## [0.1.0]\n- a\n\n[0.1.0]: u\n";
        assert_eq!(
            release_notes(log, "0.2.0").as_deref(),
            Some("### Added\n- b\n")
        );
        assert_eq!(release_notes(log, "0.1.0").as_deref(), Some("- a\n"));
        assert_eq!(release_notes(log, "0.3.0"), None);
        assert_eq!(
            release_notes("## [0.3.0]\n\n## [0.2.0]\n- b", "0.3.0"),
            None
        );
    }

    /// Every font and icon set embedded in the executable ships its license in the archive.
    #[test]
    fn bundled_assets_ship_their_license() {
        let root = crate::workspace_root();
        for kind in ["assets/fonts", "assets/symbols"] {
            for e in std::fs::read_dir(root.join(kind)).unwrap().flatten() {
                if !e.path().is_dir() {
                    continue;
                }
                let dir = format!("{kind}/{}/", e.file_name().to_string_lossy());
                let shipped = PAYLOAD.iter().find(|(_, src)| src.starts_with(&dir));
                let (_, src) = shipped.unwrap_or_else(|| panic!("no license of {dir}"));
                assert!(root.join(src).is_file(), "{src}");
            }
        }
    }

    #[test]
    fn templates_fill() {
        assert_eq!(
            fill(
                "v{{version}} {{sha256}}",
                &[("{{version}}", "1"), ("{{sha256}}", "ab")]
            ),
            "v1 ab"
        );
    }
}
