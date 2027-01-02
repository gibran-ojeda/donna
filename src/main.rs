//! La barrita de Donna.
#![windows_subsystem = "windows"]

use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use donna::ajustes::Ajustes;
use donna::audio::Estado;
use donna::mcp::invitacion;
use donna::motor::{Aviso, Motor, Opciones, Pista, Problema};
use donna::transcribir::Quien;
use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2, ViewportCommand, pos2, vec2,
};

const ANCHO: f32 = 532.0;
const ALTO: f32 = 56.0;
const ALTO_ABIERTA: f32 = 320.0;
const ALTO_AJUSTES: f32 = 300.0;

const FONDO: Color32 = Color32::from_rgb(24, 25, 30);
const BORDE: Color32 = Color32::from_rgb(54, 56, 66);
const REALCE: Color32 = Color32::from_rgb(44, 46, 55);
const TEXTO: Color32 = Color32::from_rgb(236, 237, 242);
const TENUE: Color32 = Color32::from_rgb(150, 153, 166);
const ROJO: Color32 = Color32::from_rgb(240, 72, 80);
const VERDE: Color32 = Color32::from_rgb(76, 201, 140);
const AMBAR: Color32 = Color32::from_rgb(240, 180, 70);

fn main() -> eframe::Result {
    // Para la ventana y la barra de tareas; el del archivo .exe lo pone build.rs.
    let icono = eframe::icon_data::from_png_bytes(include_bytes!("../icono/donna.png")).unwrap_or_default();
    let opciones = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Donna")
            .with_icon(icono)
            .with_inner_size([ANCHO, ALTO])
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_always_on_top(),
        ..Default::default()
    };
    eframe::run_native(
        "Donna",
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

/// Lo que se ve debajo de la barra.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Panel {
    Nada,
    Texto,
    Ajustes,
    /// La primera vez: dónde guardar.
    Bienvenida,
}

struct Barra {
    ajustes: Ajustes,
    /// Llega la carpeta que se elija en la ventana de Windows, o `None` si se cancela.
    eligiendo: Option<mpsc::Receiver<Option<PathBuf>>>,
    fase: Fase,
    motor: Option<Motor>,
    tx: mpsc::Sender<Aviso>,
    rx: mpsc::Receiver<Aviso>,
    idioma: &'static str,
    panel: Panel,
    cerrar_al_guardar: bool,
    /// Cuándo se copió el mensaje para el agente, y si se pudo.
    copiado: Option<(Instant, bool)>,
    lineas: Vec<String>,
    parciales: [String; 2],
    niveles: [f32; 2],
    estados: [Option<Estado>; 2],
    problemas: [Option<Problema>; 2],
    error: Option<String>,
}

impl Barra {
    fn nueva() -> Self {
        let (tx, rx) = mpsc::channel();
        Barra {
            ajustes: Ajustes::cargar(),
            eligiendo: None,
            fase: Fase::Lista,
            motor: None,
            tx,
            rx,
            idioma: "auto",
            panel: Panel::Nada,
            cerrar_al_guardar: false,
            copiado: None,
            lineas: Vec::new(),
            parciales: Default::default(),
            niveles: [0.0; 2],
            estados: [None, None],
            problemas: [None; 2],
            error: None,
        }
    }

