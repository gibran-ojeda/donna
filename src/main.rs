//! La barrita de Emily.
#![windows_subsystem = "windows"]

use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2, ViewportCommand, pos2, vec2,
};
use emily::audio::Estado;
use emily::motor::{self, Aviso, Motor, Opciones, Pista};

const ANCHO: f32 = 500.0;
const ALTO: f32 = 56.0;
const ALTO_ABIERTA: f32 = 320.0;

const FONDO: Color32 = Color32::from_rgb(24, 25, 30);
const BORDE: Color32 = Color32::from_rgb(54, 56, 66);
const REALCE: Color32 = Color32::from_rgb(44, 46, 55);
const TEXTO: Color32 = Color32::from_rgb(236, 237, 242);
const TENUE: Color32 = Color32::from_rgb(150, 153, 166);
const ROJO: Color32 = Color32::from_rgb(240, 72, 80);
const VERDE: Color32 = Color32::from_rgb(76, 201, 140);
const AMBAR: Color32 = Color32::from_rgb(240, 180, 70);

fn main() -> eframe::Result {
    let opciones = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Emily")
            .with_inner_size([ANCHO, ALTO])
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_always_on_top(),
        ..Default::default()
    };
    eframe::run_native(
        "Emily",
        opciones,
        Box::new(|cc| {
            usar_segoe(&cc.egui_ctx);
            Ok(Box::new(Barra::nueva()))
        }),
    )
}

/// La letra de Windows; si no está, se queda la que trae egui.
fn usar_segoe(ctx: &egui::Context) {
    if let Ok(datos) = std::fs::read("C:/Windows/Fonts/segoeui.ttf") {
        let mut fuentes = egui::FontDefinitions::default();
        fuentes.font_data.insert("segoe".into(), Arc::new(egui::FontData::from_owned(datos)));
        fuentes.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "segoe".into());
        ctx.set_fonts(fuentes);
    }
}

enum Fase {
    Lista,
    Cargando,
    Grabando(Instant),
    Guardando,
}

struct Barra {
    fase: Fase,
    motor: Option<Motor>,
    tx: mpsc::Sender<Aviso>,
    rx: mpsc::Receiver<Aviso>,
    idioma: &'static str,
    abierta: bool,
    cerrar_al_guardar: bool,
    lineas: Vec<String>,
    parciales: [String; 2],
    niveles: [f32; 2],
    estados: [Option<Estado>; 2],
    error: Option<String>,
}

impl Barra {
    fn nueva() -> Self {
        let (tx, rx) = mpsc::channel();
        Barra {
            fase: Fase::Lista,
            motor: None,
            tx,
            rx,
            idioma: "auto",
            abierta: false,
            cerrar_al_guardar: false,
            lineas: Vec::new(),
            parciales: Default::default(),
            niveles: [0.0; 2],
            estados: [None, None],
            error: None,
        }
    }

    fn alternar(&mut self, ctx: &egui::Context) {
        match self.fase {
            Fase::Lista => {
                self.lineas.clear();
                self.error = None;
                let (tx, ctx) = (self.tx.clone(), ctx.clone());
                let opciones = Opciones {
                    idioma: self.idioma.into(),
                    wav: std::env::var("EMILY_WAV").ok(),
                    ..Opciones::por_defecto()
                };
                self.motor = Some(Motor::iniciar(opciones, move |aviso| {
                    let _ = tx.send(aviso);
                    ctx.request_repaint();
                }));
                self.fase = Fase::Cargando;
            }
            Fase::Cargando | Fase::Grabando(_) => {
                if let Some(m) = &self.motor {
                    m.detener();
                }
                self.fase = Fase::Guardando;
            }
            Fase::Guardando => {}
        }
    }

