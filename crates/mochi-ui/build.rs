use std::env;
use std::f64::consts::{FRAC_PI_2, TAU};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy)]
enum Cmd {
    MoveTo(f64, f64),
    LineTo(f64, f64),
    CubicTo(f64, f64, f64, f64, f64, f64),
    Close,
    EndOpen,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?);
    let assets = manifest.join("assets");
    let ico = assets.join("mochi.ico").canonicalize()?;
    println!("cargo:rerun-if-changed={}", ico.display());

    let icons_dir = assets.join("icons");
    let lucide_dir = icons_dir.join("lucide");
    let simple_dir = icons_dir.join("simple");
    println!("cargo:rerun-if-changed={}", icons_dir.display());
    println!("cargo:rerun-if-changed={}", lucide_dir.display());
    println!("cargo:rerun-if-changed={}", simple_dir.display());

    let mut icons: Vec<(String, bool, Vec<Cmd>)> = Vec::new();
    collect_icons(&lucide_dir, "lucide", false, &mut icons)?;
    collect_icons(&simple_dir, "simple", true, &mut icons)?;
    icons.sort_by(|a, b| a.0.cmp(&b.0));

    // Pack all icon commands into one flat fixed-point bytecode buffer (8.8 signed fixed point:
    // scale = 256 -> range [-128.0, 127.996], precision ~0.004 viewBox units).
    // Cuts SVG .rdata from ~50 KB to ~12 KB with zero per-icon relocations.
    let mut bytecode: Vec<u8> = Vec::with_capacity(16 * 1024);
    let mut entries: Vec<(String, bool, u32, u32)> = Vec::with_capacity(icons.len());
    let push_coord = |buf: &mut Vec<u8>, v: f64, name: &str| {
        let q = (v * 256.0).round();
        assert!(
            (-32768.0..=32767.0).contains(&q),
            "SVG coordinate {v} out of i16 Q8.8 range in {name}"
        );
        buf.extend_from_slice(&(q as i16).to_le_bytes());
    };
    for (name, filled, cmds) in &icons {
        let start = bytecode.len() as u32;
        for cmd in cmds {
            match *cmd {
                Cmd::Close => bytecode.push(0),
                Cmd::EndOpen => bytecode.push(1),
                Cmd::MoveTo(x, y) => {
                    bytecode.push(2);
                    push_coord(&mut bytecode, x, name);
                    push_coord(&mut bytecode, y, name);
                }
                Cmd::LineTo(x, y) => {
                    bytecode.push(3);
                    push_coord(&mut bytecode, x, name);
                    push_coord(&mut bytecode, y, name);
                }
                Cmd::CubicTo(x1, y1, x2, y2, x, y) => {
                    bytecode.push(4);
                    push_coord(&mut bytecode, x1, name);
                    push_coord(&mut bytecode, y1, name);
                    push_coord(&mut bytecode, x2, name);
                    push_coord(&mut bytecode, y2, name);
                    push_coord(&mut bytecode, x, name);
                    push_coord(&mut bytecode, y, name);
                }
            }
        }
        let len = (bytecode.len() as u32) - start;
        entries.push((name.clone(), *filled, start, len));
    }

    let mut code = String::with_capacity(48 * 1024);
    let _ = writeln!(
        code,
        "#[cfg(test)]\npub static MOCHI_ICO: &[u8] = include_bytes!({:?});",
        ico.to_string_lossy()
    );
    code.push_str(
        r#"
#[derive(Debug, Clone, Copy)]
pub enum SvgCmd {
    MoveTo(f32, f32),
    LineTo(f32, f32),
    CubicTo(f32, f32, f32, f32, f32, f32),
    Close,
    EndOpen,
}

#[derive(Debug, Clone, Copy)]
pub struct SvgIconDef {
    pub name: &'static str,
    pub filled: bool,
    start: u32,
    len: u32,
}

pub struct SvgCmdIter {
    bytes: &'static [u8],
    pos: usize,
}

impl SvgIconDef {
    pub fn cmds(&self) -> SvgCmdIter {
        let s = self.start as usize;
        let e = s + (self.len as usize);
        SvgCmdIter {
            bytes: &SVG_BYTECODE[s..e],
            pos: 0,
        }
    }
}

impl SvgCmdIter {
    fn next_coord(&mut self) -> Option<f32> {
        let b0 = *self.bytes.get(self.pos)?;
        let b1 = *self.bytes.get(self.pos + 1)?;
        self.pos += 2;
        Some(f32::from(i16::from_le_bytes([b0, b1])) / 256.0)
    }
}

impl Iterator for SvgCmdIter {
    type Item = SvgCmd;

    fn next(&mut self) -> Option<Self::Item> {
        let op = *self.bytes.get(self.pos)?;
        self.pos += 1;
        match op {
            0 => Some(SvgCmd::Close),
            1 => Some(SvgCmd::EndOpen),
            2 => Some(SvgCmd::MoveTo(self.next_coord()?, self.next_coord()?)),
            3 => Some(SvgCmd::LineTo(self.next_coord()?, self.next_coord()?)),
            4 => Some(SvgCmd::CubicTo(
                self.next_coord()?,
                self.next_coord()?,
                self.next_coord()?,
                self.next_coord()?,
                self.next_coord()?,
                self.next_coord()?,
            )),
            _ => None,
        }
    }
}
"#,
    );

    code.push_str("static SVG_BYTECODE: &[u8] = &[\n");
    for chunk in bytecode.chunks(24) {
        code.push_str("    ");
        for b in chunk {
            let _ = write!(code, "{b},");
        }
        code.push('\n');
    }
    code.push_str("];\n\n");

    code.push_str("pub static SVG_ICONS: &[SvgIconDef] = &[\n");
    for (name, filled, start, len) in &entries {
        let _ = writeln!(
            code,
            "    SvgIconDef {{ name: {name:?}, filled: {filled}, start: {start}, len: {len} }},"
        );
    }
    code.push_str("];\n\n");
    code.push_str(
        r#"pub fn find_svg_icon(name: &str) -> Option<&'static SvgIconDef> {
    SVG_ICONS
        .binary_search_by_key(&name, |def| def.name)
        .ok()
        .map(|idx| &SVG_ICONS[idx])
}
"#,
    );

    let out_dir = PathBuf::from(env::var("OUT_DIR")?);
    fs::write(out_dir.join("assets_gen.rs"), code)?;
    Ok(())
}

