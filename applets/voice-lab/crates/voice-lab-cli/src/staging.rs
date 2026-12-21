//! Offline runtime verification, staging, and rebuild logic for Voice Lab.
//!
//! Replaces `crates/web/runner/{stage,rebuild,test_stage}.py` with typed,
//! zero-extraction verification against pinned SHA-256 digests.

use anyhow::{bail, Context, Result};
use flate2::read::DeflateDecoder;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::process::Command;
use voice_lab_core::{RUNTIME_FILES, RUNTIME_MAX_FILE_BYTES};

pub const LAB_REVISIONS: [&str; 2] = [
    "f3ec2e74aafa2c7684515da754253c3fdb91c2fd",
    "7b9f7dc1e4dc4f77ee39180a0fdedd511ca84c65",
];
pub const BROWSER_TREE: &str = "b9c3c9cbf8ff7103d98ad5971b40d3f6135fe1f9";
pub const ENGINE_REV: &str = "d6a633d1fdc0c5f88f9df385750b305dadf95528";
pub const DAWN_TAG: &str = "v20260423.175430";
pub const PORT_SHA256: &str = "3ad7ebe95a4a20764df46c5a63b0ad489782aee26804fff8511d9797c10e732f";
pub const WAV_SHA256: &str = "13d4c957156acd5f87457bc20c28edb4681cbf63c21f6fbce1c0855bd97ca01a";
pub const RELEASE_NOTICE_SHA256: &str =
    "ff654becefea020b000a3d06d6ffe383e85254b7b1f7083c14e314bf99c03c30";
pub const CONTROLLER_SHA256: &str =
    "9587510d1610f6eb0631bd164d089b3ecd84fbd9d8f5a7abdb0cfe778696cdc5";
pub const NOTICES_SHA256: &str = "135964b3c26b2f7568a437cec19d8f178b4e70e006a225d6c4eaffe68f8fe7c9";
pub const LICENSE_SHA256: &str = "0585bda88c1427706eee645252d6a0de0a329bcbb35e736a9139a1682afbb333";
pub const CLDR_SHA256: &str = "b4c0ae8ef04f7059f96ce5bbe0467f9fe6f6d81bbe13517701dfeb961fb4d0b6";
pub const RUST_COPYRIGHT_SHA256: &str =
    "78c163fcec50e64bfd85fedb850c273595602fafa2b41f30f75d4e410b80ee83";
pub const COMPILER_BUILTINS_SHA256: &str =
    "ab6eec6caf0fa5775e411c7a8bc6a45c4ef2956b0980b157ab74fc5cd62a928b";
pub const EMDAWN_PORT_PY_SHA256: &str =
    "2b7d064ed0952771eaecac3b67c703f8da5d9a49f1af9d4c0fe6d6af1e221e0d";

pub const BINARIES: [(&str, &str); 2] = [
    (
        "audiocpp_cli.js",
        "f722c8feffc00553a6f5bdfbdbc0b56470ae2688d86ffc165387574e4cbf3047",
    ),
    (
        "audiocpp_cli.wasm",
        "33053b77a2ddb4d7173792e66caa4e2892d4a71b79923b9adb88abe06c6d5ad0",
    ),
];

pub const TOOLCHAIN: [(&str, &str); 7] = [
    (
        "LICENSE",
        "620a78084fc7ca97c0b5dea9abf891f3ffcadfdbf305276f099c9c4e12fc1d86",
    ),
    (
        "AUTHORS",
        "018d4191aa649d5c82ba1b2f9117b9902648792c89d5f0d5564a689dc4198aaa",
    ),
    (
        "system/lib/libc/musl/COPYRIGHT",
        "b870108ec5e7790e9f9919064f1b9421d62d5f9b0e6c230c6adf7ea2da62e97b",
    ),
    (
        "system/lib/libcxx/LICENSE.TXT",
        "539dd7aed86e8a4f12cbdd0e6c50c189c7d74847e4fecc64ce2c6ee3a01da38b",
    ),
    (
        "system/lib/libcxxabi/LICENSE.TXT",
        "e2b35be49f7284a45b7baca8fc7b3ab7440e7902392b2528a57816b5bb2a15c",
    ),
    (
        "system/lib/compiler-rt/LICENSE.TXT",
        "1a8f1058753f1ba890de984e48f0242a3a5c29a6a8f2ed9fd813f36985387e8d",
    ),
    (
        "system/lib/libunwind/LICENSE.TXT",
        "b5efebcaca80879234098e52d1725e6d9eb8fb96a19fce625d39184b705f7b6d",
    ),
];

