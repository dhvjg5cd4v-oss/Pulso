use crate::linux::{POSITIONS, Paths, Settings, find_executable, launch_option};
use crate::linux_benchmark::{Recording, recordings};
use crate::linux_sensors::{Fan, GameProcess, Gpu, Sampler, Snapshot, Temperature, game_processes};
use crate::telemetry::{Level, heat_level};
use eframe::egui::{self, Color32, RichText};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TrySendError};
use std::time::{Duration, Instant};

const BG: Color32 = Color32::from_rgb(14, 18, 25);
const PANEL: Color32 = Color32::from_rgb(22, 28, 38);
const CARD: Color32 = Color32::from_rgb(27, 34, 45);
const TEXT: Color32 = Color32::from_rgb(236, 242, 249);
const MUTED: Color32 = Color32::from_rgb(170, 186, 204);
const MINT: Color32 = Color32::from_rgb(133, 229, 203);
const BLUE: Color32 = Color32::from_rgb(154, 205, 255);
const AMBER: Color32 = Color32::from_rgb(255, 207, 139);

pub fn run(settings: Settings, paths: Paths, demo: bool) -> Result<(), Box<dyn std::error::Error>> {
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1000.0, 680.0])
            .with_min_inner_size([700.0, 480.0])
            .with_app_id("pulso"),
        ..Default::default()
    };
    eframe::run_native(
        "Pulso",
        native,
        Box::new(move |creation| {
            let ctx = &creation.egui_ctx;
            let mut visuals = egui::Visuals::dark();
            visuals.panel_fill = BG;
            visuals.window_fill = PANEL;
            visuals.override_text_color = Some(TEXT);
            visuals.widgets.noninteractive.bg_fill = CARD;
            visuals.widgets.inactive.bg_fill = CARD;
            visuals.widgets.hovered.bg_fill = Color32::from_rgb(42, 54, 70);
            visuals.selection.bg_fill = Color32::from_rgb(32, 77, 70);
            ctx.set_visuals(visuals);
            ctx.style_mut(|style| {
                style
                    .text_styles
                    .insert(egui::TextStyle::Body, egui::FontId::proportional(15.0));
                style
                    .text_styles
                    .insert(egui::TextStyle::Button, egui::FontId::proportional(15.0));
                style.spacing.item_spacing = egui::vec2(10.0, 10.0);
                style.spacing.button_padding = egui::vec2(12.0, 7.0);
            });
            let data = if demo {
                None
            } else {
                Some(start_sampling(ctx.clone()))
            };
            Ok(Box::new(App {
                settings,
                paths,
                demo,
                data,
                latest: Snapshot::default(),
                peaks: BTreeMap::new(),
                page: Page::Sensors,
                alive_since: Instant::now(),
                notice: String::new(),
                mangohud_ready: find_executable("mangohud").is_some(),
                command: launch_option(true),
                processes: Vec::new(),
                game: None,
                game_ram: None,
                records: Vec::new(),
                native: None,
                framegen: None,
            }))
        }),
    )?;
    Ok(())
}

fn start_sampling(context: egui::Context) -> Receiver<Snapshot> {
    let (sender, receiver) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let mut sampler = Sampler::new();
        loop {
            match sender.try_send(sampler.sample()) {
                Ok(()) => context.request_repaint(),
                Err(TrySendError::Full(_)) => {}
                Err(TrySendError::Disconnected(_)) => break,
            }
            std::thread::sleep(Duration::from_millis(900));
        }
    });
    receiver
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Sensors,
    Overlay,
    Compare,
}

const GAME_RAM: &str = "RAM do jogo";

struct Capture {
    path: PathBuf,
    result: Result<Recording, String>,
}

