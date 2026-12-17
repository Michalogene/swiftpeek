//! Fonts shipped by the previewed project (`Font.custom(_:size:)`, Stage 14a).
//!
//! A [`FontTable`] holds the bytes of the project's `.ttf` / `.otf` / `.ttc` files (found by
//! the runtime's asset scan) and, for each face, the names `Font.custom` may use — the
//! PostScript name, the full name or the family name, like `UIFont(name:size:)` — its weight,
//! slant and vertical metrics. [`crate::TextSystem::set_project_fonts`] registers the files with
//! the shaper; a [`crate::FontSpec`] whose `face` is set is shaped in that family (with the
//! bundled faces as fallback for missing characters), without the Inter-to-SF calibration
//! and with the font's own `hhea` line metrics instead of SF Pro's.

use std::sync::Arc;

use read_fonts::tables::name::Name;
use read_fonts::types::NameId;
use read_fonts::{FileRef, FontRef, TableProvider};

/// Largest font file read (bytes).
pub const MAX_FONT_BYTES: usize = 32 * 1024 * 1024;

/// Most faces a project may register.
pub const MAX_FACES: usize = 512;

/// A face of a [`FontTable`], by position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FaceId(pub u16);

/// One face of a project font file.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectFace {
    /// Family name (typographic family, else family: the name the shaper groups faces by).
    pub family: String,
    /// PostScript name (`Avenir-Heavy`).
    pub postscript: String,
    /// Full name (`Avenir Heavy`).
    pub full: String,
    /// `OS/2` weight class, 1…1000.
    pub weight: f32,
    /// Italic or oblique.
    pub italic: bool,
    /// `hhea` ascender per em.
    pub ascent: f32,
    /// `hhea` descender per em (positive: below the baseline).
    pub descent: f32,
    /// `hhea` line gap per em.
    pub gap: f32,
    /// Index of the file in the table.
    pub file: usize,
    /// Index of the face in its file (font collections).
    pub index: u32,
}

impl ProjectFace {
    /// Height of one line per point of size (`UIFont.lineHeight` / size).
    #[must_use]
    pub fn line_height(&self) -> f32 {
        self.ascent + self.descent + self.gap
    }
}

/// The fonts of a project.
#[derive(Debug, Clone, Default)]
pub struct FontTable {
    files: Vec<(String, Arc<Vec<u8>>)>,
    faces: Vec<ProjectFace>,
}

impl FontTable {
    /// An empty table.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a font file (`label`: its path, for diagnostics); returns the number of faces
    /// read from it (0 if the bytes are not a font, which leaves the table unchanged).
    pub fn add(&mut self, label: impl Into<String>, data: Vec<u8>) -> usize {
        if data.len() > MAX_FONT_BYTES || self.faces.len() >= MAX_FACES {
            return 0;
        }
        let file = self.files.len();
        let faces = read_faces(&data, file);
        let room = MAX_FACES - self.faces.len();
        let n = faces.len().min(room);
        if n == 0 {
            return 0;
        }
        self.faces.extend(faces.into_iter().take(n));
        self.files.push((label.into(), Arc::new(data)));
        n
    }

    /// No faces.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.faces.is_empty()
    }

    /// The faces, in file order.
    #[must_use]
    pub fn faces(&self) -> &[ProjectFace] {
        &self.faces
    }

    /// The face `id`.
    #[must_use]
    pub fn face(&self, id: FaceId) -> Option<&ProjectFace> {
        self.faces.get(usize::from(id.0))
    }

    /// The files: label and bytes.
    #[must_use]
    pub fn files(&self) -> &[(String, Arc<Vec<u8>>)] {
        &self.files
    }

    /// The face `Font.custom(name, …)` selects: a PostScript name, a full name, or a family
    /// name (then its upright face closest to regular), exactly, then ignoring case, spaces,
    /// hyphens and underscores.
    #[must_use]
    pub fn find(&self, name: &str) -> Option<FaceId> {
        let exact = |a: &str| a == name;
        let loose_name = loose(name);
        let loose_eq = |a: &str| !loose_name.is_empty() && loose(a) == loose_name;
        for eq in [&exact as &dyn Fn(&str) -> bool, &loose_eq] {
            if let Some(i) = self
                .faces
                .iter()
                .position(|f| eq(&f.postscript) || eq(&f.full))
            {
                return face_id(i);
            }
            let best = self
                .faces
                .iter()
                .enumerate()
                .filter(|(_, f)| eq(&f.family))
                .min_by(|(_, a), (_, b)| {
                    let rank = |f: &ProjectFace| (u8::from(f.italic), (f.weight - 400.0).abs());
                    let (ia, wa) = rank(a);
                    let (ib, wb) = rank(b);
                    ia.cmp(&ib).then(wa.total_cmp(&wb))
                })
                .map(|(i, _)| i);
            if let Some(i) = best {
                return face_id(i);
            }
        }
        None
    }
}