pub const MUSL_HEADERS: [(&str, usize, &str); 7] = [
    (
        "math/fmaf.c",
        26,
        "8cef4678e7e82d5be0775e51ac11bbcb680f39005482470f5cfb3ed201cd3620",
    ),
    (
        "math/cos.c",
        11,
        "3a74e054057d636fa494bdd76a53a40db5cee618264f6ab31cb0538ba63c6bda",
    ),
    (
        "math/acos.c",
        11,
        "cc6f9017e7e2e0ef01516fa12c68aa63865e6415c90dc039dfce9abffae09a4c",
    ),
    (
        "math/__cosl.c",
        13,
        "fd644ce4ab8797b1220e2197b284212094a3b299bdf2c4faf66ead81b0fc620d",
    ),
    (
        "stdlib/qsort.c",
        20,
        "abed1def27c0e44baa761e715ad0ad3e7b6802e739d7049f6048b7732a92741e",
    ),
    (
        "math/exp.c",
        6,
        "7db56f21ca9b8915d36dd5099b707aafeb6a736eae798e19b76b074764e75f34",
    ),
    (
        "math/expf.c",
        6,
        "225123b9b3a47a083c06f2580c6b73d5cadae5cec545f9e928f7041ff837b4b4",
    ),
];

pub const CREDITS: [(&str, usize, usize); 7] = [
    ("src/framework/audio/detail/speech_fft_internal.h", 1, 43),
    (
        "src/framework/text/pronunciation/jieba_segmenter.cpp",
        1,
        25,
    ),
    (
        "src/framework/text/transliteration/japanese_kana.cpp",
        1,
        23,
    ),
    ("src/framework/text/TN/hindi.cpp", 31, 32),
    ("src/framework/decoders/ctc_host_decoder.cpp", 1, 2),
    ("src/framework/audio/kaldi_fbank.cpp", 19, 21),
    ("external/ggml/src/ggml-cpu/ops.cpp", 5813, 5814),
];

const WORKSTATION_PATH_MARKERS: [&[u8]; 4] = [b"/home/", b"/tmp/", b"/nix/store/", b"/Users/"];

pub fn sha256_hex(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

pub fn checked<'a>(data: &'a [u8], pin: &str, label: &str) -> Result<&'a [u8]> {
    let actual = sha256_hex(data);
    if actual != pin {
        bail!("Unrecognized {label} ({actual}). Review provenance before updating pins.");
    }
    Ok(data)
}

pub fn read_local(root: &Path, name: &str, pin: &str, limit: u64) -> Result<Vec<u8>> {
    let canonical_root = fs::canonicalize(root)
        .with_context(|| format!("Missing root directory: {}", root.display()))?;
    let path = canonical_root.join(name);
    let meta = fs::symlink_metadata(&path)
        .with_context(|| format!("Unsafe input or missing file: {name}"))?;
    let resolved = fs::canonicalize(&path).with_context(|| format!("Unsafe input: {name}"))?;
    if resolved != path || !meta.is_file() || meta.len() > limit {
        bail!("Unsafe input: {name}");
    }
    let data = fs::read(&path).with_context(|| format!("Failed reading {name}"))?;
    checked(&data, pin, name)?;
    Ok(data)
}

pub fn check_no_workstation_paths(name: &str, data: &[u8]) -> Result<()> {
    // Emscripten creates this virtual directory in its in-memory FS.
    let hay = if name == "audiocpp_cli.js" {
        replace_bytes(data, b"\"/home/web_user\"", b"")
    } else {
        data.to_vec()
    };
    for marker in WORKSTATION_PATH_MARKERS {
        if hay.windows(marker.len()).any(|w| w == marker) {
            bail!("Unexpected build path in {name}");
        }
    }
    Ok(())
}

fn replace_bytes(haystack: &[u8], needle: &[u8], replacement: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(haystack.len());
    let mut i = 0;
    while i < haystack.len() {
        if haystack[i..].starts_with(needle) {
            out.extend_from_slice(replacement);
            i += needle.len();
        } else {
            out.push(haystack[i]);
            i += 1;
        }
    }
    out
}

#[derive(Debug, serde::Serialize)]
pub struct RuntimeCheckFile {
    pub name: &'static str,
    pub bytes: usize,
    pub sha256: String,
    pub ok: bool,
}

/// Verify all five pinned runtime files inside `dir` (regular file, bounded size, SHA-256, no leaked paths).
pub fn verify_runtime_dir(dir: &Path) -> Result<Vec<RuntimeCheckFile>> {
    let mut report = Vec::with_capacity(RUNTIME_FILES.len());
    for &(name, _mime, pin) in &RUNTIME_FILES {
        let data = read_local(dir, name, pin, RUNTIME_MAX_FILE_BYTES)?;
        check_no_workstation_paths(name, &data)?;
        report.push(RuntimeCheckFile {
            name,
            bytes: data.len(),
            sha256: sha256_hex(&data),
            ok: true,
        });
    }
    Ok(report)
}