    fn alternar(&mut self, ctx: &egui::Context) {
        match self.fase {
            Fase::Lista if self.ajustes.carpeta.is_none() => self.mostrar(ctx, Panel::Bienvenida),
            Fase::Lista => {
                self.lineas.clear();
                self.error = None;
                let (tx, ctx) = (self.tx.clone(), ctx.clone());
                let opciones = Opciones {
                    idioma: self.idioma.into(),
                    wav: std::env::var("DONNA_WAV").ok(),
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
                Aviso::Problema(p, problema) => self.problemas[p as usize] = problema,
                Aviso::Linea(l) => self.lineas.push(l),
                Aviso::Parcial(p, t) => self.parciales[p as usize] = t,
                Aviso::Fin(r) => {
                    self.error = r.err();
                    self.fase = Fase::Lista;
                    self.motor = None;
                    self.parciales = Default::default();
                    self.estados = [None, None];
                    self.problemas = [None; 2];
                    if self.error.is_some() {
                        self.mostrar(ctx, Panel::Texto);
                    }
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
        self.recibir_carpeta(ctx);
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
            Fase::Lista => ("Donna".to_string(), false),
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
        self.boton_idioma(ui, pos2(barra.right() - 150.0, y));
        self.boton_carpeta(ui, pos2(barra.right() - 118.0, y));
        self.boton_ajustes(ui, pos2(barra.right() - 86.0, y));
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
        let (ayuda, d) = if self.panel == Panel::Texto { ("Ocultar texto", -2.5) } else { ("Ver texto", 2.5) };
        let r = boton(ui, "texto", centro, 30.0, ayuda);
        let c = r.rect.center();
        ui.painter().line(vec![c + vec2(-5.0, -d), c + vec2(0.0, d), c + vec2(5.0, -d)], Stroke::new(1.6, TEXTO));
        if r.clicked() {
            self.alternar_panel(ui.ctx(), Panel::Texto);
        }
    }

    fn boton_ajustes(&mut self, ui: &mut Ui, centro: Pos2) {
        let r = boton(ui, "ajustes", centro, 30.0, "Ajustes");
        let (c, p) = (r.rect.center(), ui.painter());
        for (y, perilla) in [(-4.0, 3.0), (4.0, -3.0)] {
            p.line_segment([c + vec2(-7.0, y), c + vec2(7.0, y)], Stroke::new(1.5, TEXTO));
            p.circle(c + vec2(perilla, y), 2.6, FONDO, Stroke::new(1.5, TEXTO));
        }
        if r.clicked() {
            self.alternar_panel(ui.ctx(), Panel::Ajustes);
        }
    }

    fn boton_carpeta(&self, ui: &mut Ui, centro: Pos2) {
        let carpeta = self.ajustes.transcripciones();
        let r = boton(ui, "carpeta", centro, 30.0, &format!("Abrir transcripciones\n{}", carpeta.display()));
        icono_carpeta(ui, r.rect.center());
        if r.clicked() {
            let _ = std::fs::create_dir_all(&carpeta);
            let _ = std::process::Command::new("C:/Windows/explorer.exe").arg(carpeta).spawn();
        }
    }

    fn alternar_panel(&mut self, ctx: &egui::Context, panel: Panel) {
        self.mostrar(ctx, if self.panel == panel { Panel::Nada } else { panel });
    }

    fn mostrar(&mut self, ctx: &egui::Context, panel: Panel) {
        self.panel = panel;
        let alto = match panel {
            Panel::Nada => ALTO,
            Panel::Texto => ALTO_ABIERTA,
            Panel::Ajustes | Panel::Bienvenida => ALTO_AJUSTES,
        };
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(ANCHO, alto)));
    }

    fn guardar_ajustes(&mut self) {
        if let Err(e) = self.ajustes.guardar() {
            self.error = Some(format!("no se guardaron los ajustes: {e}"));
        }
    }

    /// Abre la ventana de Windows para elegir carpeta. Va en otro hilo para no congelar la barra.
    fn elegir_carpeta(&mut self, ctx: &egui::Context, ventana: &eframe::Frame) {
        if self.eligiendo.is_some() {
            return;
        }
        let dialogo = rfd::FileDialog::new()
            .set_title("Dónde guardar las transcripciones")
            .set_directory(self.ajustes.transcripciones())
            .set_parent(ventana);
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(dialogo.pick_folder());
            ctx.request_repaint();
        });
        self.eligiendo = Some(rx);
    }

