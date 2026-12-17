//! Single-page vector PDFs as asset catalogs hold them (exported by Sketch, Illustrator,
//! Figma, Affinity): the objects are found by scanning the file (no cross-reference table is
//! trusted), object streams are expanded, and the first page's content is interpreted —
//! paths, fills and strokes in gray, RGB and CMYK, transforms, the graphics state stack,
//! `ExtGState` opacities and form XObjects. Text, images, shadings and clipping are not
//! drawn (listed in the notes).

use std::collections::HashMap;

use swiftpeek_render::{Color, Paint};

use crate::geom::{Affine, PathBuilder};
use crate::{Item, MAX_ELEMENTS, VectorError, VectorImage};

/// Largest decoded stream.
const MAX_DECODED: usize = 64 * 1024 * 1024;
/// Most objects read.
const MAX_OBJECTS: usize = 100_000;
/// Deepest nesting of arrays / dictionaries.
const MAX_NESTING: usize = 64;
/// Deepest form XObject nesting.
const MAX_FORMS: usize = 12;
/// Most content operators interpreted.
const MAX_OPERATORS: usize = 2_000_000;

#[derive(Debug, Clone, PartialEq)]
enum Obj {
    Null,
    Bool(bool),
    Num(f64),
    Name(String),
    Str(Vec<u8>),
    Array(Vec<Obj>),
    Dict(Dict),
    Ref(u32),
    /// A stream: its dictionary and its raw (undecoded) bytes.
    Stream(Dict, std::rc::Rc<Vec<u8>>),
    /// An operator or unknown keyword (content streams).
    Op(String),
}

type Dict = Vec<(String, Obj)>;

fn get<'a>(d: &'a Dict, key: &str) -> Option<&'a Obj> {
    d.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

impl Obj {
    fn num(&self) -> Option<f64> {
        match self {
            Self::Num(n) => Some(*n),
            _ => None,
        }
    }

    fn name(&self) -> Option<&str> {
        match self {
            Self::Name(n) => Some(n),
            _ => None,
        }
    }
}

struct Lexer<'a> {
    s: &'a [u8],
    i: usize,
}

fn is_delim(c: u8) -> bool {
    matches!(
        c,
        b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%'
    )
}

fn is_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\r' | b'\n' | b'\x0c' | b'\0')
}