pub fn git(root: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .args([
            "--no-replace-objects",
            "--no-lazy-fetch",
            "--no-optional-locks",
            "-C",
        ])
        .arg(root)
        .args(["-c", "core.fsmonitor=false"])
        .args(args)
        .output()
        .with_context(|| format!("Failed running git in {}", root.display()))?;
    if !output.status.success() {
        bail!(
            "git {:?} failed in {}: {}",
            args,
            root.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    String::from_utf8(output.stdout).context("Non-UTF-8 git output")
}

pub fn check_checkout(root: &Path, revisions: &[&str]) -> Result<()> {
    let head = git(root, &["rev-parse", "HEAD"])?;
    let head = head.trim();
    let prefix = git(root, &["rev-parse", "--show-prefix"])?;
    let status = git(root, &["status", "--porcelain", "--untracked-files=normal"])?;
    if !revisions.contains(&head) || !prefix.trim().is_empty() || !status.is_empty() {
        bail!(
            "Expected clean approved checkout: {}",
            root.file_name().unwrap_or_default().to_string_lossy()
        );
    }
    Ok(())
}

pub fn approved_lab(lab: &Path) -> Result<()> {
    check_checkout(lab, &LAB_REVISIONS)?;
    let tree = git(lab, &["rev-parse", "HEAD:browser"])?;
    if tree.trim() != BROWSER_TREE {
        bail!("Wrong browser source tree");
    }
    Ok(())
}

/// Read a single named entry from a ZIP byte slice without extracting anything to disk.
pub fn read_zip_entry(
    archive: &[u8],
    target: &str,
    max_compressed: usize,
    expected_uncompressed: usize,
) -> Result<Vec<u8>> {
    // Locate End of Central Directory record (0x06054b50).
    let min_eocd = 22usize;
    if archive.len() < min_eocd {
        bail!("Truncated ZIP archive");
    }
    let search_start = archive.len().saturating_sub(min_eocd + 65_535);
    let mut eocd_pos = None;
    for pos in (search_start..=archive.len() - min_eocd).rev() {
        if &archive[pos..pos + 4] == b"PK\x05\x06" {
            eocd_pos = Some(pos);
            break;
        }
    }
    let eocd = eocd_pos.context("Missing ZIP end-of-central-directory record")?;
    let total_entries = u16::from_le_bytes(archive[eocd + 10..eocd + 12].try_into()?) as usize;
    let cd_size = u32::from_le_bytes(archive[eocd + 12..eocd + 16].try_into()?) as usize;
    let cd_offset = u32::from_le_bytes(archive[eocd + 16..eocd + 20].try_into()?) as usize;
    if cd_offset
        .checked_add(cd_size)
        .is_none_or(|end| end > archive.len())
    {
        bail!("Corrupt ZIP central directory bounds");
    }

    let mut pos = cd_offset;
    for _ in 0..total_entries {
        if pos + 46 > archive.len() || &archive[pos..pos + 4] != b"PK\x01\x02" {
            bail!("Corrupt ZIP central directory entry");
        }
        let method = u16::from_le_bytes(archive[pos + 10..pos + 12].try_into()?);
        let comp_size = u32::from_le_bytes(archive[pos + 20..pos + 24].try_into()?) as usize;
        let uncomp_size = u32::from_le_bytes(archive[pos + 24..pos + 28].try_into()?) as usize;
        let name_len = u16::from_le_bytes(archive[pos + 28..pos + 30].try_into()?) as usize;
        let extra_len = u16::from_le_bytes(archive[pos + 30..pos + 32].try_into()?) as usize;
        let comment_len = u16::from_le_bytes(archive[pos + 32..pos + 34].try_into()?) as usize;
        let local_offset = u32::from_le_bytes(archive[pos + 42..pos + 46].try_into()?) as usize;
        let name_start = pos + 46;
        let name_end = name_start + name_len;
        if name_end > archive.len() {
            bail!("Truncated ZIP entry name");
        }
        let name = std::str::from_utf8(&archive[name_start..name_end])
            .context("Non-UTF-8 ZIP entry name")?;
        if name == target {
            if uncomp_size != expected_uncompressed || comp_size > max_compressed {
                bail!("Unexpected ZIP entry size for {target}");
            }
            if local_offset + 30 > archive.len()
                || &archive[local_offset..local_offset + 4] != b"PK\x03\x04"
            {
                bail!("Corrupt ZIP local header for {target}");
            }
            let l_name_len =
                u16::from_le_bytes(archive[local_offset + 26..local_offset + 28].try_into()?)
                    as usize;
            let l_extra_len =
                u16::from_le_bytes(archive[local_offset + 28..local_offset + 30].try_into()?)
                    as usize;
            let data_start = local_offset + 30 + l_name_len + l_extra_len;
            let data_end = data_start
                .checked_add(comp_size)
                .filter(|&end| end <= archive.len())
                .context("ZIP entry payload out of bounds")?;
            let payload = &archive[data_start..data_end];
            let mut out = Vec::with_capacity(expected_uncompressed);
            match method {
                0 => out.extend_from_slice(payload),
                8 => {
                    let decoder = DeflateDecoder::new(Cursor::new(payload));
                    decoder
                        .take(expected_uncompressed as u64 + 1)
                        .read_to_end(&mut out)
                        .with_context(|| format!("Failed inflating {target}"))?;
                }
                _ => bail!("Unsupported ZIP compression method {method} for {target}"),
            }
            if out.len() != expected_uncompressed {
                bail!("Decompressed size mismatch for {target}");
            }
            return Ok(out);
        }
        pos = name_end + extra_len + comment_len;
    }
    bail!("Missing ZIP entry: {target}");
}

fn read_zip_entry_bounded(
    archive: &[u8],
    target: &str,
    max_uncompressed: usize,
) -> Result<Vec<u8>> {
    let min_eocd = 22usize;
    if archive.len() < min_eocd {
        bail!("Truncated ZIP archive");
    }
    let search_start = archive.len().saturating_sub(min_eocd + 65_535);
    let eocd = (search_start..=archive.len() - min_eocd)
        .rev()
        .find(|&pos| &archive[pos..pos + 4] == b"PK\x05\x06")
        .context("Missing ZIP EOCD")?;
    let total_entries = u16::from_le_bytes(archive[eocd + 10..eocd + 12].try_into()?) as usize;
    let cd_offset = u32::from_le_bytes(archive[eocd + 16..eocd + 20].try_into()?) as usize;
    let mut pos = cd_offset;
    for _ in 0..total_entries {
        if pos + 46 > archive.len() || &archive[pos..pos + 4] != b"PK\x01\x02" {
            bail!("Corrupt ZIP central directory entry");
        }
        let uncomp_size = u32::from_le_bytes(archive[pos + 24..pos + 28].try_into()?) as usize;
        let name_len = u16::from_le_bytes(archive[pos + 28..pos + 30].try_into()?) as usize;
        let extra_len = u16::from_le_bytes(archive[pos + 30..pos + 32].try_into()?) as usize;
        let comment_len = u16::from_le_bytes(archive[pos + 32..pos + 34].try_into()?) as usize;
        let name_end = pos + 46 + name_len;
        if name_end > archive.len() {
            bail!("Truncated ZIP entry name");
        }
        if std::str::from_utf8(&archive[pos + 46..name_end])? == target {
            if uncomp_size > max_uncompressed {
                bail!("ZIP entry {target} exceeds limit");
            }
            return read_zip_entry(archive, target, max_uncompressed, uncomp_size);
        }
        pos = name_end + extra_len + comment_len;
    }
    bail!("Missing ZIP entry: {target}");
}

pub fn read_reference(release: &Path) -> Result<Vec<u8>> {
    if release.is_dir() {
        read_local(release, "NOTICE.txt", RELEASE_NOTICE_SHA256, 2_000)?;
        return read_local(
            release,
            "sources/target.wav",
            WAV_SHA256,
            RUNTIME_MAX_FILE_BYTES,
        );
    }
    let meta = fs::symlink_metadata(release)
        .with_context(|| format!("Missing release: {}", release.display()))?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        bail!("Expected release directory or regular ZIP file");
    }
    let archive =
        fs::read(release).with_context(|| format!("Failed reading {}", release.display()))?;
    let audio = read_zip_entry(&archive, "v1/sources/target.wav", 1_000_000, 383_564)?;
    checked(&audio, WAV_SHA256, "target.wav")?;
    let terms = read_zip_entry(&archive, "v1/NOTICE.txt", 2_000, 1_758)?;
    checked(&terms, RELEASE_NOTICE_SHA256, "NOTICE.txt")?;
    Ok(audio)
}

fn strip_html_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.lines()
        .map(str::trim_end)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn rustc_sysroot() -> Result<PathBuf> {
    let out = Command::new("rustc")
        .args(["--print", "sysroot"])
        .output()
        .context("Failed invoking rustc --print sysroot")?;
    if !out.status.success() {
        bail!("rustc --print sysroot failed");
    }
    Ok(PathBuf::from(String::from_utf8(out.stdout)?.trim()))
}

fn controller_notices(repo_root: &Path) -> Result<Vec<String>> {
    let sysroot = rustc_sysroot()?;
    let copyright_path = fs::canonicalize(sysroot.join("share/doc/rust/COPYRIGHT-library.html"))?;
    let copyright = read_local(
        copyright_path.parent().context("missing parent")?,
        copyright_path
            .file_name()
            .context("missing file")?
            .to_str()
            .context("non-utf8")?,
        RUST_COPYRIGHT_SHA256,
        RUNTIME_MAX_FILE_BYTES,
    )?;
    let builtins_path = fs::canonicalize(
        sysroot.join("lib/rustlib/src/rust/library/compiler-builtins/LICENSE.txt"),
    )?;
    let builtins = read_local(
        builtins_path.parent().context("missing parent")?,
        builtins_path
            .file_name()
            .context("missing file")?
            .to_str()
            .context("non-utf8")?,
        COMPILER_BUILTINS_SHA256,
        RUNTIME_MAX_FILE_BYTES,
    )?;
    let license = read_local(repo_root, "LICENSE", LICENSE_SHA256, RUNTIME_MAX_FILE_BYTES)?;
    Ok(vec![
        "Website controller and runner".to_string(),
        String::from_utf8(license)?,
        "Rust 1.96.0: https://github.com/rust-lang/rust/tree/ac68faa20c58cbccd01ee7208bf3b6e93a7d7f96".to_string(),
        strip_html_tags(&String::from_utf8(copyright)?),
        String::from_utf8(builtins)?,
    ])
}

pub fn build_notices(repo_root: &Path, lab: &Path, emscripten: &Path) -> Result<Vec<u8>> {
    let runner_dir = repo_root.join("crates/web/runner");
    approved_lab(lab)?;
    let engine = fs::canonicalize(lab)?.join("private/audio.cpp");
    if fs::canonicalize(&engine)? != engine {
        bail!("Unexpected engine symlink");
    }
    check_checkout(&engine, &[ENGINE_REV])?;
    let mut sections = vec![
        "Runtime notices for the pinned audio.cpp JS and WASM below.\n\
         The VL3 build uses -ffile-prefix-map to remove local checkout paths. The original\n\
         link map identified 466 distinct archive-member and CLI object labels before Binaryen\n\
         optimization. Notices also cover compiled components not retained by the linker."
            .to_string(),
        format!("https://github.com/tyler274/voice-lab/tree/{}/browser (tree {BROWSER_TREE})", LAB_REVISIONS[0]),
        format!("Reference: https://github.com/tyler274/voice-lab/releases/tag/v1 sources/target.wav SHA-256 {WAV_SHA256}"),
        "v1/NOTICE.txt: Aha / Nihilux recordings, excerpts, transcripts and generated examples are\n\
         included with permission for this comparison. No general license to reuse\n\
         the voice or recordings is granted. No model weights are included."
            .to_string(),
        "Separate permission for dabney.moe: visitors may generate their own text in Aha\u{2019}s voice\n\
         using this website. This does not grant general reuse rights or change the v1 terms."
            .to_string(),
        "No model weights included. OmniVoice weights: CC BY-NC, noncommercial only.\n\
         https://huggingface.co/k2-fsa/OmniVoice/blob/3fc979d1cd72492cd679c5ac2611e0d7ac047ba1/README.md"
            .to_string(),
        format!("audio.cpp https://github.com/0xShug0/audio.cpp/tree/{ENGINE_REV}"),
    ];
    for (name, pin) in BINARIES {
        sections.push(format!("{name} SHA-256 {pin}"));
    }
    sections.push(
        "MIT terms in external/ggml/LICENSE also apply to the following MIT credits:\n\
         llama.cpp tokenizer (ggml authors), YaRN and transcribe.cpp. The four tokenizer Unicode\n\
         files match the following llama.cpp source after newline normalization. The BPE code\n\
         is adapted; the exact original import revision is not established.\n\
         https://github.com/ggml-org/llama.cpp/tree/0d049d6a9245ccffc6073743ff8b6bb24ac6a47b/src\n\
         https://github.com/handy-computer/transcribe.cpp/blob/c87109304c42707867f926fb7b9c378d9f46df8a/LICENSE"
            .to_string(),
    );
    let paths = git(
        &engine,
        &[
            "ls-tree",
            "-r",
            "--name-only",
            ENGINE_REV,
            "LICENSE",
            "external",
        ],
    )?;
    for name in paths.lines() {
        let upper = Path::new(name)
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_uppercase();
        if upper.starts_with("LICENSE")
            || upper.starts_with("NOTICE")
            || upper.starts_with("COPYING")
        {
            let blob = git(
                &engine,
                &["cat-file", "blob", &format!("{ENGINE_REV}:{name}")],
            )?;
            sections.push(name.to_string());
            sections.push(blob);
        }
    }
    for (name, first, last) in CREDITS {
        let blob = git(
            &engine,
            &["cat-file", "blob", &format!("{ENGINE_REV}:{name}")],
        )?;
        let slice = blob
            .lines()
            .skip(first - 1)
            .take(last - first + 1)
            .collect::<Vec<_>>()
            .join("\n");
        sections.push(name.to_string());
        sections.push(slice);
    }
    sections
        .push("CLDR 48: https://github.com/unicode-org/cldr/blob/release-48/LICENSE".to_string());
    sections.push(String::from_utf8(read_local(
        &runner_dir,
        "cldr48-LICENSE.txt",
        CLDR_SHA256,
        RUNTIME_MAX_FILE_BYTES,
    )?)?);
    sections.push("Emscripten 6.0.9-git, clang 22.1.8 https://github.com/emscripten-core/emscripten/tree/6.0.9".to_string());
    for (name, pin) in TOOLCHAIN {
        sections.push(name.to_string());
        sections.push(String::from_utf8(read_local(
            emscripten,
            name,
            pin,
            RUNTIME_MAX_FILE_BYTES,
        )?)?);
    }
    sections.push(
        "Additional musl notices. Arm MIT terms: see system/lib/libc/musl/COPYRIGHT above."
            .to_string(),
    );
    for (source, last, pin) in MUSL_HEADERS {
        let name = format!("system/lib/libc/musl/src/{source}");
        let text = String::from_utf8(read_local(emscripten, &name, pin, RUNTIME_MAX_FILE_BYTES)?)?;
        let head = text.lines().take(last).collect::<Vec<_>>().join("\n");
        sections.push(name);
        sections.push(head);
    }
    read_local(
        emscripten,
        "tools/ports/emdawnwebgpu.py",
        EMDAWN_PORT_PY_SHA256,
        RUNTIME_MAX_FILE_BYTES,
    )?;
    let archive = read_local(
        lab,
        "private/ports/emdawnwebgpu.175430.zip",
        PORT_SHA256,
        RUNTIME_MAX_FILE_BYTES,
    )?;
    sections.push(format!("https://github.com/google/dawn/releases/download/{DAWN_TAG}/emdawnwebgpu_pkg-{DAWN_TAG}.zip SHA-256 {PORT_SHA256}"));
    for (name, count) in [
        ("VERSION.txt", None),
        ("webgpu/src/LICENSE", None),
        ("webgpu/src/library_webgpu.js", Some(5)),
        ("webgpu/src/webgpu.cpp", Some(4)),
        ("webgpu_cpp/LICENSE", None),
        ("webgpu/include/webgpu/webgpu.h", Some(29)),
    ] {
        let bytes =
            read_zip_entry_bounded(&archive, &format!("emdawnwebgpu_pkg/{name}"), 2_000_000)?;
        let body = String::from_utf8(bytes)?;
        let trimmed = match count {
            Some(n) => body.lines().take(n).collect::<Vec<_>>().join("\n"),
            None => body,
        };
        sections.push(name.to_string());
        sections.push(trimmed);
    }
    sections.extend(controller_notices(repo_root)?);
    let joined = sections
        .iter()
        .map(|s| s.replace("\r\n", "\n").trim().to_string())
        .collect::<Vec<_>>()
        .join("\n\n");
    let mut normalized = joined
        .split('\n')
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n");
    normalized.push('\n');
    let bytes = normalized.into_bytes();
    checked(&bytes, NOTICES_SHA256, "runtime notice inventory")?;
    Ok(bytes)
}

pub fn stage_bundle(
    repo_root: &Path,
    lab: &Path,
    release: &Path,
    emscripten: &Path,
    output: &Path,
) -> Result<()> {
    if output.exists() || fs::symlink_metadata(output).is_ok() {
        bail!(
            "Refusing to replace an existing output: {}",
            output.display()
        );
    }
    let mut files: BTreeMap<&'static str, Vec<u8>> = BTreeMap::new();
    files.insert("notices.txt", build_notices(repo_root, lab, emscripten)?);
    files.insert("target.wav", read_reference(release)?);
    for (name, pin) in BINARIES {
        files.insert(
            name,
            read_local(
                lab,
                &format!("private/wasm32/bin/{name}"),
                pin,
                RUNTIME_MAX_FILE_BYTES,
            )?,
        );
    }
    let parent = output.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let work = parent.join(format!(".voice-stage-{}", std::process::id()));
    let _cleanup = TempDirGuard(work.clone());
    let out = work.join("runtime");
    fs::create_dir_all(&out)?;

    let src = repo_root.join("crates/web/runner/controller.rs");
    if !src.is_file() {
        bail!("Run from the website root (missing crates/web/runner/controller.rs)");
    }
    run_checked(Command::new("rustfmt").args(["--check"]).arg(&src))?;
    let test_bin = work.join("voice-test");
    run_checked(
        Command::new("rustc")
            .arg("--test")
            .arg(&src)
            .arg("-o")
            .arg(&test_bin),
    )?;
    run_checked(&mut Command::new(&test_bin))?;
    let sysroot = rustc_sysroot()?;
    let controller_out = out.join("controller.wasm");
    run_checked(
        Command::new("rustc")
            .args([
                "--crate-type",
                "cdylib",
                "--target",
                "wasm32-unknown-unknown",
            ])
            .arg(format!("--remap-path-prefix={}=/rust", sysroot.display()))
            .arg("-O")
            .arg(&src)
            .arg("-o")
            .arg(&controller_out),
    )?;
    let controller = read_local(
        &out,
        "controller.wasm",
        CONTROLLER_SHA256,
        RUNTIME_MAX_FILE_BYTES,
    )?;
    files.insert("controller.wasm", controller);
    for (name, data) in &files {
        check_no_workstation_paths(name, data)?;
        fs::write(out.join(name), data)?;
    }
    fs::rename(&out, output)?;
    Ok(())
}

fn run_checked(cmd: &mut Command) -> Result<()> {
    let status = cmd.status().context("Failed spawning subprocess")?;
    if !status.success() {
        bail!("Command failed with status {status}");
    }
    Ok(())
}

struct TempDirGuard(PathBuf);
impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn clone_shared(src: &Path, dst: &Path, revision: &str) -> Result<()> {
    run_checked(
        Command::new("git")
            .args(["clone", "--shared", "--no-checkout"])
            .arg(src)
            .arg(dst),
    )?;
    run_checked(
        Command::new("git")
            .arg("-C")
            .arg(dst)
            .args(["checkout", "--detach", revision]),
    )?;
    check_checkout(dst, &[revision])
}

pub fn rebuild_lab(src: &Path, dst: &Path) -> Result<()> {
    let src = fs::canonicalize(src)?;
    approved_lab(&src)?;
    let engine = src.join("private/audio.cpp");
    check_checkout(&engine, &[ENGINE_REV])?;
    let archive_rel = "private/ports/emdawnwebgpu.175430.zip";
    let port = read_local(&src, archive_rel, PORT_SHA256, RUNTIME_MAX_FILE_BYTES)?;
    if dst.exists() {
        bail!("Refusing to reuse existing destination: {}", dst.display());
    }
    fs::create_dir_all(dst)?;
    let head = git(&src, &["rev-parse", "HEAD"])?;
    clone_shared(&src, dst, head.trim())?;
    clone_shared(&engine, &dst.join("private/audio.cpp"), ENGINE_REV)?;
    let dst_archive = dst.join(archive_rel);
    if let Some(parent) = dst_archive.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&dst_archive, &port)?;
    let status = Command::new("bash")
        .arg("browser/build")
        .current_dir(dst)
        .env("JOBS", "4")
        .env("EMCC_CORES", "4")
        .env("CCACHE_DISABLE", "1")
        .env(
            "EMCC_CFLAGS",
            format!("-ffile-prefix-map={}=/vl3", dst.display()),
        )
        .status()
        .context("Failed running browser/build")?;
    if !status.success() {
        bail!("browser/build failed with status {status}");
    }
    for name in ["a.out.js", "a.out.wasm"] {
        let probe = dst.join(name);
        if fs::symlink_metadata(&probe).is_ok_and(|m| m.is_file()) {
            fs::rename(&probe, dst.join("private").join(name))?;
        }
    }
    approved_lab(dst)?;
    for (name, pin) in BINARIES {
        read_local(
            dst,
            &format!("private/wasm32/bin/{name}"),
            pin,
            RUNTIME_MAX_FILE_BYTES,
        )?;
        println!("{name} {pin}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::TempDir;

    fn make_stored_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = Vec::new();
        let mut central = Vec::new();
        for (name, data) in entries {
            let offset = buf.len() as u32;
            let name_b = name.as_bytes();
            let size = data.len() as u32;
            buf.extend_from_slice(b"PK\x03\x04");
            buf.extend_from_slice(&20u16.to_le_bytes());
            buf.extend_from_slice(&0u16.to_le_bytes());
            buf.extend_from_slice(&0u16.to_le_bytes());
            buf.extend_from_slice(&0u16.to_le_bytes());
            buf.extend_from_slice(&0u16.to_le_bytes());
            buf.extend_from_slice(&0u32.to_le_bytes());
            buf.extend_from_slice(&size.to_le_bytes());
            buf.extend_from_slice(&size.to_le_bytes());
            buf.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
            buf.extend_from_slice(&0u16.to_le_bytes());
            buf.extend_from_slice(name_b);
            buf.extend_from_slice(data);

            central.extend_from_slice(b"PK\x01\x02");
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u32.to_le_bytes());
            central.extend_from_slice(&size.to_le_bytes());
            central.extend_from_slice(&size.to_le_bytes());
            central.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u32.to_le_bytes());
            central.extend_from_slice(&offset.to_le_bytes());
            central.extend_from_slice(name_b);
        }
        let cd_offset = buf.len() as u32;
        let cd_size = central.len() as u32;
        buf.extend_from_slice(&central);
        buf.extend_from_slice(b"PK\x05\x06");
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        buf.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        buf.extend_from_slice(&cd_size.to_le_bytes());
        buf.extend_from_slice(&cd_offset.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf
    }

    #[test]
    fn bad_digest_missing_file_and_symlink_are_rejected() {
        let dir = TempDir::new().unwrap();
        let err = read_local(dir.path(), "LICENSE", PORT_SHA256, RUNTIME_MAX_FILE_BYTES)
            .unwrap_err()
            .to_string();
        assert!(err.contains("Unsafe input"), "{err}");

        let path = dir.path().join("LICENSE");
        fs::write(&path, b"substituted").unwrap();
        let err = read_local(dir.path(), "LICENSE", PORT_SHA256, RUNTIME_MAX_FILE_BYTES)
            .unwrap_err()
            .to_string();
        assert!(err.contains("Unrecognized"), "{err}");

        #[cfg(unix)]
        {
            let alias = dir.path().join("alias");
            std::os::unix::fs::symlink(&path, &alias).unwrap();
            let pin = sha256_hex(b"substituted");
            let err = read_local(dir.path(), "alias", &pin, RUNTIME_MAX_FILE_BYTES)
                .unwrap_err()
                .to_string();
            assert!(err.contains("Unsafe input"), "{err}");
        }
    }

    #[test]
    fn refuse_dirty_or_wrong_revision() {
        let dir = TempDir::new().unwrap();
        let run = |args: &[&str]| {
            let status = Command::new("git")
                .arg("-C")
                .arg(dir.path())
                .args(args)
                .status()
                .unwrap();
            assert!(status.success(), "git {args:?} failed");
        };
        run(&["init", "-q"]);
        run(&[
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.org",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-qm",
            "fixture",
            "--allow-empty",
        ]);
        assert!(check_checkout(dir.path(), &LAB_REVISIONS).is_err());
        let rev = git(dir.path(), &["rev-parse", "HEAD"]).unwrap();
        let rev = rev.trim();
        check_checkout(dir.path(), &[rev]).unwrap();
        fs::write(dir.path().join("dirty"), b"").unwrap();
        assert!(check_checkout(dir.path(), &[rev]).is_err());
    }

    #[test]
    fn reject_unverified_reference_without_extracting() {
        let dir = TempDir::new().unwrap();
        let archive_path = dir.path().join("release.zip");
        let zeros = vec![0u8; 383_564];
        let zip = make_stored_zip(&[
            ("../escape", b"not a target"),
            ("v1/sources/target.wav", &zeros),
        ]);
        fs::File::create(&archive_path)
            .unwrap()
            .write_all(&zip)
            .unwrap();
        let err = read_reference(&archive_path).unwrap_err().to_string();
        assert!(err.contains("Unrecognized target.wav"), "{err}");
        let entries: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(entries, vec!["release.zip"]);
    }

    #[test]
    fn never_replace_existing_output() {
        let dir = TempDir::new().unwrap();
        let out = dir.path().join("runtime");
        fs::create_dir(&out).unwrap();
        let err = stage_bundle(dir.path(), dir.path(), dir.path(), dir.path(), &out)
            .unwrap_err()
            .to_string();
        assert!(err.contains("Refusing to replace"), "{err}");
    }

    #[test]
    fn embedded_workstation_paths_are_rejected() {
        let err = check_no_workstation_paths("controller.wasm", b"/home/builder/source")
            .unwrap_err()
            .to_string();
        assert!(err.contains("Unexpected build path"), "{err}");
        check_no_workstation_paths("audiocpp_cli.js", br#"fs.mkdir("/home/web_user")"#).unwrap();
    }

    #[test]
    fn committed_runtime_bundle_verifies_offline() {
        let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
        let runtime_dir = repo_root.join("crates/web/runner/runtime");
        let report = verify_runtime_dir(&runtime_dir).unwrap();
        assert_eq!(report.len(), 5);
        assert!(report.iter().all(|f| f.ok));
    }
}