    fn atender(&mut self, ctx: &egui::Context) {
        while let Ok(aviso) = self.rx.try_recv() {
            match aviso {
                Aviso::Escuchando => {
                    if matches!(self.fase, Fase::Cargando) {
                        self.fase = Fase::Grabando(Instant::now());
                    }
                }
                Aviso::Estado(p, e) => self.estados[p as usize] = Some(e),
                Aviso::Linea(l) => self.lineas.push(l),
                Aviso::Parcial(p, t) => self.parciales[p as usize] = t,
                Aviso::Fin(r) => {
                    self.error = r.err();
                    self.fase = Fase::Lista;
                    self.motor = None;
                    self.parciales = Default::default();
                    self.estados = [None, None];
                    if self.cerrar_al_guardar {
                        if self.error.is_none() {
                            ctx.send_viewport_cmd(ViewportCommand::Close);
                        }
                        self.cerrar_al_guardar = false;
                    }
                }
            }
        }
        for p in [Pista::Compu, Pista::Microfono] {
            let nuevo = self.motor.as_ref().map_or(0.0, |m| m.nivel(p));
            let n = &mut self.niveles[p as usize];
            *n = nuevo.max(*n * 0.85);
        }
        if self.motor.is_some() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        // Si se cierra a media grabación, primero se guarda lo que falta.
        if self.motor.is_some() && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.cerrar_al_guardar = true;
            if !matches!(self.fase, Fase::Guardando) {
                self.alternar(ctx);
            }
        }
    }

    fn controles(&mut self, ui: &mut Ui, barra: Rect) {
        let y = barra.center().y;
        let ctx = ui.ctx().clone();

        let (texto, activo) = match &self.fase {
            Fase::Lista if self.error.is_some() => ("Error".to_string(), false),
            Fase::Lista => ("Emily".to_string(), false),
            Fase::Cargando => ("Cargando…".to_string(), true),
            Fase::Grabando(desde) => (reloj(desde.elapsed()), true),
            Fase::Guardando => ("Guardando…".to_string(), false),
        };

        let r = boton(
            ui,
            "grabar",
            pos2(barra.left() + 30.0, y),
            38.0,
            if activo { "Detener y guardar" } else { "Transcribir" },
        );
        ui.painter().circle_stroke(r.rect.center(), 14.0, Stroke::new(1.5, if activo { ROJO } else { TENUE }));
        if activo {
            ui.painter().rect_filled(Rect::from_center_size(r.rect.center(), Vec2::splat(10.0)), 2.5, ROJO);
        } else {
            ui.painter().circle_filled(r.rect.center(), 9.0, ROJO);
        }
        if r.clicked() {
            self.alternar(&ctx);
        }

        ui.painter().text(pos2(barra.left() + 62.0, y), Align2::LEFT_CENTER, texto, FontId::proportional(17.0), TEXTO);

        self.medidor(ui, "Compu", Pista::Compu, pos2(barra.left() + 168.0, y));
        self.medidor(ui, "Micrófono", Pista::Microfono, pos2(barra.left() + 268.0, y));
        self.boton_idioma(ui, pos2(barra.right() - 118.0, y));
        boton_carpeta(ui, pos2(barra.right() - 86.0, y));
        self.boton_texto(ui, pos2(barra.right() - 54.0, y));
        boton_cerrar(ui, pos2(barra.right() - 22.0, y));
    }

    fn boton_idioma(&mut self, ui: &mut Ui, centro: Pos2) {
        let r = boton(ui, "idioma", centro, 30.0, "Idioma: AUTO lo reconoce en cada frase");
        let libre = matches!(self.fase, Fase::Lista);
        let color = if libre { TEXTO } else { TENUE };
        let letra = FontId::proportional(12.0);
        ui.painter().text(r.rect.center(), Align2::CENTER_CENTER, self.idioma.to_uppercase(), letra, color);
        if r.clicked() && libre {
            self.idioma = match self.idioma {
                "auto" => "es",
                "es" => "en",
                _ => "auto",
            };
        }
    }

    fn boton_texto(&mut self, ui: &mut Ui, centro: Pos2) {
        let (ayuda, d) = if self.abierta { ("Ocultar texto", -2.5) } else { ("Ver texto", 2.5) };
        let r = boton(ui, "texto", centro, 30.0, ayuda);
        let c = r.rect.center();
        ui.painter().line(vec![c + vec2(-5.0, -d), c + vec2(0.0, d), c + vec2(5.0, -d)], Stroke::new(1.6, TEXTO));
        if r.clicked() {
            self.abierta = !self.abierta;
            let alto = if self.abierta { ALTO_ABIERTA } else { ALTO };
            ui.ctx().send_viewport_cmd(ViewportCommand::InnerSize(vec2(ANCHO, alto)));
        }
    }

    fn medidor(&self, ui: &mut Ui, nombre: &str, pista: Pista, izquierda: Pos2) {
        let i = pista as usize;
        let (color, detalle) = match &self.estados[i] {
            None => (TENUE, "Sin grabar".to_string()),
            Some(Estado::Escuchando { dispositivo, app: None }) => (VERDE, dispositivo.clone()),
            Some(Estado::Escuchando { dispositivo, app: Some(app) }) => {
                (VERDE, format!("{dispositivo}\nLo abrió {app}"))
            }
            Some(Estado::EnEspera) => {
                (TENUE, "En espera: se activa cuando Teams o Chrome abran el micrófono".to_string())
            }
            Some(Estado::SinCancelacionDeEco) => {
                (AMBAR, "Sin cancelación de eco: usa audífonos para no repetir la reunión".to_string())
            }
            Some(Estado::Error(e)) => (ROJO, e.clone()),
        };
        let zona = Rect::from_min_size(izquierda + vec2(-2.0, -16.0), vec2(88.0, 32.0));
        ui.interact(zona, ui.scope_id().with(("medidor", i)), Sense::hover()).on_hover_text(detalle);

        let p = ui.painter();
        p.circle_filled(izquierda + vec2(4.0, -7.0), 3.0, color);
        p.text(izquierda + vec2(12.0, -7.0), Align2::LEFT_CENTER, nombre, FontId::proportional(12.5), TENUE);
        let riel = Rect::from_min_size(izquierda + vec2(0.0, 6.0), vec2(80.0, 4.0));
        p.rect_filled(riel, 2.0, REALCE);
        // De -60 dB a 0 dB, para que la voz normal se note.
        let db = (20.0 * self.niveles[i].max(1e-6).log10() / 60.0 + 1.0).clamp(0.0, 1.0);
        p.rect_filled(Rect::from_min_size(riel.min, vec2(80.0 * db, 4.0)), 2.0, color);
    }

    fn texto(&self, ui: &mut Ui) {
        egui::ScrollArea::vertical().auto_shrink(false).stick_to_bottom(true).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 7.0;
            if let Some(e) = &self.error {
                ui.label(egui::RichText::new(format!("No se pudo transcribir: {e}")).color(ROJO).size(14.0));
            }
            for l in &self.lineas {
                ui.label(egui::RichText::new(l).color(TEXTO).size(14.0));
            }
            for (quien, t) in ["Reunión", "Yo"].iter().zip(&self.parciales).filter(|(_, t)| !t.is_empty()) {
                ui.label(egui::RichText::new(format!("{quien}: {t}")).color(TENUE).size(14.0));
            }
            if self.lineas.is_empty() && self.parciales.iter().all(String::is_empty) && self.error.is_none() {
                ui.label(egui::RichText::new("Aquí aparece la transcripción.").color(TENUE).size(14.0));
            }
        });
    }
}