struct App {
    settings: Settings,
    paths: Paths,
    demo: bool,
    data: Option<Receiver<Snapshot>>,
    latest: Snapshot,
    peaks: BTreeMap<(String, &'static str), f64>,
    page: Page,
    alive_since: Instant,
    notice: String,
    mangohud_ready: bool,
    command: String,
    processes: Vec<GameProcess>,
    game: Option<GameProcess>,
    game_ram: Option<f64>,
    records: Vec<PathBuf>,
    native: Option<Capture>,
    framegen: Option<Capture>,
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if self.demo {
            self.latest = demo_snapshot(self.alive_since.elapsed().as_secs_f64());
            self.update_peaks();
            ctx.request_repaint_after(Duration::from_millis(550));
        } else if let Some(sample) = self
            .data
            .as_ref()
            .and_then(|receiver| receiver.try_recv().ok())
        {
            self.latest = sample;
            self.game_ram = self.game.as_ref().and_then(GameProcess::ram_gib);
            self.update_peaks();
        }

        egui::SidePanel::left("pulso_sidebar")
            .exact_width(166.0)
            .frame(
                egui::Frame::new()
                    .fill(PANEL)
                    .inner_margin(egui::Margin::same(17)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (mark, _) =
                        ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(mark, 8.0, Color32::from_rgb(34, 65, 62));
                    let points = [
                        (5.0, 15.0),
                        (10.0, 15.0),
                        (13.0, 9.0),
                        (17.0, 21.0),
                        (20.0, 15.0),
                        (25.0, 15.0),
                    ]
                    .into_iter()
                    .map(|(x, y)| mark.min + egui::vec2(x, y))
                    .collect();
                    ui.painter()
                        .add(egui::Shape::line(points, egui::Stroke::new(1.8_f32, MINT)));
                    ui.label(RichText::new("Pulso").size(23.0).strong());
                });
                ui.add_space(19.0);
                for (page, label) in [
                    (Page::Sensors, "Sensores"),
                    (Page::Overlay, "Overlay do jogo"),
                    (Page::Compare, "FrameGen"),
                ] {
                    let selected = self.page == page;
                    if ui
                        .add_sized([132.0, 36.0], egui::Button::new(label).selected(selected))
                        .clicked()
                    {
                        self.page = page;
                        self.notice.clear();
                        self.mangohud_ready = find_executable("mangohud").is_some();
                        if page == Page::Compare {
                            self.refresh_recordings();
                        }
                    }
                }
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.label(
                        RichText::new(concat!("v", env!("CARGO_PKG_VERSION"), " · Linux"))
                            .color(MUTED)
                            .size(12.0),
                    );
                });
            });
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BG)
                    .inner_margin(egui::Margin::same(23)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| match self.page {
                    Page::Sensors => self.sensors(ui),
                    Page::Overlay => self.overlay(ui),
                    Page::Compare => self.compare(ui),
                });
            });
    }
}

impl App {
    fn persist(&mut self) {
        if let Err(error) = self.settings.save(&self.paths) {
            self.notice = format!("Não foi possível salvar os ajustes. {error}");
        } else {
            self.notice.clear();
        }
    }

    fn update_peaks(&mut self) {
        let mut record = |id: &str, rows: &[Row<'_>]| {
            for row in rows {
                if let Some(value) = row.value {
                    let peak = self
                        .peaks
                        .entry((id.to_owned(), row.label))
                        .or_insert(value);
                    *peak = peak.max(value);
                }
            }
        };
        record("cpu", &cpu_rows(&self.latest));
        record("cpu", &[Row::new(GAME_RAM, self.game_ram, 1, " GiB")]);
        for gpu in &self.latest.gpus {
            record(&gpu.pci, &gpu_rows(gpu));
        }
        for fan in &self.latest.fans {
            record(&fan.id, &[Row::new("Radiador", Some(fan.rpm), 0, " RPM")]);
        }
    }

