//! What the island is made of: a plain colour, glass, or the user's picture.
//! Everything on it is white, so no setting may make it bright.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Back {
    Solid,
    /// Blurs what is behind the island.
    Glass,
    Picture,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub back: Back,
    pub tint: [u8; 3],
    /// How much of the colour covers the glass or the picture, in percent.
    pub cover: u32,
    /// In DIPs, for glass and pictures.
    pub blur: u32,
    /// Colour strength of what is behind, in percent. 100 leaves it alone.
    pub vivid: u32,
    /// Outline and the light from above, in percent.
    pub edge: u32,
    pub shine: u32,
    /// Corner radius of the open island in DIPs.
    pub round: u32,
    /// File of the picture. Kept when another theme is chosen.
    pub picture: Option<String>,
}

pub const BLUR: (u32, u32) = (0, 60);
/// Below this, white text gets lost over a bright window.
pub const COVER: (u32, u32) = (15, 100);
pub const VIVID: (u32, u32) = (0, 200);
pub const ROUND: (u32, u32) = (14, 42);
/// Brightest colour, for the same reason.
pub const LIGHT: f32 = 0.45;

/// Name, back, tint, cover, blur, vivid, edge, shine.
type Preset = (&'static str, Back, [u8; 3], u32, u32, u32, u32, u32);

pub const PRESETS: [Preset; 10] = [
    ("Black", Back::Solid, [0, 0, 0], 100, 0, 100, 13, 0),
    ("Glass", Back::Glass, [16, 17, 22], 42, 26, 150, 42, 30),
    ("Frosted", Back::Glass, [30, 34, 42], 64, 46, 125, 30, 18),
    ("Clear", Back::Glass, [0, 0, 0], 26, 7, 125, 58, 42),
    ("Graphite", Back::Solid, [30, 30, 33], 100, 0, 100, 16, 10),
    ("Midnight", Back::Solid, [10, 18, 48], 100, 0, 100, 20, 16),
    ("Plum", Back::Solid, [38, 14, 52], 100, 0, 100, 20, 16),
    ("Forest", Back::Solid, [9, 36, 26], 100, 0, 100, 20, 16),
    ("Ember", Back::Solid, [54, 16, 12], 100, 0, 100, 20, 16),
    ("Picture", Back::Picture, [0, 0, 0], 38, 0, 100, 24, 0),
];

impl Default for Theme {
    fn default() -> Self {
        let mut me = Self {
            back: Back::Solid, tint: [0; 3], cover: 100, blur: 0, vivid: 100, edge: 13, shine: 0, round: 42, picture: None,
        };
        me.apply(0);
        me
    }
}

impl Theme {
    /// Takes over a preset, but keeps the corners and the picture.
    pub fn apply(&mut self, preset: usize) {
        let (_, back, tint, cover, blur, vivid, edge, shine) = PRESETS[preset.min(PRESETS.len() - 1)];
        *self = Self { back, tint, cover, blur, vivid, edge, shine, round: self.round, picture: self.picture.take() };
    }

    /// The preset this still is, if nothing was changed since.
    pub fn preset(&self) -> Option<usize> {
        PRESETS.iter().position(|p| {
            (p.1, p.2, p.3, p.4, p.5, p.6, p.7)
                == (self.back, self.tint, self.cover, self.blur, self.vivid, self.edge, self.shine)
        })
    }

    pub fn rgb(&self) -> (f32, f32, f32) {
        let [r, g, b] = self.tint.map(|v| v as f32 / 255.0);
        (r, g, b)
    }

    /// Puts values from a file edited by hand back into range.
    pub fn tidy(mut self) -> Self {
        let within = |v: u32, (from, to): (u32, u32)| v.clamp(from, to);
        self.blur = within(self.blur, BLUR);
        self.cover = within(self.cover, COVER);
        self.vivid = within(self.vivid, VIVID);
        self.round = within(self.round, ROUND);
        self.edge = self.edge.min(100);
        self.shine = self.shine.min(100);
        let (h, s, v) = to_hsv(self.tint);
        if v > LIGHT + 0.01 {
            self.tint = from_hsv(h, s, LIGHT);
        }
        self
    }
}

pub fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

pub fn unhex(text: &str) -> Option<[u8; 3]> {
    let digits = text.trim().trim_start_matches('#');
    let all = u32::from_str_radix(digits, 16).ok().filter(|_| digits.len() == 6)?;
    Some([(all >> 16) as u8, (all >> 8) as u8, all as u8])
}

/// Hue, richness and lightness, each from 0 to 1.
pub fn to_hsv(rgb: [u8; 3]) -> (f32, f32, f32) {
    let [r, g, b] = rgb.map(|v| v as f32 / 255.0);
    let (high, low) = (r.max(g).max(b), r.min(g).min(b));
    let span = high - low;
    if span <= 0.0 {
        return (0.0, 0.0, high);
    }
    let sixth = if high == r {
        ((g - b) / span).rem_euclid(6.0)
    } else if high == g {
        (b - r) / span + 2.0
    } else {
        (r - g) / span + 4.0
    };
    (sixth / 6.0, span / high, high)
}

pub fn from_hsv(h: f32, s: f32, v: f32) -> [u8; 3] {
    let part = |n: f32| {
        let k = (n + h * 6.0).rem_euclid(6.0);
        ((v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0).round() as u8
    };
    [part(5.0), part(3.0), part(1.0)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_know_themselves_and_are_in_range() {
        for i in 0..PRESETS.len() {
            let mut t = Theme { round: 20, picture: Some("a.png".into()), ..Default::default() };
            t.apply(i);
            assert_eq!((t.preset(), t.round, t.picture.as_deref()), (Some(i), 20, Some("a.png")));
            assert_eq!(t.clone().tidy(), t, "{}", PRESETS[i].0);
            t.edge += 1;
            assert_eq!(t.preset(), None);
        }
    }

    #[test]
    fn colours_survive_the_sliders() {
        for rgb in [[0, 0, 0], [54, 16, 12], [9, 36, 26], [10, 18, 48], [40, 40, 40], [100, 0, 90]] {
            let (h, s, v) = to_hsv(rgb);
            assert_eq!(from_hsv(h, s, v), rgb);
            assert_eq!(unhex(&hex(rgb)), Some(rgb));
        }
        assert_eq!((unhex("#12345"), unhex("nothex"), unhex("")), (None, None, None));
    }

    #[test]
    fn nothing_gets_too_bright_to_read_on() {
        let t = Theme { tint: [255, 255, 255], cover: 0, blur: 900, round: 0, ..Default::default() }.tidy();
        assert_eq!((t.tint, t.cover, t.blur, t.round), ([115, 115, 115], 15, 60, 14));
    }
}
