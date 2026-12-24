//! The fonts installed with Windows, for the characters the bundled fonts do not have (ADR-0036):
//! emoji, Chinese, Japanese, Korean and symbols.
//!
//! The engine asks for a font when a text needs it. Its file is mapped in memory, not read: these
//! files weigh 13 to 20 MiB, and only the pages of the characters drawn are ever loaded. Nothing is
//! copied, neither to disk nor in the repository.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use swiftpeek_text::{FallbackFile, FallbackFont, FallbackFonts};
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_DELETE, FILE_SHARE_READ};
use windows_sys::Win32::System::Memory::{
    CreateFileMappingW, FILE_MAP_READ, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, PAGE_READONLY,
    UnmapViewOfFile,
};
use windows_sys::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;

/// Files of a font, the best first. They come with every edition of Windows 10 and 11.
fn files(font: FallbackFont, bold: bool) -> &'static [&'static str] {
    match (font, bold) {
        (FallbackFont::Emoji, _) => &["seguiemj.ttf"],
        (FallbackFont::Symbols, _) => &["seguisym.ttf"],
        // The regular weight of Yu Gothic is thinner than the text around it.
        (FallbackFont::Japanese, false) => &["YuGothM.ttc", "YuGothR.ttc", "msgothic.ttc"],
        (FallbackFont::Japanese, true) => &["YuGothB.ttc"],
        (FallbackFont::SimplifiedChinese, false) => &["msyh.ttc", "simsun.ttc"],
        (FallbackFont::SimplifiedChinese, true) => &["msyhbd.ttc"],
        (FallbackFont::TraditionalChinese, false) => &["msjh.ttc", "mingliub.ttc"],
        (FallbackFont::TraditionalChinese, true) => &["msjhbd.ttc"],
        (FallbackFont::Korean, false) => &["malgun.ttf"],
        (FallbackFont::Korean, true) => &["malgunbd.ttf"],
    }
}

/// The fonts folder of Windows. Its files are mapped once for the whole process.
pub(crate) struct SystemFonts {
    folder: PathBuf,
    open: Mutex<HashMap<&'static str, Option<FallbackFile>>>,
}

impl SystemFonts {
    pub(crate) fn new() -> Option<Self> {
        let mut path = [0u16; 260];
        let room = u32::try_from(path.len()).ok()?;
        // SAFETY: `path` is a writable buffer of `room` UTF-16 units.
        let len = unsafe { GetSystemWindowsDirectoryW(path.as_mut_ptr(), room) };
        // A length over the buffer is the one that was needed.
        let path = path.get(..usize::try_from(len).ok()?)?;
        (!path.is_empty())
            .then(|| Self::in_folder(&Path::new(&String::from_utf16_lossy(path)).join("Fonts")))
    }

    pub(crate) fn in_folder(folder: &Path) -> Self {
        Self {
            folder: folder.to_owned(),
            open: Mutex::default(),
        }
    }
}

impl FallbackFonts for SystemFonts {
    fn font(&self, font: FallbackFont, bold: bool) -> Option<FallbackFile> {
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        files(font, bold).iter().find_map(|name| {
            open.entry(name)
                .or_insert_with(|| {
                    let file = MappedFile::open(&self.folder.join(name))?;
                    // The first face of each collection is the one for texts, the next ones are
                    // for the menus of Windows (narrower kana).
                    Some(FallbackFile::new(Arc::new(file), 0))
                })
                .clone()
        })
    }
}

/// A file seen as memory, read only.
struct MappedFile {
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    len: usize,
    /// Kept open without `FILE_SHARE_WRITE`: nobody can change the bytes under the view. Windows
    /// can still replace the file by another one (an update), which leaves this one as it is.
    _file: File,
}

// SAFETY: the view is read-only memory of the process, valid from any thread until `drop`.
unsafe impl Send for MappedFile {}
// SAFETY: as above; nothing writes to it.
unsafe impl Sync for MappedFile {}

impl MappedFile {
    fn open(path: &Path) -> Option<Self> {
        let file = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
            .open(path)
            .ok()?;
        let len = usize::try_from(file.metadata().ok()?.len()).ok()?;
        if len == 0 {
            return None;
        }
        // SAFETY: the handle is open for reading; default security, whole file, no name.
        let mapping = unsafe {
            CreateFileMappingW(
                file.as_raw_handle(),
                std::ptr::null(),
                PAGE_READONLY,
                0,
                0,
                std::ptr::null(),
            )
        };
        if mapping.is_null() {
            return None;
        }
        // SAFETY: `mapping` is a valid mapping of the whole file (length 0: all of it).
        let view = unsafe { MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, 0) };
        // SAFETY: `mapping` was created above and is not used again; the view keeps what it needs.
        unsafe { CloseHandle(mapping) };
        (!view.Value.is_null()).then_some(Self {
            view,
            len,
            _file: file,
        })
    }
}

impl AsRef<[u8]> for MappedFile {
    fn as_ref(&self) -> &[u8] {
        // SAFETY: the view holds `len` readable bytes (the size of the file, which cannot shrink
        // nor change while it is open without write sharing) and lives as long as `self`.
        unsafe { std::slice::from_raw_parts(self.view.Value.cast::<u8>(), self.len) }
    }
}

impl Drop for MappedFile {
    fn drop(&mut self) {
        // SAFETY: `view` came from `MapViewOfFile` and is unmapped once.
        unsafe { UnmapViewOfFile(self.view) };
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn test_font(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/fonts")
            .join(name)
    }

    /// A folder with one emoji font and one Japanese font, under the names Windows gives them.
    #[test]
    fn a_folder_gives_the_fonts_it_has() {
        let folder = std::env::temp_dir().join(format!("swiftpeek-fonts-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::copy(test_font("TestEmoji.ttf"), folder.join("seguiemj.ttf")).unwrap();
        std::fs::copy(test_font("TestJapanese.ttf"), folder.join("msgothic.ttc")).unwrap();
        std::fs::write(folder.join("malgun.ttf"), b"").unwrap();
        let fonts = SystemFonts::in_folder(&folder);
        assert!(fonts.font(FallbackFont::Emoji, false).is_some());
        assert!(fonts.font(FallbackFont::Emoji, true).is_some());
        // The best file is not there: the next one.
        assert!(fonts.font(FallbackFont::Japanese, false).is_some());
        assert!(fonts.font(FallbackFont::Japanese, true).is_none());
        assert!(fonts.font(FallbackFont::SimplifiedChinese, false).is_none());
        // An empty file is not a font.
        assert!(fonts.font(FallbackFont::Korean, false).is_none());
        drop(fonts);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_mapped_file_is_the_file_and_cannot_be_written() {
        let path = std::env::temp_dir().join(format!("swiftpeek-map-{}", std::process::id()));
        std::fs::copy(test_font("TestKorean.ttf"), &path).unwrap();
        let map = MappedFile::open(&path).unwrap();
        let expected = std::fs::read(test_font("TestKorean.ttf")).unwrap();
        assert_eq!(map.as_ref(), expected.as_slice());
        assert!(OpenOptions::new().write(true).open(&path).is_err());
        drop(map);
        assert!(OpenOptions::new().write(true).open(&path).is_ok());
        std::fs::remove_file(&path).unwrap();
        assert!(MappedFile::open(&path).is_none());
    }
}