    fn sensors(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Sensores").size(29.0).strong());
            if self.demo {
                ui.label(RichText::new("Dados simulados").color(AMBER));
            } else if self.latest.cpu_name.is_empty() {
                ui.spinner();
            }
        });
        ui.label(RichText::new("FPS e tempo de frame ficam no overlay do jogo.").color(MUTED));
        let previous = self.settings.clone();
        ui.horizontal_wrapped(|ui| {
            let gpu_label = self
                .latest
                .gpus
                .iter()
                .find(|gpu| gpu.pci == self.settings.gpu)
                .map_or(
                    if self.settings.gpu.is_empty() {
                        "GPU automática"
                    } else {
                        "GPU indisponível"
                    },
                    |gpu| gpu.name.as_str(),
                );
            egui::ComboBox::from_id_salt("pulso_gpu")
                .selected_text(gpu_label)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.settings.gpu, String::new(), "GPU automática");
                    for gpu in &self.latest.gpus {
                        ui.selectable_value(
                            &mut self.settings.gpu,
                            gpu.pci.clone(),
                            format!("{} · {}", gpu.name, gpu.pci),
                        );
                    }
                });
            ui.checkbox(&mut self.settings.show_peaks, "Picos da sessão");
            if self.settings.show_peaks && ui.button("Zerar picos").clicked() {
                self.peaks.clear();
                self.update_peaks();
            }
        });
        if !self.demo {
            self.process_picker(ui);
        }
        ui.add_space(3.0);
        let gpu = self
            .latest
            .gpus
            .iter()
            .find(|gpu| gpu.pci == self.settings.gpu)
            .or_else(|| {
                self.settings
                    .gpu
                    .is_empty()
                    .then(|| {
                        self.latest.gpus.iter().max_by(|a, b| {
                            a.usage.unwrap_or(-1.0).total_cmp(&b.usage.unwrap_or(-1.0))
                        })
                    })
                    .flatten()
            });
        let fan = self
            .latest
            .fans
            .iter()
            .find(|fan| fan.id == self.settings.cooler)
            .or_else(|| {
                self.settings
                    .cooler
                    .is_empty()
                    .then(|| self.latest.fans.iter().find(|fan| fan.radiator))
                    .flatten()
            });
        ui.columns(2, |columns| {
            sensor_card(&mut columns[0], BLUE, "CPU", &self.latest.cpu_name, |ui| {
                self.rows(ui, BLUE, "cpu", &cpu_rows(&self.latest));
                if self.game.is_some() {
                    if self.game_ram.is_some() {
                        self.rows(
                            ui,
                            BLUE,
                            "cpu",
                            &[Row::new(GAME_RAM, self.game_ram, 1, " GiB")],
                        );
                    } else {
                        ui.label(RichText::new("RAM do jogo · processo indisponível").color(MUTED));
                    }
                }
                if let Some(fan) = fan {
                    self.rows(
                        ui,
                        BLUE,
                        &fan.id,
                        &[Row::new("Radiador", Some(fan.rpm), 0, " RPM")],
                    );
                }
            });
            sensor_card(
                &mut columns[1],
                AMBER,
                "GPU",
                gpu.map_or("Sem adaptador selecionado", |gpu| &gpu.name),
                |ui| {
                    if let Some(gpu) = gpu {
                        self.rows(ui, AMBER, &gpu.pci, &gpu_rows(gpu));
                    } else {
                        ui.label(
                            RichText::new(
                                "Os sensores da GPU aparecem quando o driver fornece uma leitura.",
                            )
                            .color(MUTED),
                        );
                    }
                },
            );
        });
        if !self.latest.fans.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label("Ventoinha do radiador");
                egui::ComboBox::from_id_salt("pulso_cooler")
                    .selected_text(fan.map_or(
                        if self.settings.cooler.is_empty() {
                            "Automática"
                        } else {
                            "Sensor indisponível"
                        },
                        |fan| &fan.name,
                    ))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.settings.cooler, String::new(), "Automática");
                        for item in &self.latest.fans {
                            ui.selectable_value(
                                &mut self.settings.cooler,
                                item.id.clone(),
                                &item.name,
                            );
                        }
                    });
            });
        }
        if self.settings != previous && !self.demo {
            self.persist();
        }
        if !self.notice.is_empty() {
            ui.label(RichText::new(&self.notice).color(AMBER));
        }
    }

    fn process_picker(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("Listar processos").clicked() {
                self.processes = game_processes();
            }
            let previous = self.game.clone();
            let name = self.game.as_ref().map_or_else(
                || "Selecionar processo do jogo".to_owned(),
                |process| format!("{} · PID {}", process.name, process.pid),
            );
            egui::ComboBox::from_id_salt("pulso_game_ram")
                .selected_text(name)
                .height(260.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.game, None, "Sem processo selecionado");
                    for process in &self.processes {
                        ui.selectable_value(
                            &mut self.game,
                            Some(process.clone()),
                            format!("{} · PID {}", process.name, process.pid),
                        );
                    }
                });
            if self.game != previous {
                self.peaks.remove(&("cpu".to_owned(), GAME_RAM));
                self.game_ram = self.game.as_ref().and_then(GameProcess::ram_gib);
                self.update_peaks();
            }
        }).response.on_hover_text("A RAM do jogo mede a memória residente do processo escolhido, incluindo páginas compartilhadas.");
    }

    fn overlay(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Overlay do jogo").size(29.0).strong());
        let (status, color) = if self.mangohud_ready {
            ("MangoHud disponível", MINT)
        } else {
            ("MangoHud precisa ser instalado", AMBER)
        };
        ui.label(RichText::new(status).color(color).strong());
        if !self.mangohud_ready {
            ui.label(
                RichText::new("sudo pacman -S --needed mangohud libxkbcommon-x11").monospace(),
            );
        }
        ui.label(
            RichText::new("Steam nativa · Propriedades → Geral → Opções de inicialização")
                .color(MUTED),
        );
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(&self.command).monospace());
            if ui.button("Copiar Vulkan / Proton").clicked() {
                ui.ctx().copy_text(self.command.clone());
            }
        });
        ui.collapsing("Jogos OpenGL", |ui| {
            let command = launch_option(false);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&command).monospace());
                if ui.button("Copiar OpenGL").clicked() {
                    ui.ctx().copy_text(command);
                }
            });
        });
        ui.label(RichText::new("Shift direito + F12 mostra ou oculta o overlay. Shift esquerdo + F2 inicia ou para a gravação.").color(MUTED));
        ui.add_space(5.0);
        let previous = self.settings.clone();
        sensor_card(ui, MINT, "Exibição", "", |ui| {
            ui.horizontal(|ui| {
                ui.label("Posição");
                egui::ComboBox::from_id_salt("pulso_hud_position")
                    .selected_text(POSITIONS[self.settings.position].0)
                    .show_ui(ui, |ui| {
                        for (index, (name, _)) in POSITIONS.iter().enumerate() {
                            ui.selectable_value(&mut self.settings.position, index, *name);
                        }
                    });
            });
            ui.columns(2, |columns| {
                columns[0].checkbox(&mut self.settings.temperatures, "Temperaturas");
                columns[0].checkbox(&mut self.settings.clocks, "Frequências");
                columns[0].checkbox(&mut self.settings.power, "Potência");
                columns[0].checkbox(&mut self.settings.system_ram, "RAM do sistema");
                columns[0].checkbox(&mut self.settings.game_ram, "RAM do jogo");
                columns[1].checkbox(&mut self.settings.vram, "VRAM");
                columns[1].checkbox(&mut self.settings.fans, "Ventoinhas da GPU");
                columns[1].checkbox(&mut self.settings.graphs, "Gráficos de FPS e uso");
                columns[1].checkbox(&mut self.settings.compact, "Compacto");
            });
            ui.label(
                RichText::new(
                    "RAM indica o sistema. PMEM indica a memória residente do processo do jogo.",
                )
                .color(MUTED),
            );
        });
        if self.settings != previous && !self.demo {
            self.persist();
        }
        if ui.button("Abrir pasta de gravações").clicked() && !self.demo {
            let result = std::fs::create_dir_all(&self.paths.benchmarks).and_then(|()| {
                std::process::Command::new("xdg-open")
                    .arg(&self.paths.benchmarks)
                    .spawn()
                    .map(|mut child| {
                        std::thread::spawn(move || {
                            let _ = child.wait();
                        });
                    })
            });
            if let Err(error) = result {
                self.notice = format!("Não foi possível abrir a pasta. {error}");
            }
        }
        if !self.notice.is_empty() {
            ui.label(RichText::new(&self.notice).color(AMBER));
        }
    }

    fn refresh_recordings(&mut self) {
        self.notice.clear();
        match recordings(&self.paths.benchmarks) {
            Ok(files) => self.records = files,
            Err(error) => self.notice = format!("Não foi possível listar as gravações. {error}"),
        }
    }

    fn compare(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Comparar FrameGen").size(29.0).strong());
        ui.label("Grave a mesma cena com as mesmas configurações, primeiro sem FrameGen e depois com FrameGen. Use Shift esquerdo + F2 para iniciar e encerrar cada gravação.");
        ui.label(RichText::new("O MangoHud mede um fluxo de FPS por captura. Dependendo do jogo e do driver, a leitura pode incluir ou deixar de fora os quadros gerados.").color(MUTED));
        if ui.button("Atualizar lista de gravações").clicked() {
            self.refresh_recordings();
        }
        if !self.notice.is_empty() {
            ui.label(RichText::new(&self.notice).color(AMBER));
        } else if self.records.is_empty() {
            ui.label(RichText::new("Nenhuma gravação do MangoHud encontrada.").color(MUTED));
        }
        ui.columns(2, |columns| {
            capture_card(
                &mut columns[0],
                BLUE,
                "Sem FrameGen",
                &self.records,
                &mut self.native,
            );
            capture_card(
                &mut columns[1],
                AMBER,
                "Com FrameGen",
                &self.records,
                &mut self.framegen,
            );
        });
        if let (Some(native), Some(framegen)) = (&self.native, &self.framegen) {
            if native.path == framegen.path {
                ui.label(
                    RichText::new("Escolha uma gravação diferente em cada coluna.").color(AMBER),
                );
            } else if let (Ok(native), Ok(framegen)) = (&native.result, &framegen.result) {
                let change = (framegen.fps / native.fps - 1.0) * 100.0;
                ui.label(format!("Variação do FPS medido · {change:+.1}%").replace('.', ","));
            }
        }
    }

    fn rows(&self, ui: &mut egui::Ui, accent: Color32, id: &str, rows: &[Row<'_>]) {
        for row in rows.iter().filter(|row| row.value.is_some()) {
            ui.horizontal(|ui| {
                ui.label(RichText::new(row.label).color(MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let color = row.tone.unwrap_or(TEXT);
                    let value = reading(row.value, row.decimals, row.unit);
                    let value = if let Some(total) = row.capacity {
                        format!("{value} / {}", reading(Some(total), row.decimals, row.unit))
                    } else {
                        value
                    };
                    ui.label(RichText::new(value).strong().color(color));
                    if self.settings.show_peaks
                        && let Some(&peak) = self.peaks.get(&(id.to_owned(), row.label))
                    {
                        ui.label(
                            RichText::new(format!(
                                "Máx. {}",
                                reading(Some(peak), row.decimals, row.unit)
                            ))
                            .size(11.0)
                            .color(MUTED),
                        );
                    }
                });
            });
            if let Some(progress) = row.progress {
                ui.add(
                    egui::ProgressBar::new(progress.clamp(0.0, 1.0) as f32)
                        .desired_height(4.0)
                        .fill(accent),
                );
            }
        }
    }
}

