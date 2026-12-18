//! Gives the Windows exe its icon and the name Task Manager shows, and links whisper.cpp
//! into it whole when building for Windows with MinGW.

use std::{
    env, fs,
    path::{Path, PathBuf},
};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(env::var("OUT_DIR").expect("cargo sets OUT_DIR"));
    let ico = out.join("logo.ico");
    write_ico(&ico);
    attach(&out, &ico);
    let target = env::var("TARGET").unwrap_or_default();
    if env::var_os("CARGO_FEATURE_VOICE").is_some() && target.ends_with("-gnu") {
        link_whisper(&out, &target);
    }
}

/// whisper-rs-sys picks Windows' libraries by the machine it builds on, so a build from
/// Linux misses some; and it links the C++ runtime as a DLL, which Windows doesn't have.
/// Links both into the exe.
fn link_whisper(out: &Path, target: &str) {
    println!("cargo:rustc-link-arg=-ladvapi32");
    println!("cargo:rustc-link-arg=-lmingw32");
    // `-lstdc++` finds the static archive first when it is alone in a folder searched
    // before the compiler's own, which also holds the DLL's import library.
    let arch = target.split('-').next().unwrap_or("x86_64");
    let gxx = format!("{arch}-w64-mingw32-g++");
    let found = std::process::Command::new(&gxx)
        .arg("-print-file-name=libstdc++.a")
        .output();
    let archive = match found {
        Ok(out) if out.status.success() => {
            PathBuf::from(String::from_utf8_lossy(&out.stdout).trim().to_string())
        }
        _ => {
            println!("cargo:warning=Could not run {gxx}: the exe needs libstdc++-6.dll");
            return;
        }
    };
    if !archive.is_absolute() || !archive.is_file() {
        println!("cargo:warning=No static libstdc++ found: the exe needs libstdc++-6.dll");
        return;
    }
    let dir = out.join("static-cxx");
    let copied = fs::create_dir_all(&dir).and_then(|_| fs::copy(&archive, dir.join("libstdc++.a")));
    if copied.is_err() {
        println!("cargo:warning=Could not copy libstdc++.a: the exe needs libstdc++-6.dll");
        return;
    }
    println!("cargo:rustc-link-search=native={}", dir.display());
}

/// Packs the logo PNGs into an .ico as they are: icons may hold PNG images
/// directly, so nothing needs decoding.
fn write_ico(path: &Path) {
    let sizes = [32u32, 64, 128, 256];
    let images: Vec<Vec<u8>> = sizes
        .iter()
        .map(|s| fs::read(format!("assets/logo_{s}.png")).expect("logo PNG"))
        .collect();
    let mut ico = Vec::new();
    ico.extend_from_slice(&[0, 0, 1, 0]);
    ico.extend_from_slice(&(sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (size, png) in sizes.iter().zip(&images) {
        // A side of 256 is written as 0.
        let side = (*size % 256) as u8;
        ico.extend_from_slice(&[side, side, 0, 0]);
        ico.extend_from_slice(&1u16.to_le_bytes());
        ico.extend_from_slice(&32u16.to_le_bytes());
        ico.extend_from_slice(&(png.len() as u32).to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        offset += png.len() as u32;
    }
    for png in &images {
        ico.extend_from_slice(png);
    }
    fs::write(path, ico).expect("write logo.ico");
}

#[cfg(windows)]
fn attach(_out: &Path, ico: &Path) {
    let mut res = winres::WindowsResource::new();
    res.set_icon(ico.to_str().expect("UTF-8 path"));
    res.set("FileDescription", "Psst");
    res.set("ProductName", "Psst");
    res.compile().expect("Could not attach exe icon");
}

/// Building for Windows elsewhere: compile the resources with MinGW's windres
/// and hand the object straight to the linker, which would drop it from a
/// static library since nothing refers to it.
#[cfg(not(windows))]
fn attach(out: &Path, ico: &Path) {
    let target = env::var("TARGET").unwrap_or_default();
    if !target.ends_with("-gnu") {
        return;
    }
    let arch = target.split('-').next().unwrap_or("x86_64");
    let windres = format!("{arch}-w64-mingw32-windres");
    let version = env::var("CARGO_PKG_VERSION").unwrap_or_default();
    let mut numbers: Vec<String> = version
        .split(['.', '-', '+'])
        .take(3)
        .map(|n| n.parse::<u16>().unwrap_or(0).to_string())
        .collect();
    numbers.resize(4, "0".into());
    let numbers = numbers.join(",");
    let rc = out.join("psst.rc");
    let script = format!(
        "1 ICON \"{ico}\"\n\
         1 VERSIONINFO\n\
         FILEVERSION {numbers}\n\
         PRODUCTVERSION {numbers}\n\
         BEGIN\n\
         BLOCK \"StringFileInfo\"\n\
         BEGIN\n\
         BLOCK \"040904B0\"\n\
         BEGIN\n\
         VALUE \"FileDescription\", \"Psst\"\n\
         VALUE \"ProductName\", \"Psst\"\n\
         VALUE \"FileVersion\", \"{version}\"\n\
         VALUE \"ProductVersion\", \"{version}\"\n\
         END\n\
         END\n\
         BLOCK \"VarFileInfo\"\n\
         BEGIN\n\
         VALUE \"Translation\", 0x409, 1200\n\
         END\n\
         END\n",
        ico = ico.display().to_string().replace('\\', "/"),
    );
    fs::write(&rc, script).expect("write psst.rc");
    let object = out.join("psst-resources.o");
    let built = std::process::Command::new(&windres)
        .arg("-i")
        .arg(&rc)
        .arg("-O")
        .arg("coff")
        .arg("-o")
        .arg(&object)
        .status();
    match built {
        Ok(status) if status.success() => {
            println!("cargo:rustc-link-arg-bins={}", object.display())
        }
        _ => println!("cargo:warning=Could not run {windres}: the exe gets no icon"),
    }
}