fn collect_icons(
    dir: &Path,
    prefix: &str,
    filled: bool,
    out: &mut Vec<(String, bool, Vec<Cmd>)>,
) -> Result<(), Box<dyn std::error::Error>> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Ok(());
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("svg"))
        .collect();
    paths.sort();
    for path in paths {
        println!("cargo:rerun-if-changed={}", path.display());
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| format!("invalid svg filename: {}", path.display()))?;
        let svg = fs::read_to_string(&path)?;
        let cmds = parse_svg(&svg, stem);
        assert!(
            !cmds.is_empty(),
            "parsed zero commands from {}",
            path.display()
        );
        out.push((format!("{prefix}:{stem}"), filled, cmds));
    }
    Ok(())
}

fn parse_svg(svg: &str, name: &str) -> Vec<Cmd> {
    let mut out = Vec::new();
    let mut rest = svg;
    while let Some(lt) = rest.find('<') {
        rest = &rest[lt + 1..];
        if rest.starts_with("!--") {
            if let Some(end) = rest.find("-->") {
                rest = &rest[end + 3..];
                continue;
            }
            break;
        }
        let Some(gt) = rest.find('>') else {
            break;
        };
        let tag_body = &rest[..gt];
        rest = &rest[gt + 1..];
        let trimmed = tag_body.trim();
        if trimmed.starts_with('/') || trimmed.starts_with('?') || trimmed.starts_with('!') {
            continue;
        }
        let tag_name = trimmed
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("");
        match tag_name {
            "path" => {
                if let Some(d) = attr(trimmed, "d") {
                    parse_path_d(&d, &mut out, name);
                }
            }
            "circle" => {
                let cx = attr_f64(trimmed, "cx").unwrap_or(0.0);
                let cy = attr_f64(trimmed, "cy").unwrap_or(0.0);
                let r = attr_f64(trimmed, "r").unwrap_or(0.0);
                if r > 0.0 {
                    push_ellipse(cx, cy, r, r, &mut out);
                }
            }
            "ellipse" => {
                let cx = attr_f64(trimmed, "cx").unwrap_or(0.0);
                let cy = attr_f64(trimmed, "cy").unwrap_or(0.0);
                let rx = attr_f64(trimmed, "rx").unwrap_or(0.0);
                let ry = attr_f64(trimmed, "ry").unwrap_or(0.0);
                if rx > 0.0 && ry > 0.0 {
                    push_ellipse(cx, cy, rx, ry, &mut out);
                }
            }
            "rect" => {
                let x = attr_f64(trimmed, "x").unwrap_or(0.0);
                let y = attr_f64(trimmed, "y").unwrap_or(0.0);
                let w = attr_f64(trimmed, "width").unwrap_or(0.0);
                let h = attr_f64(trimmed, "height").unwrap_or(0.0);
                let rx_opt = attr_f64(trimmed, "rx");
                let ry_opt = attr_f64(trimmed, "ry");
                let (rx, ry) = match (rx_opt, ry_opt) {
                    (Some(rx), Some(ry)) => (rx, ry),
                    (Some(rx), None) => (rx, rx),
                    (None, Some(ry)) => (ry, ry),
                    (None, None) => (0.0, 0.0),
                };
                if w > 0.0 && h > 0.0 {
                    push_rect(x, y, w, h, rx, ry, &mut out);
                }
            }
            "line" => {
                let x1 = attr_f64(trimmed, "x1").unwrap_or(0.0);
                let y1 = attr_f64(trimmed, "y1").unwrap_or(0.0);
                let x2 = attr_f64(trimmed, "x2").unwrap_or(0.0);
                let y2 = attr_f64(trimmed, "y2").unwrap_or(0.0);
                out.push(Cmd::MoveTo(x1, y1));
                out.push(Cmd::LineTo(x2, y2));
                out.push(Cmd::EndOpen);
            }
            "polyline" | "polygon" => {
                if let Some(pts_str) = attr(trimmed, "points") {
                    let pts = parse_number_list(&pts_str);
                    if pts.len() >= 4 {
                        out.push(Cmd::MoveTo(pts[0], pts[1]));
                        for pair in pts[2..].as_chunks::<2>().0 {
                            out.push(Cmd::LineTo(pair[0], pair[1]));
                        }
                        if tag_name == "polygon" {
                            out.push(Cmd::Close);
                        } else {
                            out.push(Cmd::EndOpen);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn attr(tag: &str, key: &str) -> Option<String> {
    let bytes = tag.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b'/') {
            i += 1;
        }
        let name_start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'/'
        {
            i += 1;
        }
        let attr_name = &tag[name_start..i];
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let quote = bytes[i];
                i += 1;
                let val_start = i;
                while i < bytes.len() && bytes[i] != quote {
                    i += 1;
                }
                let val = &tag[val_start..i];
                if i < bytes.len() {
                    i += 1;
                }
                if attr_name == key {
                    return Some(val.to_string());
                }
            }
        }
    }
    None
}

fn attr_f64(tag: &str, key: &str) -> Option<f64> {
    attr(tag, key).and_then(|v| v.trim().parse::<f64>().ok())
}

fn parse_number_list(s: &str) -> Vec<f64> {
    let mut p = PathScanner::new(s);
    let mut nums = Vec::new();
    while let Some(n) = p.next_number() {
        nums.push(n);
    }
    nums
}

fn push_ellipse(cx: f64, cy: f64, rx: f64, ry: f64, out: &mut Vec<Cmd>) {
    const K: f64 = 0.552_284_749_830_793_6;
    let kx = rx * K;
    let ky = ry * K;
    out.push(Cmd::MoveTo(cx + rx, cy));
    out.push(Cmd::CubicTo(
        cx + rx,
        cy + ky,
        cx + kx,
        cy + ry,
        cx,
        cy + ry,
    ));
    out.push(Cmd::CubicTo(
        cx - kx,
        cy + ry,
        cx - rx,
        cy + ky,
        cx - rx,
        cy,
    ));
    out.push(Cmd::CubicTo(
        cx - rx,
        cy - ky,
        cx - kx,
        cy - ry,
        cx,
        cy - ry,
    ));
    out.push(Cmd::CubicTo(
        cx + kx,
        cy - ry,
        cx + rx,
        cy - ky,
        cx + rx,
        cy,
    ));
    out.push(Cmd::Close);
}

fn push_rect(x: f64, y: f64, w: f64, h: f64, rx: f64, ry: f64, out: &mut Vec<Cmd>) {
    let rx = rx.clamp(0.0, w * 0.5);
    let ry = ry.clamp(0.0, h * 0.5);
    if rx <= 1e-6 || ry <= 1e-6 {
        out.push(Cmd::MoveTo(x, y));
        out.push(Cmd::LineTo(x + w, y));
        out.push(Cmd::LineTo(x + w, y + h));
        out.push(Cmd::LineTo(x, y + h));
        out.push(Cmd::Close);
        return;
    }
    const K: f64 = 0.552_284_749_830_793_6;
    let kx = rx * K;
    let ky = ry * K;
    out.push(Cmd::MoveTo(x + rx, y));
    out.push(Cmd::LineTo(x + w - rx, y));
    out.push(Cmd::CubicTo(
        x + w - rx + kx,
        y,
        x + w,
        y + ry - ky,
        x + w,
        y + ry,
    ));
    out.push(Cmd::LineTo(x + w, y + h - ry));
    out.push(Cmd::CubicTo(
        x + w,
        y + h - ry + ky,
        x + w - rx + kx,
        y + h,
        x + w - rx,
        y + h,
    ));
    out.push(Cmd::LineTo(x + rx, y + h));
    out.push(Cmd::CubicTo(
        x + rx - kx,
        y + h,
        x,
        y + h - ry + ky,
        x,
        y + h - ry,
    ));
    out.push(Cmd::LineTo(x, y + ry));
    out.push(Cmd::CubicTo(x, y + ry - ky, x + rx - kx, y, x + rx, y));
    out.push(Cmd::Close);
}

struct PathScanner<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> PathScanner<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            b: s.as_bytes(),
            i: 0,
        }
    }

    fn skip_sep(&mut self) {
        while self.i < self.b.len()
            && (self.b[self.i].is_ascii_whitespace() || self.b[self.i] == b',')
        {
            self.i += 1;
        }
    }

    fn peek_cmd(&mut self) -> Option<char> {
        self.skip_sep();
        if self.i < self.b.len() && self.b[self.i].is_ascii_alphabetic() {
            Some(self.b[self.i] as char)
        } else {
            None
        }
    }

    fn has_number(&mut self) -> bool {
        self.skip_sep();
        if self.i >= self.b.len() {
            return false;
        }
        let c = self.b[self.i];
        c.is_ascii_digit() || c == b'+' || c == b'-' || c == b'.'
    }

    fn next_flag(&mut self) -> Option<bool> {
        self.skip_sep();
        if self.i >= self.b.len() {
            return None;
        }
        match self.b[self.i] {
            b'0' => {
                self.i += 1;
                Some(false)
            }
            b'1' => {
                self.i += 1;
                Some(true)
            }
            _ => None,
        }
    }

    fn next_number(&mut self) -> Option<f64> {
        self.skip_sep();
        if self.i >= self.b.len() {
            return None;
        }
        let start = self.i;
        if self.b[self.i] == b'+' || self.b[self.i] == b'-' {
            self.i += 1;
        }
        let mut has_digits = false;
        while self.i < self.b.len() && self.b[self.i].is_ascii_digit() {
            self.i += 1;
            has_digits = true;
        }
        if self.i < self.b.len() && self.b[self.i] == b'.' {
            self.i += 1;
            while self.i < self.b.len() && self.b[self.i].is_ascii_digit() {
                self.i += 1;
                has_digits = true;
            }
        }
        if !has_digits {
            self.i = start;
            return None;
        }
        if self.i < self.b.len() && (self.b[self.i] == b'e' || self.b[self.i] == b'E') {
            let exp_pos = self.i;
            self.i += 1;
            if self.i < self.b.len() && (self.b[self.i] == b'+' || self.b[self.i] == b'-') {
                self.i += 1;
            }
            let mut exp_digits = false;
            while self.i < self.b.len() && self.b[self.i].is_ascii_digit() {
                self.i += 1;
                exp_digits = true;
            }
            if !exp_digits {
                self.i = exp_pos;
            }
        }
        let s = std::str::from_utf8(&self.b[start..self.i]).ok()?;
        s.parse::<f64>().ok()
    }
}