impl<'a> Lexer<'a> {
    fn new(s: &'a [u8]) -> Self {
        Self { s, i: 0 }
    }

    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }

    fn skip_space(&mut self) {
        while let Some(c) = self.peek() {
            if is_space(c) {
                self.i += 1;
            } else if c == b'%' {
                while self.peek().is_some_and(|c| c != b'\n' && c != b'\r') {
                    self.i += 1;
                }
            } else {
                break;
            }
        }
    }

    /// The next object or operator; `None` at the end.
    fn object(&mut self, depth: usize) -> Option<Obj> {
        self.skip_space();
        let c = self.peek()?;
        if depth > MAX_NESTING && matches!(c, b'[' | b'<') {
            self.i += 1;
            return Some(Obj::Null);
        }
        match c {
            b'/' => {
                self.i += 1;
                let start = self.i;
                while self.peek().is_some_and(|c| !is_space(c) && !is_delim(c)) {
                    self.i += 1;
                }
                let raw = self.s.get(start..self.i).unwrap_or(&[]);
                Some(Obj::Name(name_text(raw)))
            }
            b'(' => Some(Obj::Str(self.literal_string())),
            b'<' if self.s.get(self.i + 1) == Some(&b'<') => {
                self.i += 2;
                let mut d = Vec::new();
                loop {
                    self.skip_space();
                    match self.peek() {
                        None => break,
                        Some(b'>') => {
                            self.i += 2;
                            break;
                        }
                        _ => {}
                    }
                    let key = self.object(depth + 1)?;
                    let Obj::Name(k) = key else {
                        // Not a key: skip it.
                        continue;
                    };
                    if depth > MAX_NESTING {
                        return Some(Obj::Null);
                    }
                    let v = self.value(depth + 1).unwrap_or(Obj::Null);
                    if d.len() < 4096 {
                        d.push((k, v));
                    }
                }
                Some(Obj::Dict(d))
            }
            b'<' => {
                self.i += 1;
                let start = self.i;
                while self.peek().is_some_and(|c| c != b'>') {
                    self.i += 1;
                }
                let hex = self.s.get(start..self.i).unwrap_or(&[]);
                self.i += 1;
                Some(Obj::Str(hex_bytes(hex)))
            }
            b'[' => {
                self.i += 1;
                let mut a = Vec::new();
                loop {
                    self.skip_space();
                    match self.peek() {
                        None => break,
                        Some(b']') => {
                            self.i += 1;
                            break;
                        }
                        _ => {}
                    }
                    if depth > MAX_NESTING {
                        return Some(Obj::Null);
                    }
                    let before = self.i;
                    match self.value(depth + 1) {
                        Some(v) if a.len() < 1_000_000 => a.push(v),
                        Some(_) => {}
                        None => break,
                    }
                    if self.i == before {
                        self.i += 1;
                    }
                }
                Some(Obj::Array(a))
            }
            b')' | b'>' | b']' | b'{' | b'}' => {
                self.i += 1;
                Some(Obj::Op(String::from(char::from(c))))
            }
            _ => {
                let start = self.i;
                while self.peek().is_some_and(|c| !is_space(c) && !is_delim(c)) {
                    self.i += 1;
                }
                if self.i == start {
                    self.i += 1;
                }
                let word = self.s.get(start..self.i).unwrap_or(&[]);
                let text = String::from_utf8_lossy(word);
                Some(match text.as_ref() {
                    "true" => Obj::Bool(true),
                    "false" => Obj::Bool(false),
                    "null" => Obj::Null,
                    _ => match number(&text) {
                        Some(n) => Obj::Num(n),
                        None => Obj::Op(text.into_owned()),
                    },
                })
            }
        }
    }

    /// An object in a dictionary or array: numbers followed by `G R` are references.
    fn value(&mut self, depth: usize) -> Option<Obj> {
        let v = self.object(depth)?;
        if let Obj::Num(n) = v {
            let save = self.i;
            if let Some(Obj::Num(_)) = self.object(depth)
                && let Some(Obj::Op(r)) = self.object(depth)
                && r == "R"
                && n >= 0.0
                && n.fract() == 0.0
                && n < 1e9
            {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                return Some(Obj::Ref(n as u32));
            }
            self.i = save;
        }
        Some(v)
    }

    fn literal_string(&mut self) -> Vec<u8> {
        self.i += 1;
        let mut out = Vec::new();
        let mut depth = 1usize;
        while let Some(c) = self.peek() {
            self.i += 1;
            match c {
                b'\\' => {
                    let Some(e) = self.peek() else { break };
                    self.i += 1;
                    match e {
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'0'..=b'7' => {
                            let mut v = u32::from(e - b'0');
                            for _ in 0..2 {
                                match self.peek() {
                                    Some(d @ b'0'..=b'7') => {
                                        v = v * 8 + u32::from(d - b'0');
                                        self.i += 1;
                                    }
                                    _ => break,
                                }
                            }
                            out.push(u8::try_from(v & 0xFF).unwrap_or(0));
                        }
                        b'\r' | b'\n' => {}
                        other => out.push(other),
                    }
                }
                b'(' => {
                    depth += 1;
                    out.push(c);
                }
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                    out.push(c);
                }
                _ => out.push(c),
            }
            if out.len() > 1_000_000 {
                break;
            }
        }
        out
    }
}

