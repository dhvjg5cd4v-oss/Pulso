use crate::{
    metrics::{HardwareGroup, Metric, Metrics},
    overlay::rgb,
    preferences,
};
use windows_sys::Win32::Foundation::COLORREF;

pub const COLORS: [(&str, COLORREF); 14] = [
    ("Menta", rgb(138, 234, 211)),
    ("Lavanda", rgb(201, 181, 255)),
    ("Azul", rgb(152, 205, 255)),
    ("Pêssego", rgb(255, 189, 158)),
    ("Coral", rgb(255, 156, 164)),
    ("Amarelo", rgb(255, 223, 142)),
    ("Turquesa", rgb(114, 229, 235)),
    ("Branco", rgb(239, 246, 250)),
    ("Cobalto", rgb(125, 166, 255)),
    ("Cereja", rgb(255, 123, 153)),
    ("Orquídea", rgb(232, 153, 247)),
    ("Lima", rgb(192, 232, 115)),
    ("Âmbar", rgb(255, 179, 102)),
    ("Prata", rgb(191, 204, 220)),
];

pub const FONTS: [&str; 5] = ["Segoe UI", "Arial", "Consolas", "Tahoma", "Verdana"];
pub const GROUP_PALETTES: [(&str, [COLORREF; 2]); 8] = [
    ("Azul e âmbar", [rgb(152, 205, 255), rgb(255, 207, 139)]),
    ("Menta e lavanda", [rgb(138, 234, 211), rgb(201, 181, 255)]),
    ("Turquesa e coral", [rgb(114, 229, 235), rgb(255, 156, 164)]),
    ("Lavanda e lima", [rgb(201, 181, 255), rgb(192, 232, 115)]),
    ("Lima e cobalto", [rgb(192, 232, 115), rgb(125, 166, 255)]),
    ("Prata e cereja", [rgb(191, 204, 220), rgb(255, 123, 153)]),
    ("Âmbar e turquesa", [rgb(255, 179, 102), rgb(114, 229, 235)]),
    ("Orquídea e menta", [rgb(232, 153, 247), rgb(138, 234, 211)]),
];

pub struct Theme {
    pub name: &'static str,
    pub background: COLORREF,
    pub card: COLORREF,
    pub line: COLORREF,
    pub text: COLORREF,
    pub muted: COLORREF,
}

pub const THEMES: [Theme; 7] = [
    Theme {
        name: "Grafite",
        background: rgb(18, 22, 29),
        card: rgb(27, 34, 44),
        line: rgb(52, 66, 81),
        text: rgb(239, 246, 250),
        muted: rgb(168, 184, 199),
    },
    Theme {
        name: "Meia-noite",
        background: rgb(13, 22, 41),
        card: rgb(26, 38, 64),
        line: rgb(51, 72, 107),
        text: rgb(235, 241, 255),
        muted: rgb(175, 193, 221),
    },
    Theme {
        name: "Ametista",
        background: rgb(32, 20, 44),
        card: rgb(48, 31, 63),
        line: rgb(83, 58, 105),
        text: rgb(251, 238, 255),
        muted: rgb(213, 181, 228),
    },
    Theme {
        name: "Floresta",
        background: rgb(16, 30, 24),
        card: rgb(26, 45, 35),
        line: rgb(49, 77, 61),
        text: rgb(239, 251, 242),
        muted: rgb(174, 207, 186),
    },
    Theme {
        name: "Preto",
        background: rgb(5, 5, 5),
        card: rgb(23, 23, 23),
        line: rgb(58, 58, 58),
        text: rgb(247, 247, 247),
        muted: rgb(186, 186, 186),
    },
    Theme {
        name: "Petróleo",
        background: rgb(12, 29, 33),
        card: rgb(22, 43, 48),
        line: rgb(56, 81, 88),
        text: rgb(232, 249, 247),
        muted: rgb(173, 207, 207),
    },
    Theme {
        name: "Terracota",
        background: rgb(35, 23, 22),
        card: rgb(52, 34, 32),
        line: rgb(91, 62, 55),
        text: rgb(255, 242, 233),
        muted: rgb(220, 189, 176),
    },
];

const LEGACY_SIZES: [u8; 4] = [85, 100, 115, 130];
const LEGACY_OPACITIES: [u8; 4] = [70, 85, 93, 100];
pub const LAYOUTS: [&str; 2] = ["Coluna vertical", "Coluna horizontal"];
pub const GRAPH_HEIGHT: i32 = 24;
const HARDWARE_HEADER_HEIGHT: i32 = 39;