fn parse_path_d(d: &str, out: &mut Vec<Cmd>, name: &str) {
    let mut sc = PathScanner::new(d);
    let mut cur = (0.0_f64, 0.0_f64);
    let mut start = (0.0_f64, 0.0_f64);
    let mut last_cubic_ctrl: Option<(f64, f64)> = None;
    let mut last_quad_ctrl: Option<(f64, f64)> = None;
    let mut figure_open = false;
    let mut cmd = '\0';

    loop {
        if let Some(c) = sc.peek_cmd() {
            sc.i += 1;
            cmd = c;
        } else if !sc.has_number() {
            break;
        }

        match cmd {
            'M' | 'm' => {
                let rel = cmd == 'm';
                let Some(x) = sc.next_number() else { break };
                let Some(y) = sc.next_number() else { break };
                if figure_open {
                    out.push(Cmd::EndOpen);
                }
                let nx = if rel { cur.0 + x } else { x };
                let ny = if rel { cur.1 + y } else { y };
                cur = (nx, ny);
                start = cur;
                out.push(Cmd::MoveTo(nx, ny));
                figure_open = true;
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
                cmd = if rel { 'l' } else { 'L' };
            }
            'L' | 'l' => {
                let rel = cmd == 'l';
                let Some(x) = sc.next_number() else { break };
                let Some(y) = sc.next_number() else { break };
                let nx = if rel { cur.0 + x } else { x };
                let ny = if rel { cur.1 + y } else { y };
                cur = (nx, ny);
                out.push(Cmd::LineTo(nx, ny));
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
            }
            'H' | 'h' => {
                let rel = cmd == 'h';
                let Some(x) = sc.next_number() else { break };
                let nx = if rel { cur.0 + x } else { x };
                cur.0 = nx;
                out.push(Cmd::LineTo(cur.0, cur.1));
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
            }
            'V' | 'v' => {
                let rel = cmd == 'v';
                let Some(y) = sc.next_number() else { break };
                let ny = if rel { cur.1 + y } else { y };
                cur.1 = ny;
                out.push(Cmd::LineTo(cur.0, cur.1));
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
            }
            'C' | 'c' => {
                let rel = cmd == 'c';
                let (Some(x1), Some(y1), Some(x2), Some(y2), Some(x), Some(y)) = (
                    sc.next_number(),
                    sc.next_number(),
                    sc.next_number(),
                    sc.next_number(),
                    sc.next_number(),
                    sc.next_number(),
                ) else {
                    break;
                };
                let (ax1, ay1) = if rel {
                    (cur.0 + x1, cur.1 + y1)
                } else {
                    (x1, y1)
                };
                let (ax2, ay2) = if rel {
                    (cur.0 + x2, cur.1 + y2)
                } else {
                    (x2, y2)
                };
                let (ax, ay) = if rel { (cur.0 + x, cur.1 + y) } else { (x, y) };
                out.push(Cmd::CubicTo(ax1, ay1, ax2, ay2, ax, ay));
                last_cubic_ctrl = Some((ax2, ay2));
                last_quad_ctrl = None;
                cur = (ax, ay);
            }
            'S' | 's' => {
                let rel = cmd == 's';
                let (Some(x2), Some(y2), Some(x), Some(y)) = (
                    sc.next_number(),
                    sc.next_number(),
                    sc.next_number(),
                    sc.next_number(),
                ) else {
                    break;
                };
                let (ax1, ay1) = match last_cubic_ctrl {
                    Some((px, py)) => (2.0 * cur.0 - px, 2.0 * cur.1 - py),
                    None => cur,
                };
                let (ax2, ay2) = if rel {
                    (cur.0 + x2, cur.1 + y2)
                } else {
                    (x2, y2)
                };
                let (ax, ay) = if rel { (cur.0 + x, cur.1 + y) } else { (x, y) };
                out.push(Cmd::CubicTo(ax1, ay1, ax2, ay2, ax, ay));
                last_cubic_ctrl = Some((ax2, ay2));
                last_quad_ctrl = None;
                cur = (ax, ay);
            }
            'Q' | 'q' => {
                let rel = cmd == 'q';
                let (Some(cx), Some(cy), Some(x), Some(y)) = (
                    sc.next_number(),
                    sc.next_number(),
                    sc.next_number(),
                    sc.next_number(),
                ) else {
                    break;
                };
                let (acx, acy) = if rel {
                    (cur.0 + cx, cur.1 + cy)
                } else {
                    (cx, cy)
                };
                let (ax, ay) = if rel { (cur.0 + x, cur.1 + y) } else { (x, y) };
                push_quad_as_cubic(cur, (acx, acy), (ax, ay), out);
                last_quad_ctrl = Some((acx, acy));
                last_cubic_ctrl = None;
                cur = (ax, ay);
            }
            'T' | 't' => {
                let rel = cmd == 't';
                let (Some(x), Some(y)) = (sc.next_number(), sc.next_number()) else {
                    break;
                };
                let (acx, acy) = match last_quad_ctrl {
                    Some((px, py)) => (2.0 * cur.0 - px, 2.0 * cur.1 - py),
                    None => cur,
                };
                let (ax, ay) = if rel { (cur.0 + x, cur.1 + y) } else { (x, y) };
                push_quad_as_cubic(cur, (acx, acy), (ax, ay), out);
                last_quad_ctrl = Some((acx, acy));
                last_cubic_ctrl = None;
                cur = (ax, ay);
            }
            'A' | 'a' => {
                let rel = cmd == 'a';
                let (Some(rx), Some(ry), Some(rot), Some(large), Some(sweep), Some(x), Some(y)) = (
                    sc.next_number(),
                    sc.next_number(),
                    sc.next_number(),
                    sc.next_flag(),
                    sc.next_flag(),
                    sc.next_number(),
                    sc.next_number(),
                ) else {
                    panic!("invalid arc in svg {name}: {d}");
                };
                let (ax, ay) = if rel { (cur.0 + x, cur.1 + y) } else { (x, y) };
                push_arc_as_cubics(cur, (rx, ry), rot, large, sweep, (ax, ay), out);
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
                cur = (ax, ay);
            }
            'Z' | 'z' => {
                if figure_open {
                    out.push(Cmd::Close);
                    figure_open = false;
                }
                cur = start;
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
            }
            other => panic!("unsupported SVG path command '{other}' in {name}"),
        }
    }
    if figure_open {
        out.push(Cmd::EndOpen);
    }
}

