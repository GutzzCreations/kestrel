//! Compiles the shaders at build time, so the app starts faster and never loads a compiler, and
//! writes the executable's icon, manifest and version information.

use std::{env, fs, path::PathBuf};
use windows::{
    Win32::Graphics::Direct3D::{Fxc::*, ID3DBlob},
    core::PCSTR,
};

#[path = "src/icon.rs"]
mod icon;

fn main() {
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let list = [
        ("quad", "vs", "vs_5_0"),
        ("quad", "ps", "ps_5_0"),
        ("nv12", "vs", "vs_5_0"),
        ("nv12", "ps_y", "ps_5_0"),
        ("nv12", "ps_uv", "ps_5_0"),
        ("nv12", "ps_y_hdr", "ps_5_0"),
        ("nv12", "ps_uv_hdr", "ps_5_0"),
        ("nv12", "ps_scale", "ps_5_0"),
        ("ui", "vs", "vs_5_0"),
        ("ui", "ps", "ps_5_0"),
        ("meter", "vs", "vs_5_0"),
        ("meter", "ps", "ps_5_0"),
    ];
    println!("cargo:rerun-if-changed=build.rs");
    for (file, entry, target) in list {
        let path = format!("shaders/{file}.hlsl");
        println!("cargo:rerun-if-changed={path}");
        let source = fs::read(&path).unwrap();
        fs::write(out.join(format!("{file}_{entry}.cso")), compile(&path, &source, entry, target)).unwrap();
    }
    println!("cargo:rerun-if-changed=src/icon.rs");
    let res = out.join("kestrel.res");
    fs::write(&res, resources()).unwrap();
    println!("cargo:rustc-link-arg-bins={}", res.display());
}

fn compile(name: &str, source: &[u8], entry: &str, target: &str) -> Vec<u8> {
    let c = |s: &str| format!("{s}\0").into_bytes();
    let (name, entry, target) = (c(name), c(entry), c(target));
    let (mut code, mut errors): (Option<ID3DBlob>, Option<ID3DBlob>) = (None, None);
    let bytes = |b: &ID3DBlob| unsafe {
        std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize()).to_vec()
    };
    let result = unsafe {
        D3DCompile(
            source.as_ptr() as _,
            source.len(),
            PCSTR(name.as_ptr()),
            None,
            None,
            PCSTR(entry.as_ptr()),
            PCSTR(target.as_ptr()),
            D3DCOMPILE_OPTIMIZATION_LEVEL3 | D3DCOMPILE_WARNINGS_ARE_ERRORS,
            0,
            &mut code,
            Some(&mut errors),
        )
    };
    if result.is_err() {
        panic!("{}", errors.map(|e| String::from_utf8_lossy(&bytes(&e)).into_owned()).unwrap_or_default());
    }
    bytes(&code.unwrap())
}

/// A compiled resource file, which the linker takes as it is.
fn resources() -> Vec<u8> {
    const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
    <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
  </windowsSettings></application>
</assembly>"#;
    let mut out = Vec::new();
    let mut add = |kind: u16, id: u16, data: &[u8]| {
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(32u32.to_le_bytes());
        for v in [0xffff, kind, 0xffff, id] {
            out.extend(v.to_le_bytes());
        }
        out.extend(0u32.to_le_bytes());
        out.extend(if kind == 0 { 0u16 } else { 0x30 }.to_le_bytes());
        out.extend(if kind == 0 { 0u16 } else { 1033 }.to_le_bytes());
        out.extend([0; 8]);
        out.extend(data);
        out.resize(out.len().next_multiple_of(4), 0);
    };
    add(0, 0, &[]);
    let sizes = [16usize, 24, 32, 48, 64, 128];
    let mut group = Vec::new();
    for v in [0u16, 1, sizes.len() as u16] {
        group.extend(v.to_le_bytes());
    }
    for (i, n) in sizes.into_iter().enumerate() {
        let mask = n.div_ceil(32) * 4 * n;
        let mut image = Vec::new();
        for v in [40, n as u32, 2 * n as u32, 1 | 32 << 16, 0, (n * n * 4 + mask) as u32, 0, 0, 0, 0] {
            image.extend(v.to_le_bytes());
        }
        // Rows go bottom up, as BGRA.
        for row in icon::render(n).chunks(n * 4).rev() {
            image.extend(row.chunks(4).flat_map(|p| [p[2], p[1], p[0], p[3]]));
        }
        image.resize(image.len() + mask, 0);
        let id = i as u16 + 1;
        add(3, id, &image);
        group.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        group.extend((image.len() as u32).to_le_bytes());
        group.extend(id.to_le_bytes());
    }
    add(14, 1, &group);
    add(16, 1, &version());
    add(24, 1, MANIFEST.as_bytes());
    out
}

/// One node of a version resource. `words` is the value's length as the format counts it.
fn node(key: &str, text: bool, words: usize, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
    let mut b = vec![0; 6];
    b.extend(wide(key));
    b.resize(b.len().next_multiple_of(4), 0);
    b.extend(value);
    for c in children {
        b.resize(b.len().next_multiple_of(4), 0);
        b.extend(c);
    }
    let len = b.len() as u16;
    b[0..2].copy_from_slice(&len.to_le_bytes());
    b[2..4].copy_from_slice(&(words as u16).to_le_bytes());
    b[4..6].copy_from_slice(&(text as u16).to_le_bytes());
    b
}

fn wide(s: &str) -> Vec<u8> {
    s.encode_utf16().chain([0]).flat_map(|c| c.to_le_bytes()).collect()
}

fn version() -> Vec<u8> {
    let number = env::var("CARGO_PKG_VERSION").unwrap();
    let p: Vec<u32> = number.split('.').map(|v| v.parse().unwrap_or(0)).collect();
    let (high, low) = (p[0] << 16 | p[1], p[2] << 16);
    let fixed = [0xfeef04bd, 0x10000, high, low, high, low, 0x3f, 0, 0x40004, 1, 0, 0, 0];
    let fixed: Vec<u8> = fixed.iter().flat_map(|v: &u32| v.to_le_bytes()).collect();
    let strings = [("FileDescription", "Kestrel"), ("ProductName", "Kestrel"), ("FileVersion", &number), ("ProductVersion", &number)]
        .map(|(k, v)| node(k, true, v.len() + 1, &wide(v), &[]));
    let table = node("040904b0", true, 0, &[], &strings);
    let language = node("Translation", false, 4, &[0x09, 0x04, 0xb0, 0x04], &[]);
    let info = [node("StringFileInfo", true, 0, &[], &[table]), node("VarFileInfo", true, 0, &[], &[language])];
    node("VS_VERSION_INFO", false, fixed.len(), &fixed, &info)
}
