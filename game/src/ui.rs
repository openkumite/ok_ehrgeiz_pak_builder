//! The disc's own pictures and letters on the original's page, 360 dots wide and 458 lines high.
use crate::roster;
use anyhow::{Result, ensure};
use kumite_sdk::{self as sdk, Align, Draw, Row};
use std::collections::HashMap;

pub const WIDE: f32 = 360.;
pub const HIGH: f32 = 458.;
/// The texture of all pictures.
const SHEET: u32 = 1;
const SIDE: u32 = 2048;

pub const WHITE: [u8; 4] = [255; 4];
pub const DIM: [u8; 4] = [84, 84, 84, 255];
pub const YELLOW: [u8; 4] = [255, 255, 0, 255];
pub const NAME: [u8; 4] = [255, 90, 0, 255];
pub const LED: [u8; 4] = [40, 255, 210, 255];
pub const STEEL: [u8; 4] = [150, 165, 235, 255];

/// Where each picture lies on the texture, in its dots.
pub struct Sheet(HashMap<String, [f32; 4]>);

impl Sheet {
    pub fn load() -> Result<Self> {
        let mut list = vec![];
        for path in roster::pictures() {
            let name = path.trim_start_matches("images/").trim_end_matches(".png").to_owned();
            list.push((name, crate::png(&crate::read(&path)?)?));
        }
        list.sort_by_key(|(_, im)| std::cmp::Reverse(im.height()));
        let mut all = image::RgbaImage::new(SIDE, SIDE);
        let (mut x, mut y, mut shelf) = (0, 0, 0);
        let mut places = HashMap::new();
        for (name, im) in list {
            let (w, h) = im.dimensions();
            if x + w > SIDE {
                (x, y, shelf) = (0, y + shelf, 0);
            }
            ensure!(w <= SIDE && y + h <= SIDE, "the pictures need a larger texture");
            image::imageops::replace(&mut all, &im, x.into(), y.into());
            // The small Y and Z stand in the middle of wider pictures.
            let side = if name.starts_with("fight_053") && w == 16 { 4 } else { 0 };
            places.insert(name, [x + side, y, w - 2 * side, h].map(|v| v as f32));
            // A free dot between two, or the edge of one shows on the other.
            x += w + 1;
            shelf = shelf.max(h + 1);
        }
        ensure!(sdk::texture(SHEET, [SIDE; 2], true, &all), "cannot show the pictures");
        Ok(Self(places))
    }
}

#[derive(Clone, Copy)]
pub enum Font {
    /// Orange capitals.
    Big,
    /// Small bold capitals that take any color.
    Small,
    /// White letters for sentences.
    Fine,
    /// The digits of the clocks.
    Led,
}

impl Font {
    /// The picture of a letter, and how much room it takes.
    fn letter(self, c: char, sheet: &Sheet) -> (Option<String>, [f32; 2]) {
        let code = c as usize;
        let ascii = code.wrapping_sub(0x21);
        let digit = c.to_digit(10);
        let (name, wide) = match self {
            Self::Big => (format!("title_154_01-{ascii:02}"), 16.),
            Self::Fine => (format!("title_171_01-{ascii:02}"), 0.),
            Self::Led => (format!("fight_500_01-{:02}", digit.map_or(19, |d| d + 9)), 16.),
            Self::Small => {
                // Digits first, then the rest in the order of their names.
                let rest = "A&B[]CDE!FGH'\":IJKL,.M-NOPQ?RS/TUVWXYZ";
                let at = digit.map(|d| d as usize).or_else(|| rest.find(c).map(|i| i + 10));
                (at.map_or(String::new(), |i| format!("fight_053_01-{}", i + 76)), 8.)
            }
        };
        let picture = sheet.0.get(&name);
        let wide = match (self, picture) {
            (Self::Fine, Some(p)) => p[2] * 0.62,
            (Self::Fine, None) => 5.,
            // Narrow ones, as an I or a dot, take less room.
            (Self::Big, Some(p)) => p[2] * 2. / 3.,
            _ => wide,
        };
        let high = match self {
            Self::Big => 40.,
            Self::Small => 16.,
            Self::Fine => 24.,
            Self::Led => 36.,
        };
        (picture.map(|_| name), [wide, high])
    }
}