    fn recibir_carpeta(&mut self, ctx: &egui::Context) {
        let Some(elegida) = self.eligiendo.as_ref().and_then(|rx| rx.try_recv().ok()) else { return };
        self.eligiendo = None;
        if let Some(carpeta) = elegida {
            self.usar_carpeta(ctx, carpeta);
        }
    }

    fn usar_carpeta(&mut self, ctx: &egui::Context, carpeta: PathBuf) {
        self.ajustes.carpeta = Some(carpeta);
        self.guardar_ajustes();
        if self.panel == Panel::Bienvenida {
            // Venía de presionar el botón rojo.
            self.mostrar(ctx, Panel::Texto);
            self.alternar(ctx);
        }
    }

    fn panel_bienvenida(&mut self, ui: &mut Ui, ventana: &eframe::Frame) {
        ui.spacing_mut().item_spacing.y = 8.0;
        ui.label(egui::RichText::new("¿Dónde guardo tus transcripciones?").color(TEXTO).size(16.0));
        let sugerida = self.ajustes.transcripciones();
        ui.label(egui::RichText::new(sugerida.display().to_string()).color(TENUE).size(13.0));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if opcion(ui, "Usar esta carpeta", true).clicked() {
                let ctx = ui.ctx().clone();
                self.usar_carpeta(&ctx, sugerida);
            }
            if opcion(ui, "Elegir otra…", false).clicked() {
                self.elegir_carpeta(ui.ctx(), ventana);
            }
        });
        ui.label(egui::RichText::new("La puedes cambiar después, en Ajustes.").color(TENUE).size(12.5));
    }

    fn panel_ajustes(&mut self, ui: &mut Ui, ventana: &eframe::Frame) {
        ui.spacing_mut().item_spacing.y = 7.0;
        ui.label(egui::RichText::new("Micrófono").color(TEXTO).size(14.0));
        let antes = self.ajustes.microfono_abierto;
        ui.horizontal(|ui| {
            if opcion(ui, "En reuniones", !antes).clicked() {
                self.ajustes.microfono_abierto = false;
            }
            if opcion(ui, "Siempre abierto", antes).clicked() {
                self.ajustes.microfono_abierto = true;
            }
        });
        let abierto = self.ajustes.microfono_abierto;
        if abierto != antes {
            if let Some(m) = &self.motor {
                m.abrir_microfono(abierto);
            }
            self.guardar_ajustes();
        }
        let detalle = if abierto {
            "Escucha siempre que transcribes y separa las voces: Persona 1, Persona 2…"
        } else {
            "Escucha solo cuando Teams o Chrome abren el micrófono, y te anota como \"Yo\"."
        };
        ui.label(egui::RichText::new(detalle).color(TENUE).size(12.5));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Transcripciones").color(TEXTO).size(14.0));
            if opcion(ui, "Cambiar…", false).clicked() {
                self.elegir_carpeta(ui.ctx(), ventana);
            }
        });
        let carpeta = self.ajustes.transcripciones().display().to_string();
        ui.add(egui::Label::new(egui::RichText::new(&carpeta).color(TENUE).size(12.5)).truncate())
            .on_hover_text(carpeta);
        ui.add_space(6.0);
        self.conectar_agente(ui);
        if let Some(e) = &self.error {
            ui.label(egui::RichText::new(e).color(ROJO).size(12.5));
        }
    }

    /// Copia el mensaje con el que un agente se conecta solo.
    fn conectar_agente(&mut self, ui: &mut Ui) {
        let reciente = self.copiado.filter(|(t, _)| t.elapsed() < Duration::from_secs(4));
        let texto = match reciente {
            None => "Copiar mensaje",
            Some((_, true)) => "Copiado",
            Some((_, false)) => "No se pudo, intenta otra vez",
        };
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Tu agente de IA").color(TEXTO).size(14.0));
            if opcion(ui, texto, reciente.is_some()).clicked() {
                let programa = std::env::current_exe().unwrap_or_default().with_file_name("donna-mcp.exe");
                // No se usa el de egui: sin su extensión `clipboard` solo copia dentro de Donna, y no avisa si falla.
                let copiado = donna::copiar(&invitacion(&programa));
                ui.ctx().request_repaint_after(Duration::from_secs(4));
                self.copiado = Some((Instant::now(), copiado));
            }
        });
        let detalle = "Pégaselo a Claude, ChatGPT o Codex, y se conecta a Donna.";
        ui.label(egui::RichText::new(detalle).color(TENUE).size(12.5));
    }

    /// De quién es lo que se oye en el micrófono.
    fn microfono(&self) -> Quien {
        if self.ajustes.microfono_abierto { Quien::Cuarto } else { Quien::Yo }
    }

    fn medidor(&self, ui: &mut Ui, nombre: &str, pista: Pista, izquierda: Pos2) {
        let i = pista as usize;
        let problema = self.problemas[i].map(explicar);
        let nombre = problema.map_or(nombre, |(corto, _)| corto);
        let (color, detalle) = match &self.estados[i] {
            _ if let Some((_, largo)) = problema => (AMBAR, largo.to_string()),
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
        p.text(
            izquierda + vec2(12.0, -7.0),
            Align2::LEFT_CENTER,
            nombre,
            FontId::proportional(12.5),
            if problema.is_some() { AMBAR } else { TENUE },
        );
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
            for (quien, t) in [Quien::Reunion.nombre(), self.microfono().nombre()]
                .iter()
                .zip(&self.parciales)
                .filter(|(_, t)| !t.is_empty())
            {
                ui.label(egui::RichText::new(format!("{quien}: {t}")).color(TENUE).size(14.0));
            }
            for (_, largo) in self.problemas.iter().flatten().copied().map(explicar) {
                ui.label(egui::RichText::new(largo).color(AMBAR).size(14.0));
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

    fn ui(&mut self, ui: &mut Ui, ventana: &mut eframe::Frame) {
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

        if self.panel != Panel::Nada && todo.height() > ALTO + 20.0 {
            ui.painter().hline(todo.x_range().shrink(12.0), barra.bottom(), Stroke::new(1.0, BORDE));
            let zona = Rect::from_min_max(barra.left_bottom(), todo.max).shrink2(vec2(16.0, 10.0));
            let mut hijo = ui.new_child(egui::UiBuilder::new().max_rect(zona));
            match self.panel {
                Panel::Nada => {}
                Panel::Texto => self.texto(&mut hijo),
                Panel::Ajustes => self.panel_ajustes(&mut hijo, ventana),
                Panel::Bienvenida => self.panel_bienvenida(&mut hijo, ventana),
            }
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

/// Botón con texto; `elegida` lo resalta.
fn opcion(ui: &mut Ui, texto: &str, elegida: bool) -> Response {
    let (fondo, borde, color) = if elegida { (REALCE, TENUE, TEXTO) } else { (FONDO, BORDE, TENUE) };
    let boton = egui::Button::new(egui::RichText::new(texto).color(color).size(13.0))
        .fill(fondo)
        .stroke(Stroke::new(1.0, borde))
        .corner_radius(8.0)
        .min_size(vec2(0.0, 28.0));
    ui.add(boton).on_hover_cursor(egui::CursorIcon::PointingHand)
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

/// El problema en una o dos palabras, para la barra, y qué hacer.
fn explicar(problema: Problema) -> (&'static str, &'static str) {
    match problema {
        Problema::SinTexto => (
            "Sin texto",
            "Oigo voz, pero no logro escribirla. Prueba a elegir ES o EN en lugar de AUTO, o a acercarte.",
        ),
        Problema::Atraso => {
            ("Atrasado", "La compu no alcanza a escribir al paso de la voz. No se pierde nada: se pone al corriente.")
        }
    }
}

fn reloj(t: Duration) -> String {
    let s = t.as_secs();
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}