fn name_text(raw: &[u8]) -> String {
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while let Some(&c) = raw.get(i) {
        if c == b'#'
            && let (Some(h), Some(l)) = (
                raw.get(i + 1).and_then(|b| char::from(*b).to_digit(16)),
                raw.get(i + 2).and_then(|b| char::from(*b).to_digit(16)),
            )
        {
            out.push(u8::try_from(h * 16 + l).unwrap_or(b'?'));
            i += 3;
            continue;
        }
        out.push(c);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_bytes(hex: &[u8]) -> Vec<u8> {
    let digits: Vec<u8> = hex
        .iter()
        .filter_map(|b| char::from(*b).to_digit(16))
        .filter_map(|d| u8::try_from(d).ok())
        .collect();
    digits
        .chunks(2)
        .map(|p| p.first().copied().unwrap_or(0) * 16 + p.get(1).copied().unwrap_or(0))
        .collect()
}

fn number(s: &str) -> Option<f64> {
    let b = s.as_bytes();
    if b.is_empty()
        || !b
            .iter()
            .all(|c| c.is_ascii_digit() || matches!(c, b'+' | b'-' | b'.'))
        || !b.iter().any(u8::is_ascii_digit)
    {
        return None;
    }
    // `--5`, `1.2.3` and the like: read the longest valid prefix.
    let mut end = b.len();
    while end > 0 {
        if let Ok(v) = s.get(..end).unwrap_or("").parse::<f64>() {
            return v.is_finite().then_some(v);
        }
        end -= 1;
    }
    None
}

/// The objects of a file, by number.
struct File {
    objects: HashMap<u32, Obj>,
    trailers: Vec<Dict>,
}

impl File {
    fn read(bytes: &[u8]) -> Self {
        let mut file = Self {
            objects: HashMap::new(),
            trailers: Vec::new(),
        };
        let mut lex = Lexer::new(bytes);
        // The two numbers before the current token.
        let mut nums: [Option<f64>; 2] = [None, None];
        let mut steps = 0usize;
        while lex.i < bytes.len() {
            steps += 1;
            if steps > 20_000_000 || file.objects.len() >= MAX_OBJECTS {
                break;
            }
            let before = lex.i;
            let Some(tok) = lex.object(0) else { break };
            if lex.i == before {
                lex.i += 1;
            }
            match tok {
                Obj::Num(n) => {
                    nums = [nums[1], Some(n)];
                    continue;
                }
                Obj::Op(op) if op == "obj" => {
                    let id = nums[0];
                    nums = [None, None];
                    let Some(id) = id.filter(|n| *n >= 0.0 && n.fract() == 0.0 && *n < 1e9) else {
                        continue;
                    };
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    let id = id as u32;
                    let value = lex.value(0).unwrap_or(Obj::Null);
                    let value = match value {
                        Obj::Dict(d) => file.maybe_stream(&mut lex, d),
                        v => v,
                    };
                    if let Obj::Stream(d, _) = &value
                        && get(d, "Type").and_then(Obj::name) == Some("XRef")
                    {
                        file.trailers.push(d.clone());
                    }
                    file.objects.insert(id, value);
                }
                Obj::Op(op) if op == "trailer" => {
                    if let Some(Obj::Dict(d)) = lex.value(0) {
                        file.trailers.push(d);
                    }
                }
                _ => {}
            }
            nums = [None, None];
        }
        file.expand_object_streams();
        file
    }

    /// A dictionary followed by `stream`: its data, from after the end of line to
    /// `endstream` (`/Length` when direct and consistent).
    fn maybe_stream(&self, lex: &mut Lexer<'_>, d: Dict) -> Obj {
        let save = lex.i;
        lex.skip_space();
        let rest = lex.s.get(lex.i..).unwrap_or(&[]);
        if !rest.starts_with(b"stream") {
            lex.i = save;
            return Obj::Dict(d);
        }
        lex.i += 6;
        if lex.peek() == Some(b'\r') {
            lex.i += 1;
        }
        if lex.peek() == Some(b'\n') {
            lex.i += 1;
        }
        let start = lex.i;
        let declared = get(&d, "Length")
            .and_then(Obj::num)
            .filter(|n| *n >= 0.0)
            .and_then(|n| {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let n = n as usize;
                let end = start.checked_add(n)?;
                let after = lex.s.get(end..)?;
                let trimmed = after
                    .iter()
                    .position(|c| !is_space(*c))
                    .and_then(|p| after.get(p..))?;
                trimmed.starts_with(b"endstream").then_some(end)
            });
        let end = declared.unwrap_or_else(|| {
            find(lex.s, start, b"endstream").map_or(lex.s.len(), |e| {
                // The end of line before `endstream` is not data.
                let mut e = e;
                if e > start && lex.s.get(e - 1) == Some(&b'\n') {
                    e -= 1;
                }
                if e > start && lex.s.get(e - 1) == Some(&b'\r') {
                    e -= 1;
                }
                e
            })
        });
        let data = lex.s.get(start..end).unwrap_or(&[]).to_vec();
        lex.i = find(lex.s, end, b"endstream").map_or(lex.s.len(), |e| e + 9);
        Obj::Stream(d, std::rc::Rc::new(data))
    }

    fn expand_object_streams(&mut self) {
        let streams: Vec<(Dict, std::rc::Rc<Vec<u8>>)> = self
            .objects
            .values()
            .filter_map(|o| match o {
                Obj::Stream(d, data) if get(d, "Type").and_then(Obj::name) == Some("ObjStm") => {
                    Some((d.clone(), std::rc::Rc::clone(data)))
                }
                _ => None,
            })
            .collect();
        for (d, raw) in streams {
            let data = decode(&d, &raw, self);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let n = get(&d, "N")
                .and_then(Obj::num)
                .unwrap_or(0.0)
                .clamp(0.0, 100_000.0) as usize;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let first = get(&d, "First")
                .and_then(Obj::num)
                .unwrap_or(0.0)
                .clamp(0.0, 1e9) as usize;
            let mut header = Lexer::new(data.get(..first.min(data.len())).unwrap_or(&[]));
            let mut entries = Vec::new();
            for _ in 0..n {
                let (Some(Obj::Num(id)), Some(Obj::Num(off))) =
                    (header.object(0), header.object(0))
                else {
                    break;
                };
                entries.push((id, off));
            }
            for (id, off) in entries {
                if self.objects.len() >= MAX_OBJECTS {
                    return;
                }
                if !((0.0..1e9).contains(&id) && (0.0..1e9).contains(&off)) {
                    continue;
                }
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let (id, off) = (id as u32, off as usize);
                let Some(body) = data.get(first.saturating_add(off)..) else {
                    continue;
                };
                let mut lex = Lexer::new(body);
                if let Some(v) = lex.value(0) {
                    self.objects.entry(id).or_insert(v);
                }
            }
        }
    }

    /// `o`, following references (a few levels).
    fn resolve<'a>(&'a self, mut o: &'a Obj) -> &'a Obj {
        for _ in 0..16 {
            match o {
                Obj::Ref(id) => match self.objects.get(id) {
                    Some(next) => o = next,
                    None => return &Obj::Null,
                },
                _ => return o,
            }
        }
        &Obj::Null
    }

    fn dict<'a>(&'a self, o: &'a Obj) -> Option<&'a Dict> {
        match self.resolve(o) {
            Obj::Dict(d) | Obj::Stream(d, _) => Some(d),
            _ => None,
        }
    }

    fn lookup<'a>(&'a self, d: &'a Dict, key: &str) -> Option<&'a Obj> {
        get(d, key).map(|o| self.resolve(o))
    }

    /// The first page: through the catalog's page tree, else the lowest-numbered page object.
    fn first_page(&self) -> Option<&Dict> {
        let catalog = self
            .trailers
            .iter()
            .rev()
            .find_map(|t| get(t, "Root").and_then(|r| self.dict(r)))
            .or_else(|| {
                let mut ids: Vec<&u32> = self.objects.keys().collect();
                ids.sort();
                ids.into_iter().find_map(|id| {
                    let d = self.dict(self.objects.get(id)?)?;
                    (get(d, "Type").and_then(Obj::name) == Some("Catalog")).then_some(d)
                })
            });
        let mut node = catalog
            .and_then(|c| self.lookup(c, "Pages"))
            .and_then(|p| match p {
                Obj::Dict(d) => Some(d),
                _ => None,
            });
        for _ in 0..32 {
            let Some(n) = node else { break };
            if get(n, "Type").and_then(Obj::name) == Some("Page") || get(n, "Kids").is_none() {
                return Some(n);
            }
            node = match self.lookup(n, "Kids") {
                Some(Obj::Array(kids)) => kids.first().and_then(|k| self.dict(k)),
                _ => None,
            };
        }
        let mut ids: Vec<&u32> = self.objects.keys().collect();
        ids.sort();
        ids.into_iter().find_map(|id| {
            let d = self.dict(self.objects.get(id)?)?;
            (get(d, "Type").and_then(Obj::name) == Some("Page")).then_some(d)
        })
    }

    /// An inheritable page attribute (`MediaBox`, `Resources`…).
    fn inherited<'a>(&'a self, page: &'a Dict, key: &str) -> Option<&'a Obj> {
        let mut d = page;
        for _ in 0..32 {
            if let Some(v) = self.lookup(d, key) {
                return Some(v);
            }
            d = self.dict(get(d, "Parent")?)?;
        }
        None
    }
}

fn find(bytes: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    if from >= bytes.len() {
        return None;
    }
    bytes
        .get(from..)?
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| p + from)
}

/// The decoded data of a stream (unsupported filters give no data).
fn decode(d: &Dict, raw: &[u8], file: &File) -> Vec<u8> {
    let filters: Vec<String> = match get(d, "Filter").map(|f| file.resolve(f)) {
        Some(Obj::Name(n)) => vec![n.clone()],
        Some(Obj::Array(a)) => a
            .iter()
            .filter_map(|f| file.resolve(f).name().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    };
    let mut data = raw.to_vec();
    for f in filters.iter().take(8) {
        data = match f.as_str() {
            "FlateDecode" | "Fl" => inflate(&data),
            "ASCIIHexDecode" | "AHx" => hex_bytes(data.split(|c| *c == b'>').next().unwrap_or(&[])),
            "ASCII85Decode" | "A85" => ascii85(&data),
            _ => return Vec::new(),
        };
    }
    data
}

/// A zlib stream, as far as it decodes (a damaged end keeps what came before it).
fn inflate(input: &[u8]) -> Vec<u8> {
    let mut d = fdeflate::Decompressor::new();
    d.ignore_adler32();
    let mut out = vec![0u8; 4096];
    let (mut ii, mut oi) = (0usize, 0usize);
    loop {
        if oi >= out.len() {
            if out.len() >= MAX_DECODED {
                break;
            }
            out.resize((out.len() * 2).min(MAX_DECODED), 0);
        }
        let Some(rest) = input.get(ii..) else { break };
        match d.read(rest, &mut out, oi, true) {
            Ok((consumed, produced)) => {
                ii += consumed;
                oi += produced;
                if d.is_done() || (consumed == 0 && produced == 0 && oi < out.len()) {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    out.truncate(oi);
    out
}

fn ascii85(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut group = [0u32; 5];
    let mut n = 0usize;
    let body = data.strip_prefix(b"<~").unwrap_or(data);
    for &c in body {
        match c {
            b'~' => break,
            b'z' if n == 0 => out.extend_from_slice(&[0, 0, 0, 0]),
            b'!'..=b'u' => {
                if let Some(slot) = group.get_mut(n) {
                    *slot = u32::from(c - b'!');
                }
                n += 1;
                if n == 5 {
                    let v = group.iter().fold(0u64, |a, d| a * 85 + u64::from(*d));
                    let v = u32::try_from(v & 0xFFFF_FFFF).unwrap_or(0);
                    out.extend_from_slice(&v.to_be_bytes());
                    n = 0;
                }
            }
            _ => {}
        }
    }
    if n > 1 {
        for slot in group.iter_mut().skip(n) {
            *slot = 84;
        }
        let v = group.iter().fold(0u64, |a, d| a * 85 + u64::from(*d));
        let v = u32::try_from(v & 0xFFFF_FFFF).unwrap_or(0);
        out.extend_from_slice(v.to_be_bytes().get(..n - 1).unwrap_or(&[]));
    }
    out
}

pub(crate) fn parse(bytes: &[u8]) -> Result<VectorImage, VectorError> {
    if find(bytes, 0, b"%PDF").is_none_or(|p| p > 1024) {
        return Err(VectorError::NotRecognized);
    }
    let file = File::read(bytes);
    let page = file.first_page().ok_or(VectorError::NotRecognized)?;
    let rect = |key: &str| -> Option<[f64; 4]> {
        match file.inherited(page, key)? {
            Obj::Array(a) => {
                let v: Vec<f64> = a.iter().filter_map(|o| file.resolve(o).num()).collect();
                match v.as_slice() {
                    [x0, y0, x1, y1, ..] => {
                        Some([x0.min(*x1), y0.min(*y1), x0.max(*x1), y0.max(*y1)])
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    };
    let media = rect("MediaBox").ok_or(VectorError::NoSize)?;
    let [x0, y0, x1, y1] = rect("CropBox").map_or(media, |c| {
        [
            c[0].max(media[0]),
            c[1].max(media[1]),
            c[2].min(media[2]),
            c[3].min(media[3]),
        ]
    });
    let (w, h) = (x1 - x0, y1 - y0);
    if !(w > 0.0 && h > 0.0) {
        return Err(VectorError::NoSize);
    }
    let mut image = VectorImage {
        #[allow(clippy::cast_possible_truncation)]
        width: w as f32,
        #[allow(clippy::cast_possible_truncation)]
        height: h as f32,
        ..VectorImage::default()
    };
    let rotate = file
        .inherited(page, "Rotate")
        .and_then(Obj::num)
        .unwrap_or(0.0);
    if rotate.rem_euclid(360.0) != 0.0 {
        image.note("rotated pages");
    }
    // PDF space (y up, from the box's corner) to image space (y down, from the top left).
    let base = Affine([1.0, 0.0, 0.0, -1.0, -x0, y1]);
    let mut content = Vec::new();
    match file.lookup(page, "Contents") {
        Some(Obj::Stream(d, raw)) => content = decode(d, raw, &file),
        Some(Obj::Array(parts)) => {
            for p in parts {
                if let Obj::Stream(d, raw) = file.resolve(p) {
                    content.extend_from_slice(&decode(d, raw, &file));
                    content.push(b'\n');
                }
            }
        }
        _ => {}
    }
    let resources = file.inherited(page, "Resources").and_then(|r| match r {
        Obj::Dict(d) => Some(d.clone()),
        _ => None,
    });
    let mut painter = Painter {
        file: &file,
        image,
        operators: 0,
    };
    painter.run(&content, resources.as_ref(), Gs::new(base), 0);
    Ok(painter.image)
}

/// The graphics state.
#[derive(Debug, Clone)]
struct Gs {
    ctm: Affine,
    fill: Color,
    stroke: Color,
    fill_alpha: f32,
    stroke_alpha: f32,
    line_width: f64,
    /// Components of the fill / stroke color space (1, 3 or 4; 0: a pattern / unknown).
    fill_space: usize,
    stroke_space: usize,
}

impl Gs {
    fn new(ctm: Affine) -> Self {
        Self {
            ctm,
            fill: Color::BLACK,
            stroke: Color::BLACK,
            fill_alpha: 1.0,
            stroke_alpha: 1.0,
            line_width: 1.0,
            fill_space: 1,
            stroke_space: 1,
        }
    }
}

struct Painter<'a> {
    file: &'a File,
    image: VectorImage,
    operators: usize,
}

fn color_of(c: &[f64]) -> Option<Color> {
    #[allow(clippy::cast_possible_truncation)]
    let u = |v: f64| (v as f32).clamp(0.0, 1.0);
    match c {
        [g] => Some(Color::rgba(u(*g), u(*g), u(*g), 1.0)),
        [r, g, b] => Some(Color::rgba(u(*r), u(*g), u(*b), 1.0)),
        [c, m, y, k] => {
            // Naive CMYK (no color management).
            let k = u(*k);
            Some(Color::rgba(
                (1.0 - u(*c)) * (1.0 - k),
                (1.0 - u(*m)) * (1.0 - k),
                (1.0 - u(*y)) * (1.0 - k),
                1.0,
            ))
        }
        _ => None,
    }
}

impl Painter<'_> {
    /// The components of a named color space of the resources.
    fn space_size(&self, name: &str, resources: Option<&Dict>) -> usize {
        match name {
            "DeviceGray" | "G" | "CalGray" => return 1,
            "DeviceRGB" | "RGB" | "CalRGB" => return 3,
            "DeviceCMYK" | "CMYK" => return 4,
            "Pattern" => return 0,
            _ => {}
        }
        let space = resources
            .and_then(|r| self.file.lookup(r, "ColorSpace"))
            .and_then(|cs| match cs {
                Obj::Dict(d) => self.file.lookup(d, name),
                _ => None,
            });
        match space {
            Some(Obj::Array(a)) => {
                let kind = a
                    .first()
                    .and_then(|k| self.file.resolve(k).name())
                    .unwrap_or("");
                match kind {
                    "ICCBased" => a
                        .get(1)
                        .and_then(|s| self.file.dict(s))
                        .and_then(|d| self.file.lookup(d, "N"))
                        .and_then(Obj::num)
                        .map_or(3, |n| {
                            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                            let n = n.clamp(0.0, 4.0) as usize;
                            n
                        }),
                    "CalRGB" | "Lab" => 3,
                    "CalGray" => 1,
                    "Pattern" => 0,
                    // Separation / DeviceN / Indexed: one tint component, drawn gray.
                    _ => 1,
                }
            }
            Some(Obj::Name(n)) => match n.as_str() {
                "DeviceGray" | "CalGray" => 1,
                "DeviceCMYK" => 4,
                "Pattern" => 0,
                _ => 3,
            },
            _ => 3,
        }
    }

    fn run(&mut self, content: &[u8], resources: Option<&Dict>, mut gs: Gs, forms: usize) {
        let mut lex = Lexer::new(content);
        let mut operands: Vec<Obj> = Vec::new();
        let mut stack: Vec<Gs> = Vec::new();
        let mut path = PathBuilder::new(gs.ctm, MAX_ELEMENTS);
        // `cm` inside a path is not allowed; paths are built in the CTM of their `m`.
        while lex.i < content.len() {
            self.operators += 1;
            if self.operators > MAX_OPERATORS || self.image.element_count() >= MAX_ELEMENTS {
                return;
            }
            let before = lex.i;
            let Some(tok) = lex.object(0) else { break };
            if lex.i == before {
                lex.i += 1;
            }
            let Obj::Op(op) = tok else {
                if operands.len() < 64 {
                    operands.push(tok);
                }
                continue;
            };
            let n: Vec<f64> = operands.iter().filter_map(Obj::num).collect();
            let a = |i: usize| n.get(i).copied().unwrap_or(0.0);
            match op.as_str() {
                "q" => {
                    if stack.len() < 64 {
                        stack.push(gs.clone());
                    }
                }
                "Q" => {
                    if let Some(g) = stack.pop() {
                        gs = g;
                    }
                }
                "cm" if n.len() >= 6 => {
                    let m = Affine([a(0), a(1), a(2), a(3), a(4), a(5)]);
                    let ctm = m.then(gs.ctm);
                    if ctm.is_finite() {
                        gs.ctm = ctm;
                    }
                }
                "w" => gs.line_width = a(0).max(0.0),
                "m" => {
                    if path.els.is_empty() {
                        path = PathBuilder::new(gs.ctm, MAX_ELEMENTS);
                    }
                    path.move_to(a(0), a(1));
                }
                "l" => path.line_to(a(0), a(1)),
                "c" => path.curve_to(a(0), a(1), a(2), a(3), a(4), a(5)),
                "v" => {
                    let (x0, y0) = path.current;
                    path.curve_to(x0, y0, a(0), a(1), a(2), a(3));
                }
                "y" => path.curve_to(a(0), a(1), a(2), a(3), a(2), a(3)),
                "h" => path.close(),
                "re" => {
                    if path.els.is_empty() {
                        path = PathBuilder::new(gs.ctm, MAX_ELEMENTS);
                    }
                    let (x, y, w, h) = (a(0), a(1), a(2), a(3));
                    path.move_to(x, y);
                    path.line_to(x + w, y);
                    path.line_to(x + w, y + h);
                    path.line_to(x, y + h);
                    path.close();
                }
                "f" | "F" | "f*" | "B" | "B*" | "b" | "b*" | "S" | "s" => {
                    if matches!(op.as_str(), "b" | "b*" | "s") {
                        path.close();
                    }
                    let fill = matches!(op.as_str(), "f" | "F" | "f*" | "B" | "B*" | "b" | "b*");
                    let stroke = matches!(op.as_str(), "B" | "B*" | "b" | "b*" | "S" | "s");
                    let even_odd = op.ends_with('*');
                    let els = std::mem::take(&mut path.els);
                    if !els.is_empty() {
                        if fill && gs.fill_space != 0 {
                            self.image.items.push(Item::Fill {
                                path: els.clone(),
                                paint: Paint::Solid(gs.fill.with_opacity(gs.fill_alpha)),
                                even_odd,
                            });
                        } else if fill {
                            self.image.note("patterns and shadings");
                        }
                        #[allow(clippy::cast_possible_truncation)]
                        let width = (gs.line_width.max(0.0) * gs.ctm.scale_factor()) as f32;
                        // A zero width is the thinnest line the device can draw.
                        let width = if width > 0.0 { width } else { 0.33 };
                        if stroke && width.is_finite() && gs.stroke_space != 0 {
                            self.image.items.push(Item::Stroke {
                                path: els,
                                paint: Paint::Solid(gs.stroke.with_opacity(gs.stroke_alpha)),
                                width,
                            });
                        }
                    }
                    path = PathBuilder::new(gs.ctm, MAX_ELEMENTS);
                }
                "n" => path = PathBuilder::new(gs.ctm, MAX_ELEMENTS),
                "W" | "W*" => {}
                "g" | "rg" | "k" => {
                    gs.fill_space = n.len();
                    if let Some(c) = color_of(&n) {
                        gs.fill = c;
                    }
                }
                "G" | "RG" | "K" => {
                    gs.stroke_space = n.len();
                    if let Some(c) = color_of(&n) {
                        gs.stroke = c;
                    }
                }
                "cs" => {
                    let name = operands.first().and_then(Obj::name).unwrap_or("");
                    gs.fill_space = self.space_size(name, resources);
                    gs.fill = Color::BLACK;
                }
                "CS" => {
                    let name = operands.first().and_then(Obj::name).unwrap_or("");
                    gs.stroke_space = self.space_size(name, resources);
                    gs.stroke = Color::BLACK;
                }
                "sc" | "scn" => {
                    if operands.iter().any(|o| matches!(o, Obj::Name(_))) {
                        gs.fill_space = 0;
                    } else if let Some(c) = color_of(&n) {
                        gs.fill = c;
                    }
                }
                "SC" | "SCN" => {
                    if operands.iter().any(|o| matches!(o, Obj::Name(_))) {
                        gs.stroke_space = 0;
                    } else if let Some(c) = color_of(&n) {
                        gs.stroke = c;
                    }
                }
                "gs" => {
                    if let Some(name) = operands.first().and_then(Obj::name)
                        && let Some(d) = resources
                            .and_then(|r| self.file.lookup(r, "ExtGState"))
                            .and_then(|e| match e {
                                Obj::Dict(d) => self.file.lookup(d, name),
                                _ => None,
                            })
                            .and_then(|o| self.file.dict(o))
                    {
                        #[allow(clippy::cast_possible_truncation)]
                        let alpha = |k: &str| {
                            self.file
                                .lookup(d, k)
                                .and_then(Obj::num)
                                .map(|v| (v as f32).clamp(0.0, 1.0))
                        };
                        if let Some(ca) = alpha("ca") {
                            gs.fill_alpha = ca;
                        }
                        if let Some(ca) = alpha("CA") {
                            gs.stroke_alpha = ca;
                        }
                        if let Some(lw) = self.file.lookup(d, "LW").and_then(Obj::num) {
                            gs.line_width = lw.max(0.0);
                        }
                        if self
                            .file
                            .lookup(d, "SMask")
                            .is_some_and(|m| !matches!(m, Obj::Name(n) if n == "None"))
                        {
                            self.image.note("masks");
                        }
                    }
                }
                "Do" => {
                    let name = operands
                        .first()
                        .and_then(Obj::name)
                        .unwrap_or("")
                        .to_owned();
                    self.x_object(&name, resources, &gs, forms);
                }
                "BT" => {
                    self.image.note("text");
                    // Skip to `ET`.
                    lex.i = find(content, lex.i, b"ET").map_or(content.len(), |e| e + 2);
                }
                "BI" => {
                    self.image.note("embedded images");
                    lex.i = find(content, lex.i, b"EI").map_or(content.len(), |e| e + 2);
                }
                "sh" => self.image.note("patterns and shadings"),
                "d" => {
                    if matches!(operands.first(), Some(Obj::Array(a)) if !a.is_empty()) {
                        self.image.note("dashed strokes");
                    }
                }
                _ => {}
            }
            operands.clear();
        }
    }

    fn x_object(&mut self, name: &str, resources: Option<&Dict>, gs: &Gs, forms: usize) {
        let Some(obj) = resources
            .and_then(|r| self.file.lookup(r, "XObject"))
            .and_then(|x| match x {
                Obj::Dict(d) => self.file.lookup(d, name),
                _ => None,
            })
        else {
            return;
        };
        let Obj::Stream(d, raw) = obj else { return };
        match get(d, "Subtype").and_then(Obj::name) {
            Some("Form") if forms < MAX_FORMS => {
                let matrix = match self.file.lookup(d, "Matrix") {
                    Some(Obj::Array(m)) => {
                        let v: Vec<f64> = m
                            .iter()
                            .filter_map(|o| self.file.resolve(o).num())
                            .collect();
                        match v.as_slice() {
                            [a, b, c, dd, e, f, ..] => Affine([*a, *b, *c, *dd, *e, *f]),
                            _ => Affine::IDENTITY,
                        }
                    }
                    _ => Affine::IDENTITY,
                };
                let ctm = matrix.then(gs.ctm);
                if !ctm.is_finite() {
                    return;
                }
                let own = self.file.lookup(d, "Resources").and_then(|r| match r {
                    Obj::Dict(d) => Some(d.clone()),
                    _ => None,
                });
                let data = decode(d, raw, self.file);
                let group = get(d, "Group").is_some();
                let mut inner = gs.clone();
                inner.ctm = ctm;
                // A transparency group's opacity applies to the group as a whole.
                let alpha = gs.fill_alpha;
                let pushed = group && alpha < 1.0;
                if pushed {
                    inner.fill_alpha = 1.0;
                    inner.stroke_alpha = 1.0;
                    self.image.items.push(Item::PushOpacity(alpha));
                }
                self.run(&data, own.as_ref().or(resources), inner, forms + 1);
                if pushed {
                    self.image.items.push(Item::Pop);
                }
            }
            Some("Image") => self.image.note("embedded images"),
            _ => {}
        }
    }
}