fn capture_card(
    ui: &mut egui::Ui,
    accent: Color32,
    title: &str,
    files: &[PathBuf],
    capture: &mut Option<Capture>,
) {
    sensor_card(ui, accent, title, "FPS médio amostrado", |ui| {
        let selected = capture.as_ref().map_or_else(
            || "Escolher gravação".into(),
            |capture| recording_name(&capture.path),
        );
        egui::ComboBox::from_id_salt(title)
            .selected_text(selected)
            .width(ui.available_width())
            .truncate()
            .height(260.0)
            .show_ui(ui, |ui| {
                for path in files {
                    let selected = capture
                        .as_ref()
                        .is_some_and(|capture| &capture.path == path);
                    if ui
                        .selectable_label(selected, recording_name(path))
                        .clicked()
                    {
                        *capture = Some(Capture {
                            path: path.clone(),
                            result: Recording::open(path).map_err(|error| error.to_string()),
                        });
                    }
                }
            });
        match capture.as_ref().map(|capture| &capture.result) {
            Some(Ok(recording)) => {
                ui.label(
                    RichText::new(reading(Some(recording.fps), 1, " FPS"))
                        .size(28.0)
                        .strong(),
                );
                ui.label(RichText::new(format!("{} amostras", recording.samples)).color(MUTED));
            }
            Some(Err(error)) => {
                ui.label(RichText::new(error).color(AMBER));
            }
            None => {
                ui.label(RichText::new("—").size(28.0));
            }
        }
    });
}

