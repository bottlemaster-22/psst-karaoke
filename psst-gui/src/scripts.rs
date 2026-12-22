//! Faces for the scripts Psst does not carry: Japanese, Korean, Chinese, Arabic, Thai and the
//! rest. They are the system's own, looked for only when such a title is on screen, and mapped
//! rather than read, so the many megabytes of a Chinese face cost no memory.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

use egui::{
    epaint::text::{FallbackRequest, FontInsert, FontPriority, InsertFontFamily},
    FontData, FontFamily, FontTweak,
};

use crate::theme;

/// A mapped font file.
#[derive(Clone)]
struct Mapped(Arc<memmap2::Mmap>);

impl AsRef<[u8]> for Mapped {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

/// Files to look in, best first: the bold cut and the regular one. Japanese comes before
/// Chinese, since both have most Han characters and draw some of them differently.
#[cfg(windows)]
const FILES: &[(&str, &str)] = &[
    ("YuGothB.ttc", "YuGothM.ttc"),
    ("meiryob.ttc", "meiryo.ttc"),
    ("msgothic.ttc", "msgothic.ttc"),
    ("malgunbd.ttf", "malgun.ttf"),
    ("msyhbd.ttc", "msyh.ttc"),
    ("msjhbd.ttc", "msjh.ttc"),
    ("simsun.ttc", "simsun.ttc"),
    ("segoeuib.ttf", "segoeui.ttf"),
    ("LeelaUIb.ttf", "LeelawUI.ttf"),
    ("NirmalaB.ttf", "Nirmala.ttf"),
    ("Nirmala.ttc", "Nirmala.ttc"),
    ("ebrimabd.ttf", "ebrima.ttf"),
    ("mmrtextb.ttf", "mmrtext.ttf"),
    ("seguisym.ttf", "seguisym.ttf"),
];

#[cfg(target_os = "macos")]
const FILES: &[(&str, &str)] = &[
    ("ヒラギノ角ゴシック W7.ttc", "ヒラギノ角ゴシック W4.ttc"),
    ("AppleSDGothicNeo.ttc", "AppleSDGothicNeo.ttc"),
    ("PingFang.ttc", "PingFang.ttc"),
    ("STHeiti Medium.ttc", "STHeiti Light.ttc"),
    ("Supplemental/Arial Unicode.ttf", "Supplemental/Arial Unicode.ttf"),
    ("Apple Symbols.ttf", "Apple Symbols.ttf"),
];

#[cfg(not(any(windows, target_os = "macos")))]
const FILES: &[(&str, &str)] = &[
    ("opentype/noto/NotoSansCJK-Bold.ttc", "opentype/noto/NotoSansCJK-Regular.ttc"),
    ("noto-cjk/NotoSansCJK-Bold.ttc", "noto-cjk/NotoSansCJK-Regular.ttc"),
    (
        "google-noto-cjk/NotoSansCJK-Bold.ttc",
        "google-noto-cjk/NotoSansCJK-Regular.ttc",
    ),
    ("opentype/ipafont-gothic/ipag.ttf", "opentype/ipafont-gothic/ipag.ttf"),
    ("truetype/droid/DroidSansFallbackFull.ttf", "truetype/droid/DroidSansFallbackFull.ttf"),
    ("truetype/wqy/wqy-zenhei.ttc", "truetype/wqy/wqy-zenhei.ttc"),
    ("truetype/nanum/NanumGothicBold.ttf", "truetype/nanum/NanumGothic.ttf"),
    ("truetype/noto/NotoSansArabic-Bold.ttf", "truetype/noto/NotoSansArabic-Regular.ttf"),
    ("truetype/noto/NotoSansHebrew-Bold.ttf", "truetype/noto/NotoSansHebrew-Regular.ttf"),
    ("truetype/noto/NotoSansThai-Bold.ttf", "truetype/noto/NotoSansThai-Regular.ttf"),
    (
        "truetype/noto/NotoSansDevanagari-Bold.ttf",
        "truetype/noto/NotoSansDevanagari-Regular.ttf",
    ),
    ("truetype/tlwg/Loma-Bold.ttf", "truetype/tlwg/Loma.ttf"),
    ("truetype/dejavu/DejaVuSans-Bold.ttf", "truetype/dejavu/DejaVuSans.ttf"),
    ("TTF/DejaVuSans-Bold.ttf", "TTF/DejaVuSans.ttf"),
];

fn folder() -> PathBuf {
    if cfg!(windows) {
        let windows = std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into());
        Path::new(&windows).join("Fonts")
    } else if cfg!(target_os = "macos") {
        "/System/Library/Fonts".into()
    } else {
        "/usr/share/fonts".into()
    }
}

/// The files that are there, opened once: `[bold, regular]` for each of [`FILES`].
fn files() -> &'static [[Option<Mapped>; 2]] {
    static OPEN: OnceLock<Vec<[Option<Mapped>; 2]>> = OnceLock::new();
    OPEN.get_or_init(|| {
        let folder = folder();
        let open = |name: &str| {
            let file = std::fs::File::open(folder.join(name)).ok()?;
            // SAFETY: a system font, which nothing rewrites in place while programs run.
            let map = unsafe { memmap2::Mmap::map(&file) }.ok()?;
            Some(Mapped(Arc::new(map)))
        };
        FILES
            .iter()
            .map(|(bold, regular)| [open(bold), open(regular)])
            .collect()
    })
}

/// A system face with a glyph for what `request` could not draw.
pub fn find(request: &FallbackRequest<'_>) -> Option<FontInsert> {
    let wanted = request.cluster.chars().next()?;
    let named = |name: &str| *request.family == FontFamily::Name(name.into());
    let poster = named(theme::FAMILY_POSTER);
    let heavy = poster || named(theme::FAMILY_DISPLAY) || named(theme::FAMILY_SEMIBOLD);
    for (open, (bold, regular)) in files().iter().zip(FILES) {
        let order = if heavy { [0, 1] } else { [1, 0] };
        for i in order {
            let Some(file) = &open[i] else { continue };
            let has = ttf_parser::Face::parse(file.as_ref(), 0)
                .is_ok_and(|face| face.glyph_index(wanted).is_some());
            if !has {
                continue;
            }
            let name = if i == 0 { bold } else { regular };
            log::info!("fonts: {name} for “{wanted}”");
            let mut data = FontData::from_blob(Arc::new(file.clone()), 0);
            if poster {
                // Full-width characters stand taller than the poster face's capitals.
                data = data.tweak(FontTweak {
                    scale: 0.82,
                    y_offset_factor: -0.02,
                    ..FontTweak::default()
                });
            }
            return Some(FontInsert::new(
                &format!("{name}{}", if poster { " poster" } else { "" }),
                data,
                vec![InsertFontFamily {
                    family: request.family.clone(),
                    priority: FontPriority::Lowest,
                }],
            ));
        }
    }
    None
}
