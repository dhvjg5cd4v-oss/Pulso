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

pub const SCALES: [(&str, i32); 4] = [("85%", 85), ("100%", 100), ("115%", 115), ("130%", 130)];
pub const OPACITIES: [(&str, u8); 4] = [("70%", 179), ("85%", 217), ("93%", 237), ("100%", 255)];
pub const LAYOUTS: [&str; 5] = [
    "Cartão vertical",
    "Faixa horizontal",
    "Painel amplo",
    "Compacto",
    "Colunas CPU e GPU",
];
pub const COMPACT_LAYOUT: usize = 3;
pub const HARDWARE_LAYOUT: usize = 4;
pub const HARDWARE_HEADER_HEIGHT: i32 = 40;
pub const GRAPH_HEIGHT: i32 = 24;

pub struct Grid {
    pub columns: i32,
    pub card_width: i32,
    pub card_height: i32,
    pub gap: i32,
    pub margin: i32,
    pub top: i32,
}

pub struct HardwareColumns {
    counts: [i32; 2],
    height: i32,
    general_rows: i32,
}

impl HardwareColumns {
    pub fn bounds(&self, group: HardwareGroup, grid: &Grid) -> Option<(i32, i32, i32, i32)> {
        if self.counts[group as usize] == 0 {
            return None;
        }
        let both = self.counts.iter().all(|&count| count > 0);
        let x = grid.margin
            + if both {
                group as i32 * (grid.card_width + grid.gap)
            } else {
                0
            };
        let width = if both {
            grid.card_width
        } else {
            2 * grid.card_width + grid.gap
        };
        Some((x, grid.top, width, self.height))
    }

    pub fn general_top(&self, grid: &Grid) -> i32 {
        grid.top
            + if self.height > 0 {
                self.height + grid.gap
            } else {
                0
            }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Appearance {
    pub color: usize,
    pub group_palette: usize,
    pub font: usize,
    pub theme: usize,
    pub size: usize,
    pub opacity: usize,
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
            size: 1,
            opacity: 2,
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
        (dpi * SCALES[self.size].1 + 50) / 100
    }
    pub fn alpha(self) -> u8 {
        OPACITIES[self.opacity].1
    }
    pub fn grid(self) -> Grid {
        let mut grid = match self.layout {
            1 => Grid {
                columns: self.metrics.count().min(8) as i32,
                card_width: 150,
                card_height: 87,
                gap: 8,
                margin: 14,
                top: 40,
            },
            2 => Grid {
                columns: 3,
                card_width: 320,
                card_height: 105,
                gap: 14,
                margin: 22,
                top: if self.metrics.shows(Metric::Frame) {
                    237
                } else {
                    81
                },
            },
            COMPACT_LAYOUT => Grid {
                columns: self.metrics.count().min(2) as i32,
                card_width: 151,
                card_height: 42,
                gap: 4,
                margin: 8,
                top: 34,
            },
            HARDWARE_LAYOUT => Grid {
                columns: 2,
                card_width: 181,
                card_height: 42,
                gap: 8,
                margin: 12,
                top: 36,
            },
            _ => Grid {
                columns: 2,
                card_width: 164,
                card_height: 79,
                gap: 8,
                margin: 14,
                top: 40,
            },
        };
        if self.show_graphs {
            grid.card_height += GRAPH_HEIGHT;
        }
        grid
    }

    pub fn hardware_columns(self, grid: &Grid) -> Option<HardwareColumns> {
        if self.layout != HARDWARE_LAYOUT {
            return None;
        }
        let mut counts = [0i32; 2];
        for metric in self.metrics.visible() {
            if let Some(group) = metric.hardware_group() {
                counts[group as usize] += 1;
            }
        }
        let height = counts[0].max(counts[1]);
        let height = if height == 0 {
            0
        } else {
            HARDWARE_HEADER_HEIGHT + height * (grid.card_height + grid.gap)
        };
        let general_cards = self.metrics.count() as i32 - counts[0] - counts[1];
        Some(HardwareColumns {
            counts,
            height,
            general_rows: (general_cards + 1) / 2,
        })
    }

    pub fn dimensions(self) -> (i32, i32) {
        let grid = self.grid();
        let bottom = if let Some(columns) = self.hardware_columns(&grid) {
            if columns.general_rows == 0 {
                grid.top + columns.height
            } else {
                columns.general_top(&grid) + columns.general_rows * (grid.card_height + grid.gap)
                    - grid.gap
            }
        } else {
            let rows = (self.metrics.count() as i32 + grid.columns - 1) / grid.columns;
            grid.top + rows * (grid.card_height + grid.gap) - grid.gap
        };
        (
            2 * grid.margin + grid.columns * grid.card_width + (grid.columns - 1) * grid.gap,
            bottom + grid.margin,
        )
    }

    pub fn parse(text: &str) -> Self {
        let mut settings = Self::default();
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
                "tamanho" if index < SCALES.len() => settings.size = index,
                "opacidade" if index < OPACITIES.len() => settings.opacity = index,
                "layout" if index < LAYOUTS.len() => settings.layout = index,
                "canto" if index < preferences::CORNERS.len() => settings.corner = index,
                "low" => settings.show_low = index == 1,
                "graficos" => settings.show_graphs = index == 1,
                _ => {}
            }
        }
        settings
    }

    pub fn encode(self) -> String {
        format!(
            "cor={}\ncores-grupos={}\nfonte={}\ntema={}\ntamanho={}\nopacidade={}\nlayout={}\ncanto={}\nlow={}\ngraficos={}\nmetricas={}\n",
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
    fn columns_separate_visible_hardware_and_expand_when_one_group_is_hidden() {
        let mut appearance = Appearance::parse(
            "layout=4\ncores-grupos=2\nmetricas=cpu,cpu-temp,gpu,vram,gpu-hotspot,fps,frame,ram\n",
        );
        let grid = appearance.grid();
        let columns = appearance.hardware_columns(&grid).unwrap();
        assert_eq!(columns.counts, [3, 3]);
        assert_eq!(columns.general_rows, 1);
        let (cpu_x, top, cpu_width, height) = columns.bounds(HardwareGroup::Cpu, &grid).unwrap();
        let (gpu_x, gpu_top, gpu_width, gpu_height) =
            columns.bounds(HardwareGroup::Gpu, &grid).unwrap();
        assert_eq!((top, height, cpu_width), (gpu_top, gpu_height, gpu_width));
        assert_eq!(gpu_x - (cpu_x + cpu_width), grid.gap);
        assert!(columns.general_top(&grid) > top + height);
        assert_eq!(Appearance::parse(&appearance.encode()), appearance);
        assert_ne!(
            appearance.group_color(HardwareGroup::Cpu),
            appearance.group_color(HardwareGroup::Gpu)
        );
        appearance.metrics = Metrics::decode("gpu,vram,gpu-hotspot");
        let columns = appearance.hardware_columns(&grid).unwrap();
        assert!(columns.bounds(HardwareGroup::Cpu, &grid).is_none());
        let (x, y, width, height) = columns.bounds(HardwareGroup::Gpu, &grid).unwrap();
        assert_eq!(
            appearance.dimensions(),
            (x + width + grid.margin, y + height + grid.margin)
        );
    }
}