fn recording_name(path: &Path) -> String {
    path.file_stem()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

fn sensor_card(
    ui: &mut egui::Ui,
    color: Color32,
    title: &str,
    subtitle: &str,
    add: impl FnOnce(&mut egui::Ui),
) {
    egui::Frame::new()
        .fill(CARD)
        .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgb(54, 67, 85)))
        .corner_radius(12)
        .inner_margin(egui::Margin::same(15))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).color(color).size(19.0).strong());
            if !subtitle.is_empty() {
                ui.label(RichText::new(subtitle).size(14.0).strong());
            }
            ui.separator();
            add(ui);
        });
}

struct Row<'a> {
    label: &'static str,
    value: Option<f64>,
    decimals: usize,
    unit: &'a str,
    progress: Option<f64>,
    capacity: Option<f64>,
    tone: Option<Color32>,
}

impl<'a> Row<'a> {
    fn new(label: &'static str, value: Option<f64>, decimals: usize, unit: &'a str) -> Self {
        Self {
            label,
            value,
            decimals,
            unit,
            progress: (unit == "%").then(|| value.map(|v| v / 100.0)).flatten(),
            capacity: None,
            tone: None,
        }
    }

    fn capacity(mut self, total: Option<f64>) -> Self {
        self.capacity = total;
        self.progress = self
            .value
            .zip(total.filter(|total| *total > 0.0))
            .map(|(value, total)| value / total);
        self
    }