/// What is drawn this time.
pub struct Canvas<'a> {
    /// Of the window.
    size: [f32; 2],
    scale: [f32; 2],
    corner: [f32; 2],
    sheet: &'a Sheet,
    pub list: Vec<Draw>,
}

impl<'a> Canvas<'a> {
    pub fn new(size: [f32; 2], sheet: &'a Sheet) -> Self {
        // The original's page is 4:3 whatever its dots are.
        let unit = (size[0] / 4.).min(size[1] / 3.);
        let page = [unit * 4., unit * 3.];
        Self {
            size,
            scale: [page[0] / WIDE, page[1] / HIGH],
            corner: [(size[0] - page[0]) * 0.5, (size[1] - page[1]) * 0.5],
            sheet,
            list: vec![],
        }
    }
    fn at(&self, [x, y, w, h]: [f32; 4]) -> [f32; 4] {
        let [sx, sy] = self.scale;
        [self.corner[0] + x * sx, self.corner[1] + y * sy, w * sx, h * sy]
    }
    /// How far the window reaches beyond the page to each side, in the page's dots.
    pub fn margin(&self) -> f32 {
        self.corner[0] / self.scale[0]
    }
    pub fn rect(&mut self, at: [f32; 4], color: [u8; 4]) {
        self.list.push(Draw::Rect { at: self.at(at), round: 0., color });
    }
    /// The whole window.
    pub fn fill(&mut self, color: [u8; 4]) {
        self.list.push(Draw::Rect { at: [0., 0., self.size[0], self.size[1]], round: 0., color });
    }
    /// What follows shows only between these lines of the page.
    pub fn between(&mut self, lines: Option<[f32; 2]>) {
        let clip = lines.map(|[a, b]| {
            let [_, y, _, h] = self.at([0., a, 0., b - a]);
            [0., y, self.size[0], h]
        });
        self.list.push(Draw::Clip(clip));
    }
    fn from(&self, name: &str) -> Option<[f32; 4]> {
        self.sheet.0.get(name).map(|p| [p[0], p[1], p[2], p[3]].map(|v| v / SIDE as f32))
    }
    pub fn image(&mut self, name: &str, at: [f32; 4], tint: [u8; 4]) {
        if let Some(from) = self.from(name) {
            self.list.push(Draw::Image { texture: SHEET, at: self.at(at), from, tint });
        }
    }
    /// In its own size.
    pub fn plain(&mut self, name: &str, [x, y]: [f32; 2], tint: [u8; 4]) {
        if let Some(&[_, _, w, h]) = self.sheet.0.get(name) {
            self.image(name, [x, y, w, h], tint);
        }
    }
    /// Its light on what is there, at a place of the window.
    pub fn light(&mut self, name: &str, at: [f32; 4], tint: [u8; 3]) {
        if let Some(from) = self.from(name) {
            self.list.push(Draw::Light { texture: SHEET, at, from, tint });
        }
    }
    /// Left and right swapped.
    pub fn mirrored(&mut self, name: &str, at: [f32; 4], tint: [u8; 4]) {
        if let Some(from) = self.from(name) {
            let [x, y, w, h] = self.at(at);
            let corners = [[x + w, y], [x, y], [x, y + h], [x + w, y + h]];
            self.list.push(Draw::Quad { texture: SHEET, corners, from, tint });
        }
    }
    /// One line; `y` is its top.
    pub fn text(&mut self, font: Font, [x, y]: [f32; 2], text: &str, tint: [u8; 4], align: Align) {
        let letters: Vec<_> = text.chars().map(|c| font.letter(c, self.sheet)).collect();
        let wide: f32 = letters.iter().map(|l| l.1[0]).sum();
        let mut x = match align {
            Align::Left => x,
            Align::Center => x - wide * 0.5,
            Align::Right => x - wide,
        };
        for (name, [w, h]) in letters {
            if let Some(name) = name {
                // A narrow letter stands in the middle of its room.
                let own = self.sheet.0.get(&name).map_or(w, |p| p[2].min(w));
                self.image(&name, [x + (w - own) * 0.5, y, own, h], tint);
            }
            x += w;
        }
    }
    /// A fighter's full name, its middle at that place.
    pub fn name(&mut self, title: u8, [x, y]: [f32; 2]) {
        let name = format!("fight_503_01-{title:02}");
        if let Some(&[_, _, w, h]) = self.sheet.0.get(&name) {
            // The letters stand at the foot of the picture.
            self.image(&name, [x - w * 0.5, y + 18. - h, w, h], WHITE);
        }
    }
    /// The engine's own letters, for what the disc has none.
    pub fn note(&mut self, [x, y]: [f32; 2], size: f32, text: &str, color: [u8; 4], align: Align) {
        let [x, y, _, size] = self.at([x, y, 0., size]);
        let text = text.to_owned();
        self.list.push(Draw::Text { text, at: [x, y], size, align, row: Row::Middle, mono: true, color });
    }
    /// An orange arrow head inside a rectangle.
    pub fn arrow(&mut self, at: [f32; 4], way: Way) {
        let [x, y, w, h] = self.at(at);
        for (part, color) in [(0., [160, 30, 0, 255]), (0.12, [255, 150, 20, 255])] {
            let (x, y, w, h) = (x + w * part, y + h * part, w * (1. - 2. * part), h * (1. - 2. * part));
            let (mx, my) = (x + w * 0.5, y + h * 0.5);
            let corners = match way {
                Way::Left => vec![[x, my], [x + w, y], [x + w, y + h]],
                Way::Right => vec![[x, y], [x + w, my], [x, y + h]],
                Way::Up => vec![[mx, y], [x + w, y + h], [x, y + h]],
                Way::Down => vec![[x, y], [x + w, y], [mx, y + h]],
            };
            self.list.push(Draw::Polygon { corners, color });
        }
    }