impl eframe::App for Barra {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4] // para que se vean las esquinas redondeadas
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.atender(&ctx);

        let todo = ui.max_rect().shrink(1.0);
        ui.painter().rect(todo, 14.0, FONDO, Stroke::new(1.0, BORDE), egui::StrokeKind::Inside);
        let barra = Rect::from_min_size(todo.min, vec2(todo.width(), ALTO - 2.0));

        // Se arrastra desde cualquier parte libre de la barra. Va antes para quedar debajo de los botones.
        let arrastre = ui.interact(barra, ui.scope_id().with("arrastre"), Sense::drag());
        if arrastre.drag_started_by(egui::PointerButton::Primary) {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        self.controles(ui, barra);

        if self.abierta && todo.height() > ALTO + 20.0 {
            ui.painter().hline(todo.x_range().shrink(12.0), barra.bottom(), Stroke::new(1.0, BORDE));
            let zona = Rect::from_min_max(barra.left_bottom(), todo.max).shrink2(vec2(16.0, 10.0));
            let mut hijo = ui.new_child(egui::UiBuilder::new().max_rect(zona));
            self.texto(&mut hijo);
        }
    }
}

fn boton(ui: &mut Ui, id: &str, centro: Pos2, lado: f32, ayuda: &str) -> Response {
    let zona = Rect::from_center_size(centro, Vec2::splat(lado));
    let r = ui.interact(zona, ui.scope_id().with(id), Sense::click()).on_hover_text(ayuda);
    if r.hovered() {
        ui.painter().rect_filled(zona, 8.0, REALCE);
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn boton_carpeta(ui: &mut Ui, centro: Pos2) {
    let r = boton(ui, "carpeta", centro, 30.0, "Abrir transcripciones");
    icono_carpeta(ui, r.rect.center());
    if r.clicked() {
        let carpeta = motor::carpeta().join("transcripciones");
        let _ = std::fs::create_dir_all(&carpeta);
        let _ = std::process::Command::new("C:/Windows/explorer.exe").arg(carpeta).spawn();
    }
}

fn boton_cerrar(ui: &mut Ui, centro: Pos2) {
    let r = boton(ui, "cerrar", centro, 30.0, "Cerrar");
    let c = r.rect.center();
    for s in [-1.0, 1.0] {
        ui.painter().line_segment([c + vec2(-4.5, -4.5 * s), c + vec2(4.5, 4.5 * s)], Stroke::new(1.6, TEXTO));
    }
    if r.clicked() {
        ui.ctx().send_viewport_cmd(ViewportCommand::Close);
    }
}

fn icono_carpeta(ui: &Ui, c: Pos2) {
    let puntos = [(-7.0, -5.0), (-2.0, -5.0), (0.0, -3.0), (7.0, -3.0), (7.0, 5.5), (-7.0, 5.5)];
    ui.painter()
        .add(egui::Shape::closed_line(puntos.iter().map(|&(x, y)| c + vec2(x, y)).collect(), Stroke::new(1.5, TEXTO)));
}

fn reloj(t: Duration) -> String {
    let s = t.as_secs();
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}