pub struct Grid {
    columns: i32,
    card_width: i32,
    pub card_height: i32,
    gap: i32,
    pub margin: i32,
    top: i32,
    horizontal: bool,
    counts: [i32; 2],
    general: i32,
}

impl Grid {
    fn body_width(&self) -> i32 {
        self.columns * (self.card_width + self.gap) - self.gap
    }

    fn row_stride(&self) -> i32 {
        self.card_height + self.gap
    }

    fn group_height(&self, group: usize) -> i32 {
        if self.counts[group] == 0 {
            return 0;
        }
        let rows = if self.horizontal {
            (self.counts[group] + self.columns - 1) / self.columns
        } else {
            self.counts[0].max(self.counts[1])
        };
        HARDWARE_HEADER_HEIGHT + rows * self.row_stride()
    }

    pub fn bounds(&self, group: HardwareGroup) -> Option<(i32, i32, i32, i32)> {
        let index = group as usize;
        let height = self.group_height(index);
        if height == 0 {
            return None;
        }
        if self.horizontal {
            let cpu_height = self.group_height(0);
            let y = self.top
                + if index == 1 && cpu_height > 0 {
                    cpu_height + self.gap
                } else {
                    0
                };
            Some((self.margin, y, self.body_width(), height))
        } else if self.counts.iter().all(|count| *count > 0) {
            let x = self.margin + index as i32 * (self.card_width + self.gap);
            Some((x, self.top, self.card_width, height))
        } else {
            Some((self.margin, self.top, self.body_width(), height))
        }
    }

    fn hardware_bottom(&self) -> i32 {
        [HardwareGroup::Cpu, HardwareGroup::Gpu]
            .into_iter()
            .filter_map(|group| self.bounds(group).map(|(_, y, _, height)| y + height))
            .max()
            .unwrap_or(self.top)
    }

    fn general_top(&self) -> i32 {
        let bottom = self.hardware_bottom();
        if bottom == self.top {
            bottom
        } else {
            bottom + self.gap
        }
    }

    pub fn metric_bounds(&self, group: Option<HardwareGroup>, index: i32) -> (i32, i32, i32) {
        if let Some((x, y, width, _)) = group.and_then(|group| self.bounds(group)) {
            if self.horizontal {
                let x = x + (index % self.columns) * (self.card_width + self.gap);
                (
                    x + 5,
                    y + HARDWARE_HEADER_HEIGHT + index / self.columns * self.row_stride(),
                    self.card_width - 10,
                )
            } else {
                (
                    x + 5,
                    y + HARDWARE_HEADER_HEIGHT + index * self.row_stride(),
                    width - 10,
                )
            }
        } else {
            let x = self.margin + (index % self.columns) * (self.card_width + self.gap);
            let y = self.general_top() + (index / self.columns) * self.row_stride();
            (x, y, self.card_width)
        }
    }

    pub fn dimensions(&self) -> (i32, i32) {
        let bottom = if self.general == 0 {
            self.hardware_bottom()
        } else {
            let rows = (self.general + self.columns - 1) / self.columns;
            self.general_top() + rows * self.row_stride() - self.gap
        };
        (self.body_width() + 2 * self.margin, bottom + self.margin)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Appearance {
    pub color: usize,
    pub group_palette: usize,
    pub font: usize,
    pub theme: usize,
    pub size: u8,
    pub opacity: u8,
    pub layout: usize,
    pub corner: usize,
    pub show_low: bool,
    pub show_graphs: bool,
    pub metrics: Metrics,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            color: 0,
            group_palette: 0,
            font: 0,
            theme: 0,
            size: 100,
            opacity: 93,
            layout: 0,
            corner: 0,
            show_low: true,
            show_graphs: false,
            metrics: Metrics::default(),
        }
    }
}