fn push_quad_as_cubic(p0: (f64, f64), c: (f64, f64), p1: (f64, f64), out: &mut Vec<Cmd>) {
    let c1x = p0.0 + (2.0 / 3.0) * (c.0 - p0.0);
    let c1y = p0.1 + (2.0 / 3.0) * (c.1 - p0.1);
    let c2x = p1.0 + (2.0 / 3.0) * (c.0 - p1.0);
    let c2y = p1.1 + (2.0 / 3.0) * (c.1 - p1.1);
    out.push(Cmd::CubicTo(c1x, c1y, c2x, c2y, p1.0, p1.1));
}

fn push_arc_as_cubics(
    p0: (f64, f64),
    radii: (f64, f64),
    x_axis_rot_deg: f64,
    large_arc: bool,
    sweep: bool,
    p1: (f64, f64),
    out: &mut Vec<Cmd>,
) {
    if (p0.0 - p1.0).abs() < 1e-9 && (p0.1 - p1.1).abs() < 1e-9 {
        return;
    }
    let mut rx = radii.0.abs();
    let mut ry = radii.1.abs();
    if rx < 1e-9 || ry < 1e-9 {
        out.push(Cmd::LineTo(p1.0, p1.1));
        return;
    }

    let phi = x_axis_rot_deg.to_radians();
    let (sin_phi, cos_phi) = phi.sin_cos();
    let dx2 = (p0.0 - p1.0) * 0.5;
    let dy2 = (p0.1 - p1.1) * 0.5;
    let x1p = cos_phi * dx2 + sin_phi * dy2;
    let y1p = -sin_phi * dx2 + cos_phi * dy2;

    let lambda = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
    }

    let rx2 = rx * rx;
    let ry2 = ry * ry;
    let x1p2 = x1p * x1p;
    let y1p2 = y1p * y1p;
    let num = (rx2 * ry2 - rx2 * y1p2 - ry2 * x1p2).max(0.0);
    let den = rx2 * y1p2 + ry2 * x1p2;
    let factor = if den > 1e-12 {
        (num / den).sqrt() * if large_arc == sweep { -1.0 } else { 1.0 }
    } else {
        0.0
    };
    let cxp = factor * (rx * y1p) / ry;
    let cyp = factor * -(ry * x1p) / rx;

    let cx = cos_phi * cxp - sin_phi * cyp + (p0.0 + p1.0) * 0.5;
    let cy = sin_phi * cxp + cos_phi * cyp + (p0.1 + p1.1) * 0.5;

    let vec_angle = |ux: f64, uy: f64, vx: f64, vy: f64| -> f64 {
        let dot = ux * vx + uy * vy;
        let len = ((ux * ux + uy * uy) * (vx * vx + vy * vy)).sqrt();
        let cos_a = if len > 1e-12 {
            (dot / len).clamp(-1.0, 1.0)
        } else {
            1.0
        };
        let sign = if ux * vy - uy * vx < 0.0 { -1.0 } else { 1.0 };
        sign * cos_a.acos()
    };

    let ux = (x1p - cxp) / rx;
    let uy = (y1p - cyp) / ry;
    let vx = (-x1p - cxp) / rx;
    let vy = (-y1p - cyp) / ry;

    let theta1 = vec_angle(1.0, 0.0, ux, uy);
    let mut dtheta = vec_angle(ux, uy, vx, vy);
    if !sweep && dtheta > 0.0 {
        dtheta -= TAU;
    } else if sweep && dtheta < 0.0 {
        dtheta += TAU;
    }

    let segs = (dtheta.abs() / FRAC_PI_2).ceil().max(1.0) as usize;
    let delta = dtheta / (segs as f64);
    let alpha = (4.0 / 3.0) * (delta * 0.25).tan();

    let map_pt = |px: f64, py: f64| -> (f64, f64) {
        (
            cx + cos_phi * (rx * px) - sin_phi * (ry * py),
            cy + sin_phi * (rx * px) + cos_phi * (ry * py),
        )
    };

    for s in 0..segs {
        let t1 = theta1 + (s as f64) * delta;
        let t2 = t1 + delta;
        let (sin1, cos1) = t1.sin_cos();
        let (sin2, cos2) = t2.sin_cos();
        let c1 = map_pt(cos1 - alpha * sin1, sin1 + alpha * cos1);
        let c2 = map_pt(cos2 + alpha * sin2, sin2 - alpha * cos2);
        let end = if s + 1 == segs {
            p1
        } else {
            map_pt(cos2, sin2)
        };
        out.push(Cmd::CubicTo(c1.0, c1.1, c2.0, c2.1, end.0, end.1));
    }
}