    fn temperature(label: &'static str, temperature: &Temperature) -> Self {
        let mut row = Self::new(label, temperature.value, 0, " °C");
        row.tone = heat_level(temperature.value, temperature.limit).map(|level| match level {
            Level::Red => Color32::from_rgb(255, 121, 140),
            Level::Orange => Color32::from_rgb(255, 169, 101),
            Level::Yellow => Color32::from_rgb(255, 222, 121),
            Level::Green => MINT,
        });
        row
    }
}

fn cpu_rows(snapshot: &Snapshot) -> [Row<'static>; 5] {
    [
        Row::new("Uso", snapshot.cpu_usage, 0, "%"),
        Row::temperature("Temperatura", &snapshot.cpu_temperature),
        Row::new(
            "Frequência",
            snapshot.cpu_clock_mhz.map(|mhz| mhz / 1000.0),
            2,
            " GHz",
        ),
        Row::new("Potência", snapshot.cpu_watts, 1, " W"),
        Row::new("RAM do sistema", snapshot.ram_gib, 1, " GiB").capacity(snapshot.ram_total_gib),
    ]
}

fn gpu_rows(gpu: &Gpu) -> [Row<'static>; 10] {
    [
        Row::new("Uso", gpu.usage, 0, "%"),
        Row::temperature("Temperatura", &gpu.temperature),
        Row::temperature("Hotspot", &gpu.hotspot),
        Row::temperature("Temp. da VRAM", &gpu.memory_temperature),
        Row::new("Frequência", gpu.clock_mhz, 0, " MHz"),
        Row::new("Clock da VRAM", gpu.memory_clock_mhz, 0, " MHz"),
        Row::new("Potência", gpu.watts, 1, " W"),
        Row::new("VRAM", gpu.vram_gib, 1, " GiB").capacity(gpu.vram_total_gib),
        Row::new("Ventoinha", gpu.fan_rpm, 0, " RPM"),
        Row::new("Ventoinha (%)", gpu.fan_percent, 0, "%"),
    ]
}

pub fn reading(value: Option<f64>, decimals: usize, unit: &str) -> String {
    value.map_or_else(
        || "—".into(),
        |value| format!("{value:.decimals$}{unit}").replace('.', ","),
    )
}

fn demo_snapshot(seconds: f64) -> Snapshot {
    let wave = seconds.sin();
    let temp = |value, limit| Temperature {
        value: Some(value),
        limit: Some(limit),
    };
    Snapshot {
        cpu_name: "AMD Ryzen 7 7800X3D".into(),
        cpu_usage: Some(42.0 + 5.0 * wave),
        cpu_watts: Some(58.0 + 4.0 * wave),
        cpu_clock_mhz: Some(4830.0),
        cpu_temperature: temp(63.0 + wave, 89.0),
        ram_gib: Some(12.1),
        ram_total_gib: Some(32.0),
        fans: vec![Fan {
            id: "radiator".into(),
            name: "Ventoinha do radiador".into(),
            rpm: 1180.0 + 35.0 * wave,
            radiator: true,
        }],
        gpus: vec![Gpu {
            pci: "0000:03:00.0".into(),
            name: "AMD Radeon RX 7800 XT".into(),
            usage: Some(88.0 + 6.0 * wave),
            watts: Some(178.0 + 14.0 * wave),
            clock_mhz: Some(2415.0),
            memory_clock_mhz: Some(2425.0),
            vram_gib: Some(8.4),
            vram_total_gib: Some(16.0),
            temperature: temp(67.0 + wave, 100.0),
            hotspot: temp(83.0 + wave, 110.0),
            memory_temperature: temp(76.0, 105.0),
            fan_rpm: Some(1530.0),
            fan_percent: None,
        }],
    }
}
