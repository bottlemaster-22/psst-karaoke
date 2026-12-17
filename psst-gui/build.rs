//! Gives the Windows exe its icon and the name Task Manager shows.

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