fn face_id(i: usize) -> Option<FaceId> {
    u16::try_from(i).ok().map(FaceId)
}

/// `name` lowercased without spaces, hyphens and underscores.
fn loose(name: &str) -> String {
    name.chars()
        .filter(|c| !matches!(c, ' ' | '-' | '_'))
        .flat_map(char::to_lowercase)
        .collect()
}

/// The faces of a font file or collection (faces without a family name are skipped).
fn read_faces(data: &[u8], file: usize) -> Vec<ProjectFace> {
    let Ok(file_ref) = FileRef::new(data) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (index, font) in file_ref.fonts().enumerate().take(MAX_FACES) {
        let Ok(font) = font else { continue };
        let Ok(index) = u32::try_from(index) else {
            break;
        };
        if let Some(face) = read_face(&font, file, index) {
            out.push(face);
        }
    }
    out
}

fn read_face(font: &FontRef<'_>, file: usize, index: u32) -> Option<ProjectFace> {
    let names = font.name().ok()?;
    let family = english_or_first(&names, NameId::TYPOGRAPHIC_FAMILY_NAME)
        .or_else(|| english_or_first(&names, NameId::FAMILY_NAME))
        .filter(|f| !f.trim().is_empty())?;
    let postscript = english_or_first(&names, NameId::POSTSCRIPT_NAME).unwrap_or_default();
    let full = english_or_first(&names, NameId::FULL_NAME).unwrap_or_default();
    let (weight, italic_os2) = font.os2().map_or((400.0, false), |os2| {
        (
            f32::from(os2.us_weight_class()).clamp(1.0, 1000.0),
            os2.fs_selection().bits() & 0x0001 != 0 || os2.fs_selection().bits() & 0x0200 != 0,
        )
    });
    let (upem, italic_head) = font.head().map_or((1000.0, false), |head| {
        (
            f32::from(head.units_per_em()),
            head.mac_style().bits() & 0x0002 != 0,
        )
    });
    let upem = if upem >= 16.0 { upem } else { 1000.0 };
    let (ascent, descent, gap) = font.hhea().map_or((0.8, 0.2, 0.0), |hhea| {
        (
            f32::from(hhea.ascender().to_i16()) / upem,
            -f32::from(hhea.descender().to_i16()) / upem,
            f32::from(hhea.line_gap().to_i16()) / upem,
        )
    });
    let metric = |v: f32, default: f32| {
        if v.is_finite() && (0.0..=4.0).contains(&v) {
            v
        } else {
            default
        }
    };
    Some(ProjectFace {
        family,
        postscript,
        full,
        weight,
        italic: italic_os2 || italic_head,
        ascent: metric(ascent, 0.8),
        descent: metric(descent, 0.2),
        gap: metric(gap, 0.0),
        file,
        index,
    })
}

/// The English (US) record of a name, else the first one of a usable language.
fn english_or_first(names: &Name<'_>, id: NameId) -> Option<String> {
    let mut best: Option<(i32, String)> = None;
    for (i, record) in names
        .name_record()
        .iter()
        .enumerate()
        .filter(|(_, r)| r.name_id() == id)
    {
        let rank = match (i, record.language_id()) {
            (_, 0x0409) => 3,
            (_, 0) => 2,
            (0, _) => 1,
            _ => continue,
        };
        if best.as_ref().is_some_and(|(r, _)| *r >= rank) {
            continue;
        }
        let Ok(s) = record.string(names.string_data()) else {
            continue;
        };
        let s: String = s.chars().take(256).collect();
        best = Some((rank, s));
        if rank == 3 {
            break;
        }
    }
    best.map(|(_, s)| s)
}