impl Appearance {
    pub fn accent(self) -> COLORREF {
        COLORS[self.color].1
    }
    pub fn group_color(self, group: HardwareGroup) -> COLORREF {
        GROUP_PALETTES[self.group_palette].1[group as usize]
    }
    pub fn family(self) -> &'static str {
        FONTS[self.font]
    }
    pub fn palette(self) -> &'static Theme {
        &THEMES[self.theme]
    }
    pub fn scaled_dpi(self, dpi: i32) -> i32 {
        (dpi * i32::from(self.size) + 50) / 100
    }
    pub fn alpha(self) -> u8 {
        ((u16::from(self.opacity) * 255 + 50) / 100) as u8
    }
    pub fn grid(self) -> Grid {
        let mut counts = [0i32; 2];
        for group in self.metrics.visible().filter_map(Metric::hardware_group) {
            counts[group as usize] += 1;
        }
        let general = self.metrics.count() as i32 - counts[0] - counts[1];
        let horizontal = self.layout == 1;
        Grid {
            columns: if horizontal {
                counts[0].max(counts[1]).max(general).clamp(1, 5)
            } else {
                2
            },
            card_width: 181,
            card_height: 47 + if self.show_graphs { GRAPH_HEIGHT } else { 0 },
            gap: 8,
            margin: 12,
            top: 36,
            horizontal,
            counts,
            general,
        }
    }

    pub fn dimensions(self) -> (i32, i32) {
        self.grid().dimensions()
    }

    pub fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        let mut size = None;
        let mut opacity = None;
        for (key, value) in text.lines().filter_map(|line| line.split_once('=')) {
            if key == "metricas" {
                settings.metrics = Metrics::decode(value);
                continue;
            }
            let Ok(index) = value.trim().parse::<usize>() else {
                continue;
            };
            match key.trim() {
                "cor" if index < COLORS.len() => settings.color = index,
                "cores-grupos" if index < GROUP_PALETTES.len() => settings.group_palette = index,
                "fonte" if index < FONTS.len() => settings.font = index,
                "tema" if index < THEMES.len() => settings.theme = index,
                "tamanho" if index < LEGACY_SIZES.len() => settings.size = LEGACY_SIZES[index],
                "opacidade" if index < LEGACY_OPACITIES.len() => {
                    settings.opacity = LEGACY_OPACITIES[index]
                }
                "tamanho-pct" if (50..=150).contains(&index) => size = Some(index as u8),
                "opacidade-pct" if (50..=100).contains(&index) => opacity = Some(index as u8),
                "layout" => settings.layout = usize::from(index == 1),
                "canto" if index < preferences::CORNERS.len() => settings.corner = index,
                "low" => settings.show_low = index == 1,
                "graficos" => settings.show_graphs = index == 1,
                _ => {}
            }
        }
        settings.size = size.unwrap_or(settings.size);
        settings.opacity = opacity.unwrap_or(settings.opacity);
        settings
    }

    pub fn encode(self) -> String {
        format!(
            "cor={}\ncores-grupos={}\nfonte={}\ntema={}\ntamanho-pct={}\nopacidade-pct={}\nlayout={}\ncanto={}\nlow={}\ngraficos={}\nmetricas={}\n",
            self.color,
            self.group_palette,
            self.font,
            self.theme,
            self.size,
            self.opacity,
            self.layout,
            self.corner,
            usize::from(self.show_low),
            usize::from(self.show_graphs),
            self.metrics.encode(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_old_layouts_and_preserves_scale_and_opacity() {
        for old in 0..=4 {
            let appearance = Appearance::parse(&format!("layout={old}\ntamanho=3\nopacidade=2"));
            assert_eq!(appearance.layout, usize::from(old == 1));
            assert_eq!(
                (appearance.size, appearance.opacity, appearance.alpha()),
                (130, 93, 237)
            );
            assert_eq!(Appearance::parse(&appearance.encode()), appearance);
        }
        let values = Appearance::parse("tamanho-pct=50\ntamanho=3\nopacidade-pct=100");
        assert_eq!(
            (values.size, values.opacity, values.scaled_dpi(96)),
            (50, 100, 48)
        );
    }

    #[test]
    fn both_layouts_keep_hardware_groups_and_performance_cards_separate() {
        for layout in 0..=1 {
            let appearance = Appearance::parse(&format!(
                "layout={layout}\nmetricas=cpu,cpu-temp,gpu,vram,gpu-hotspot,fps,frame,ram",
            ));
            let grid = appearance.grid();
            let (cx, cy, cw, ch) = grid.bounds(HardwareGroup::Cpu).unwrap();
            let (gx, gy, gw, gh) = grid.bounds(HardwareGroup::Gpu).unwrap();
            if layout == 0 {
                assert_eq!((cy, ch, cw), (gy, gh, gw));
                assert!(cx + cw < gx);
            } else {
                assert_eq!((cx, cw), (gx, gw));
                assert!(cy + ch < gy);
            }
            assert!(grid.metric_bounds(None, 0).1 > (cy + ch).max(gy + gh));
        }
    }
}
