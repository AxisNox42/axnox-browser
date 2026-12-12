//! `theme.json`: design tokens. Defaults are the series v2 tokens (root README §2).
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// `#rgb` or `#rrggbb`.
    pub fn parse(s: &str) -> Option<Rgb> {
        let h = s.strip_prefix('#')?;
        let hex = |i: usize, n: usize| u8::from_str_radix(h.get(i..i + n)?, 16).ok();
        match h.len() {
            3 => Some(Rgb(hex(0, 1)? * 17, hex(1, 1)? * 17, hex(2, 1)? * 17)),
            6 => Some(Rgb(hex(0, 2)?, hex(2, 2)?, hex(4, 2)?)),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    pub bg: Rgb,
    pub s1: Rgb,
    pub s2: Rgb,
    pub s3: Rgb,
    pub border: Rgb,
    pub text: Rgb,
    pub text2: Rgb,
    pub text3: Rgb,
    pub brand: Rgb,
    pub on_brand: Rgb,
    pub danger: Rgb,
    pub focus: Rgb,
    pub radius: u32,
    pub font: String,
    pub density: f32,
    /// Text size, side tab height, gap around the page (logical px), animation length (ms).
    pub font_size: u32,
    pub tab_height: u32,
    pub gap: u32,
    pub animation_ms: u32,
}

impl Theme {
    pub fn v2_default() -> Theme {
        Theme {
            bg: Rgb(0x12, 0x13, 0x15),
            s1: Rgb(0x1a, 0x1b, 0x1e),
            s2: Rgb(0x22, 0x24, 0x28),
            s3: Rgb(0x2c, 0x2e, 0x33),
            border: Rgb(0x38, 0x3a, 0x40),
            text: Rgb(0xf1, 0xf1, 0xf3),
            text2: Rgb(0xb9, 0xbb, 0xc2),
            text3: Rgb(0x90, 0x93, 0x9b),
            brand: Rgb(0xf1, 0xf1, 0xf3),
            on_brand: Rgb(0x12, 0x13, 0x15),
            danger: Rgb(0xff, 0x7a, 0x6b),
            focus: Rgb(0xff, 0xd2, 0x8a),
            radius: 8,
            font: "Segoe UI".into(),
            density: 1.0,
            font_size: 13,
            tab_height: 36,
            gap: 6,
            animation_ms: 150,
        }
    }
}

pub fn parse_theme(json: &str) -> (Theme, Vec<String>) {
    let mut t = Theme::v2_default();
    let mut warn = Vec::new();
    let obj = match serde_json::from_str::<Value>(json) {
        Ok(Value::Object(m)) => m,
        Ok(_) => {
            warn.push("최상위가 객체가 아니라 기본 테마를 씁니다".into());
            return (t, warn);
        }
        Err(e) => {
            warn.push(format!("JSON을 읽지 못해 기본 테마를 씁니다 ({e})"));
            return (t, warn);
        }
    };
    for (k, v) in &obj {
        let color: Option<&mut Rgb> = match k.as_str() {
            "bg" => Some(&mut t.bg),
            "s1" => Some(&mut t.s1),
            "s2" => Some(&mut t.s2),
            "s3" => Some(&mut t.s3),
            "border" => Some(&mut t.border),
            "text" => Some(&mut t.text),
            "text-2" => Some(&mut t.text2),
            "text-3" => Some(&mut t.text3),
            "brand" => Some(&mut t.brand),
            "on-brand" => Some(&mut t.on_brand),
            "danger" => Some(&mut t.danger),
            "focus" => Some(&mut t.focus),
            _ => None,
        };
        if let Some(slot) = color {
            match v.as_str().and_then(Rgb::parse) {
                Some(c) => *slot = c,
                None => warn.push(format!("{k}: 색은 \"#rrggbb\" 형식이어야 합니다")),
            }
            continue;
        }
        match k.as_str() {
            "radius" | "font-size" | "tab-height" | "gap" | "animation-ms" => {
                let (slot, lo, hi) = match k.as_str() {
                    "radius" => (&mut t.radius, 0, 24),
                    "font-size" => (&mut t.font_size, 11, 18),
                    "tab-height" => (&mut t.tab_height, 28, 52),
                    "gap" => (&mut t.gap, 4, 16),
                    _ => (&mut t.animation_ms, 0, 400),
                };
                match v.as_u64() {
                    Some(n) => {
                        let c = n.clamp(lo, hi);
                        if c != n {
                            warn.push(format!("{k}: {n}는 {lo}~{hi} 밖이라 {c}로 맞췄습니다"));
                        }
                        *slot = c as u32;
                    }
                    None => warn.push(format!("{k}: 숫자여야 합니다")),
                }
            }
            "font" => match v.as_str() {
                Some(f) if !f.trim().is_empty() => t.font = f.trim().to_string(),
                _ => warn.push("font: 글꼴 이름이어야 합니다".into()),
            },
            "density" => match v.as_f64() {
                Some(d) => {
                    let c = (d as f32).clamp(0.75, 1.5);
                    if (c as f64 - d).abs() > 1e-6 {
                        warn.push(format!("density: {d}는 0.75~1.5 밖이라 {c}로 맞췄습니다"));
                    }
                    t.density = c;
                }
                None => warn.push("density: 숫자여야 합니다".into()),
            },
            "version" => {}
            other => warn.push(format!("{other}: 모르는 항목이라 무시합니다")),
        }
    }
    (t, warn)
}