    /// The striped frame around the selections, over a wall of letters that moves.
    pub fn hall(&mut self, clock: u32) {
        let shift = (clock as f32 * 0.5) % 320.;
        let sides = (self.margin() / WIDE).ceil() as i32;
        self.fill([0, 0, 0, 255]);
        self.between(Some([58., 396.]));
        for page in -sides..=sides {
            for row in 0..3 {
                for (i, n) in [[49, 50], [51, 52]].into_iter().enumerate() {
                    let y = 58. - shift + 320. * row as f32 + 160. * i as f32;
                    for (k, n) in n.into_iter().enumerate() {
                        let x = WIDE * page as f32 + 180. * k as f32;
                        self.image(&format!("fight_503_01-{n}"), [x, y, 180., 160.], WHITE);
                    }
                }
            }
        }
        self.between(None);
        self.stripes("fight_503_01-53", "fight_503_01-54", "fight_503_01-55", "fight_503_01-56");
    }
    fn stripes(&mut self, a: &str, b: &str, c: &str, d: &str) {
        let sides = (self.margin() / WIDE).ceil() as i32;
        for page in -sides..=sides {
            let x = WIDE * page as f32;
            for (name, x, y, h) in
                [(a, x, -12., 70.), (b, x + 180., -12., 70.), (c, x, 396., 72.), (d, x + 180., 396., 72.)]
            {
                self.image(name, [x, y, 180., h], WHITE);
            }
        }
    }
    /// The page of a small game: its name all over a blue wall, between black and white stripes.
    pub fn poster(&mut self, name: &str, wide: f32, clock: u32) {
        self.fill([0, 20, 110, 255]);
        let shift = clock as f32 * 0.5;
        let (left, right) = (-self.margin(), WIDE + self.margin());
        for row in 0..10 {
            let way = if row % 2 == 0 { shift } else { -shift };
            let mut x = left - wide + way.rem_euclid(wide);
            while x < right {
                self.image(name, [x, 46. * row as f32, wide, 50.], [255, 255, 255, 120]);
                x += wide;
            }
        }
        for y in [-12., 396.] {
            let mut x = left;
            while x < right {
                self.image("title_340_01-01", [x, y, 40., 72.], WHITE);
                x += 40.;
            }
        }
    }
}

#[derive(Clone, Copy)]
pub enum Way {
    Left,
    Right,
    Up,
    Down,
}
