//! Entwicklungspipeline auf der Grafikkarte (wgpu: Vulkan, DirectX 12, Metal).
//!
//! Dieselben Stufen wie [`crate::pipeline`], als Compute-Shader
//! (`pipeline.wgsl`). Nur die Formen der Maskenebenen werden weiter auf der CPU
//! berechnet – zwischengespeichert, sodass das beim Ziehen eines Reglers nicht
//! erneut passiert.
//!
//! Die CPU-Pipeline bleibt die Referenz: Kann die GPU ein Bild nicht rechnen
//! (kein passendes Gerät, zu wenig Grafikspeicher, Treiberfehler), fällt
//! [`crate::pipeline::render_auto`] stillschweigend auf die CPU zurück.

mod buffers;
mod shader;

pub(crate) use buffers::{ImageKey, image_key};

use crate::LockExt;
use crate::geometry;
use crate::image_f32::ImageF32;
use crate::masks;
use crate::params::DevelopParams;
use crate::pipeline::{
    BASE_MAP, DEHAZE_MAP, DETAIL_MAP, RenderOptions, Tone, base_look, white_balance,
};
use crate::relight::GeoMap;
use crate::source::{Source, SourceKind};
use buffers::{
    Bufs, ImgBuf, KEEP_LARGE_MAX, MAP_CAP, State, UPLOAD_BLOCK, evict_oldest, lock_or_reset,
    par_scoped, storage, touch,
};
use serde::Serialize;
use shader::{F_BASE, F_DENOISE, F_DETAIL, F_PACK, F_RAW, F_RELIGHT, F_WARP, shader_source};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use wgpu::Buffer;

// --- Öffentliche Schnittstelle ---------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuInfo {
    /// Name laut Treiber, z. B. „AMD Radeon RX 7900 XTX (RADV NAVI31)“
    pub name: String,
    /// Grafikschnittstelle: Vulkan, DirectX 12, Metal
    pub backend: String,
    /// discrete, integrated, virtual, software, other
    pub kind: String,
    pub driver: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuStatus {
    /// Bildbearbeitung auf der GPU ist eingeschaltet
    pub enabled: bool,
    /// `None`: Erkennung läuft noch
    pub available: Option<bool>,
    pub info: Option<GpuInfo>,
    /// Warum keine GPU genutzt wird bzw. letzter Fehler beim Rechnen
    pub error: Option<String>,
}

static GPU: OnceLock<Result<Gpu, String>> = OnceLock::new();
static ENABLED: AtomicBool = AtomicBool::new(false);
static LAST_ERROR: Mutex<Option<String>> = Mutex::new(None);

/// Sucht und öffnet die Grafikkarte (einmal pro Prozess, blockiert ~0,1–1 s).
/// Reine Software-Renderer werden abgelehnt – die CPU-Pipeline ist schneller.
/// `LUMENKORN_GPU_SOFTWARE=1` erlaubt sie trotzdem (für Tests).
pub fn init() -> Result<&'static Gpu, String> {
    GPU.get_or_init(|| {
        let allow_sw = std::env::var("LUMENKORN_GPU_SOFTWARE").is_ok_and(|v| v == "1");
        let r = Gpu::new(allow_sw);
        match &r {
            Ok(g) => log::info!(
                "GPU für die Bildbearbeitung: {} ({})",
                g.info.name,
                g.info.backend
            ),
            Err(e) => log::info!("Keine GPU für die Bildbearbeitung: {e}"),
        }
        r
    })
    .as_ref()
    .map_err(Clone::clone)
}

pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::SeqCst);
    crate::pipeline::reset_gpu_failures();
    if !on {
        // Ausgeschaltet: Grafikspeicher zurückgeben
        trim();
    }
    *LAST_ERROR.locked() = None;
}

pub fn status() -> GpuStatus {
    let g = GPU.get();
    GpuStatus {
        enabled: ENABLED.load(Ordering::SeqCst),
        available: g.map(|r| r.is_ok()),
        info: g.and_then(|r| r.as_ref().ok()).map(|g| g.info.clone()),
        error: LAST_ERROR
            .locked()
            .clone()
            .or_else(|| g.and_then(|r| r.as_ref().err().cloned())),
    }
}

/// Gibt die zwischengespeicherten GPU-Puffer frei (Bildpuffer, Masken).
/// Geräte und Shader bleiben – das nächste Rendern legt die Puffer neu an.
pub(crate) fn trim() {
    if let Some(Ok(g)) = GPU.get() {
        let mut st = g.lock_state();
        st.sets.clear();
        st.alphas.clear();
        st.geo = None;
        st.lights = None;
        st.shadows = None;
    }
}

/// Nur die großen Puffer freigeben (nach einem Export) – die der Vorschau
/// bleiben, damit das Weiterbearbeiten nicht neu hochladen muss.
pub(crate) fn trim_large() {
    if let Some(Ok(g)) = GPU.get() {
        let mut st = g.lock_state();
        st.sets.retain(|s| s.cap <= crate::LARGE_PIXELS);
        st.alphas.retain(|(a, _)| a.len() <= crate::LARGE_PIXELS);
    }
}

/// Die GPU, falls eingeschaltet und bereit. Wartet nie auf die Erkennung.
pub(crate) fn active() -> Option<&'static Gpu> {
    if !ENABLED.load(Ordering::Relaxed) {
        return None;
    }
    GPU.get()?.as_ref().ok()
}

pub(crate) fn note_error(e: &str) {
    log::warn!("GPU-Bildbearbeitung fehlgeschlagen, rechne auf der CPU: {e}");
    *LAST_ERROR.locked() = Some(e.to_string());
}

/// Ergebnis eines GPU-Durchlaufs.
pub enum Rendered {
    Float(ImageF32),
    Rgb8(image::RgbImage),
}

// --- Parameter je Durchlauf (muss zu `struct U` im Shader passen) ---------------

#[repr(C)]
#[derive(Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
struct U {
    w: u32,
    h: u32,
    mw: u32,
    mh: u32,
    dw: u32,
    dh: u32,
    radius: u32,
    flags: u32,
    wb_r: f32,
    wb_g: f32,
    wb_b: f32,
    gain: f32,
    denoise: f32,
    fx: f32,
    fy: f32,
    amount: f32,
    blacks: f32,
    whites: f32,
    shadows: f32,
    highlights: f32,
    contrast: f32,
    clarity: f32,
    sat: f32,
    vib: f32,
    out_w: u32,
    out_h: u32,
    rot: u32,
    flip: u32,
    ow: u32,
    oh: u32,
    crop_x: u32,
    crop_y: u32,
    /// Neubelichtung (nur `prep`): vorhandenes Licht, Brennweite, Zahl der
    /// Lampen; Größe der Oberflächenkarte in `mw`/`mh`
    rl_amb: f32,
    rl_focal: f32,
    rl_n: u32,
    /// Dehaze −1…1, Dunsthelligkeit und Aufhellung (`pipeline::Haze`)
    dehaze: f32,
    haze: f32,
    haze_lift: f32,
    /// Modus der RGB-Kurve (`curve::MODE_*`)
    curve_mode: u32,
    _p3: f32,
    /// HSL je Farbbereich: [0..2) Farbton, [2..4) Sättigung, [4..6) Luminanz
    hsl: [[f32; 4]; 6],
    /// Color Grading (`pipeline::GradeVals`): Tiefen, Mitten, Lichter, Global
    grade: [[f32; 4]; 4],
    /// Grenze, Übergangsbreite, ungenutzt
    grade_pw: [f32; 4],
    /// Geraderichten und Perspektive (`geometry::Warp::m`), je Zeile xyz
    warp: [[f32; 4]; 3],
    /// Weißabgleich des ganzen Bildes (`pipeline::global_white_balance`), je
    /// Zeile xyz – nur für `prep`; lokale Masken nutzen `wb_r/g/b`
    wbm: [[f32; 4]; 3],
}

#[derive(Clone, Copy)]
enum P {
    Prep,
    Luma,
    MapDown,
    BlurH,
    BlurV,
    Tone,
    Color,
    LocalWb,
    Blend,
    Sharpen,
    Overlay,
    Geom,
    Hsl,
    Dark,
    Dehaze,
    Grade,
    Mono,
    Curve,
}

impl P {
    const ALL: [P; 18] = [
        P::Prep,
        P::Luma,
        P::MapDown,
        P::BlurH,
        P::BlurV,
        P::Tone,
        P::Color,
        P::LocalWb,
        P::Blend,
        P::Sharpen,
        P::Overlay,
        P::Geom,
        P::Hsl,
        P::Dark,
        P::Dehaze,
        P::Grade,
        P::Mono,
        P::Curve,
    ];

    const fn entry_point(self) -> &'static str {
        match self {
            P::Prep => "prep",
            P::Luma => "luma_pass",
            P::MapDown => "map_down",
            P::BlurH => "blur_h",
            P::BlurV => "blur_v",
            P::Tone => "tone",
            P::Color => "color",
            P::LocalWb => "local_wb",
            P::Blend => "blend",
            P::Sharpen => "sharpen",
            P::Overlay => "overlay",
            P::Geom => "geom",
            P::Hsl => "hsl",
            P::Dark => "dark_pass",
            P::Dehaze => "dehaze_pass",
            P::Grade => "grade",
            P::Mono => "mono",
            P::Curve => "curve",
        }
    }
}

/// Zuordnung der Puffer zu den Bindungen 1–8 des Shaders.
#[derive(Default, Clone, Copy)]
struct Binds<'a> {
    ina: Option<&'a Buffer>,
    inb: Option<&'a Buffer>,
    outa: Option<&'a Buffer>,
    fa: Option<&'a Buffer>,
    fb: Option<&'a Buffer>,
    fc: Option<&'a Buffer>,
    fo: Option<&'a Buffer>,
    packed: Option<&'a Buffer>,
}

#[allow(clippy::large_enum_variant)] // wenige Dutzend pro Bild, Boxen lohnt nicht
enum Op<'a> {
    Run {
        p: P,
        u: U,
        b: Binds<'a>,
        groups: [u32; 3],
    },
    Copy {
        from: &'a Buffer,
        to: &'a Buffer,
        size: u64,
    },
}

fn img2d(w: usize, h: usize) -> [u32; 3] {
    [w.div_ceil(16) as u32, h.div_ceil(16) as u32, 1]
}

fn lines(n: usize) -> [u32; 3] {
    [n.div_ceil(64) as u32, 1, 1]
}

// --- Gerät und Puffer --------------------------------------------------------------

pub struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pub info: GpuInfo,
    layout: wgpu::BindGroupLayout,
    pipes: Vec<wgpu::ComputePipeline>,
    /// Ersatzpuffer für ungenutzte Bindungen (je Bindung einer)
    dummies: Vec<Buffer>,
    max_binding: u64,
    uniform_stride: u64,
    state: Mutex<State>,
}

impl Gpu {
    fn new(allow_software: bool) -> Result<Gpu, String> {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = wgpu::Backends::from_env().unwrap_or(wgpu::Backends::PRIMARY);
        let instance = wgpu::Instance::new(desc);
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .map_err(|e| crate::tr!("keine Grafikkarte gefunden ({e})", "no GPU found ({e})"))?;
        let ai = adapter.get_info();
        if ai.device_type == wgpu::DeviceType::Cpu && !allow_software {
            return Err(crate::tr!(
                "nur Software-Rendering verfügbar ({}) – die CPU-Pipeline ist schneller",
                "only software rendering available ({}) – the CPU pipeline is faster",
                ai.name
            ));
        }
        let al = adapter.limits();
        let limits = wgpu::Limits {
            max_storage_buffer_binding_size: al.max_storage_buffer_binding_size,
            max_buffer_size: al.max_buffer_size,
            ..wgpu::Limits::default()
        };
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("lumenkorn"),
            required_limits: limits.clone(),
            ..Default::default()
        }))
        .map_err(|e| crate::tr!("Grafikkarte nicht nutzbar ({e})", "GPU not usable ({e})"))?;
        // Fehler nie als Absturz: sie werden über Fehlerbereiche abgefangen.
        device.on_uncaptured_error(Arc::new(|e| log::error!("wgpu: {e}")));

        let info = GpuInfo {
            name: ai.name.clone(),
            backend: match ai.backend {
                wgpu::Backend::Vulkan => "Vulkan".into(),
                wgpu::Backend::Dx12 => "DirectX 12".into(),
                wgpu::Backend::Metal => "Metal".into(),
                b => format!("{b:?}"),
            },
            kind: match ai.device_type {
                wgpu::DeviceType::DiscreteGpu => "discrete",
                wgpu::DeviceType::IntegratedGpu => "integrated",
                wgpu::DeviceType::VirtualGpu => "virtual",
                wgpu::DeviceType::Cpu => "software",
                wgpu::DeviceType::Other => "other",
            }
            .into(),
            driver: format!("{} {}", ai.driver, ai.driver_info)
                .trim()
                .to_string(),
        };

        // Übersetzungsfehler des Treibers (z. B. FXC unter DirectX 12) sind
        // „intern“, keine Validierungsfehler – beide abfangen, sonst ist die
        // Pipeline erst beim ersten Bild ungültig.
        let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("pipeline.wgsl"),
            source: wgpu::ShaderSource::Wgsl(shader_source().into()),
        });
        let storage_entry = |binding: u32, read_only: bool| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let mut entries = vec![wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: true,
                min_binding_size: std::num::NonZeroU64::new(std::mem::size_of::<U>() as u64),
            },
            count: None,
        }];
        for (b, ro) in [
            (1, true),
            (2, true),
            (3, false),
            (4, true),
            (5, true),
            (6, true),
            (7, false),
            (8, false),
        ] {
            entries.push(storage_entry(b, ro));
        }
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lumenkorn"),
            entries: &entries,
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("lumenkorn"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipes = P::ALL
            .iter()
            .map(|p| {
                let ep = p.entry_point();
                device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some(ep),
                    layout: Some(&pl),
                    module: &module,
                    entry_point: Some(ep),
                    compilation_options: Default::default(),
                    cache: None,
                })
            })
            .collect();
        let errors = [scope.pop(), internal.pop()].map(pollster::block_on);
        if let Some(e) = errors.into_iter().flatten().next() {
            return Err(crate::tr!(
                "Shader nicht übersetzbar: {e}",
                "Shader failed to compile: {e}"
            ));
        }
        let dummies = (1..=8)
            .map(|i| storage(&device, &format!("leer{i}"), 16))
            .collect();
        let maps = [
            storage(&device, "karte-grob", (MAP_CAP * 4) as u64),
            storage(&device, "karte-fein", (MAP_CAP * 4) as u64),
            storage(&device, "karte-tmp", (MAP_CAP * 4) as u64),
        ];
        let align = device.limits().min_uniform_buffer_offset_alignment as u64;
        let uniform_stride = (std::mem::size_of::<U>() as u64).next_multiple_of(align);
        let max_binding = limits
            .max_storage_buffer_binding_size
            .min(limits.max_buffer_size);
        Ok(Gpu {
            device,
            queue,
            info,
            layout,
            pipes,
            dummies,
            max_binding,
            uniform_stride,
            state: Mutex::new(State {
                sets: Vec::new(),
                maps,
                uniform: None,
                alphas: Vec::new(),
                curve: None,
                geo: None,
                lights: None,
                shadows: None,
                tick: 0,
            }),
        })
    }

    /// Passt ein Bild mit `n` Pixeln in einen Puffer?
    pub fn fits(&self, n: usize) -> bool {
        (n as u64) * 16 <= self.max_binding
    }
}

impl Gpu {
    fn lock_state(&self) -> std::sync::MutexGuard<'_, State> {
        lock_or_reset(&self.state, State::reset)
    }

    /// Lädt ein Bild als RGBA-f32 hoch – in Blöcken statt über eine volle
    /// RGBA-Kopie (16 B/Pixel, bei 60 MP 960 MB nur für das Hochladen).
    /// Nach jedem Block wird abgeschickt, damit wgpu nicht alle
    /// Zwischenpuffer bis zum nächsten Rendern festhält.
    fn upload_rgba(&self, buf: &Buffer, img: &ImageF32) {
        let mut block = vec![[0f32; 4]; img.data.len().min(UPLOAD_BLOCK)];
        for (b, chunk) in img.data.chunks(UPLOAD_BLOCK).enumerate() {
            let out = &mut block[..chunk.len()];
            par_scoped(out, 1, chunk, 1, |o, i| {
                for (o, p) in o.iter_mut().zip(i) {
                    *o = [p[0], p[1], p[2], 1.0];
                }
            });
            self.queue.write_buffer(
                buf,
                (b * UPLOAD_BLOCK * 16) as u64,
                bytemuck::cast_slice(out),
            );
            self.queue.submit([]);
        }
    }
}

struct Ctx<'a> {
    ops: Vec<Op<'a>>,
    w: usize,
    h: usize,
    y: &'a Buffer,
    maps: &'a [Buffer; 3],
}

impl<'a> Ctx<'a> {
    fn run(&mut self, p: P, u: U, b: Binds<'a>, groups: [u32; 3]) {
        self.ops.push(Op::Run { p, u, b, groups });
    }

    fn base_u(&self) -> U {
        U {
            w: self.w as u32,
            h: self.h as u32,
            ..Default::default()
        }
    }

    /// Weichgezeichnete Helligkeitskarte wie `LumaMap::build` in `dst`.
    fn build_map(&mut self, dst: &'a Buffer, long_edge: usize, radius: usize) -> (u32, u32) {
        let (w, h) = (self.w, self.h);
        let scale = (long_edge as f32 / w.max(h) as f32).min(1.0);
        let mw = ((w as f32 * scale).round() as usize).max(1);
        let mh = ((h as f32 * scale).round() as usize).max(1);
        let tmp = &self.maps[2];
        let u = U {
            mw: mw as u32,
            mh: mh as u32,
            fx: w as f32 / mw as f32,
            fy: h as f32 / mh as f32,
            radius: radius as u32,
            ..self.base_u()
        };
        let y = self.y;
        self.run(
            P::MapDown,
            u,
            Binds {
                fa: Some(y),
                fo: Some(dst),
                ..Default::default()
            },
            img2d(mw, mh),
        );
        if radius > 0 {
            for _ in 0..3 {
                self.run(
                    P::BlurH,
                    u,
                    Binds {
                        fa: Some(dst),
                        fo: Some(tmp),
                        ..Default::default()
                    },
                    lines(mh),
                );
                self.run(
                    P::BlurV,
                    u,
                    Binds {
                        fa: Some(tmp),
                        fo: Some(dst),
                        ..Default::default()
                    },
                    lines(mw),
                );
            }
        }
        (mw as u32, mh as u32)
    }

    fn luma(&mut self, img: &'a Buffer) {
        let (u, y) = (self.base_u(), self.y);
        self.run(
            P::Luma,
            u,
            Binds {
                ina: Some(img),
                fo: Some(y),
                ..Default::default()
            },
            img2d(self.w, self.h),
        );
    }

    /// Wie `tone()` in pipeline.rs, in place auf `img`.
    fn tone(&mut self, img: &'a Buffer, t: &Tone) {
        if !t.active() {
            return;
        }
        let mut u = self.base_u();
        let (base, detail) = (&self.maps[0], &self.maps[1]);
        let mut b = Binds {
            outa: Some(img),
            ..Default::default()
        };
        // Ohne Lichter/Tiefen/Klarheit (Standard bei jedem RAW) keinen
        // separaten Luma-Pass ausführen – spart 1,2 GB VRAM-Transfer bei 60 MP.
        if t.needs_maps() {
            self.luma(img);
            b.fa = Some(self.y);
            if t.highlights != 0.0 || t.shadows != 0.0 {
                let (mw, mh) = self.build_map(base, BASE_MAP.0, BASE_MAP.1);
                u.mw = mw;
                u.mh = mh;
                u.flags |= F_BASE;
                b.fb = Some(base);
            }
            if t.clarity != 0.0 {
                let (dw, dh) = self.build_map(detail, DETAIL_MAP.0, DETAIL_MAP.1);
                u.dw = dw;
                u.dh = dh;
                u.flags |= F_DETAIL;
                b.fc = Some(detail);
            }
        }
        u.blacks = t.blacks;
        u.whites = t.whites;
        u.shadows = t.shadows;
        u.highlights = t.highlights;
        u.contrast = t.contrast;
        u.clarity = t.clarity;
        self.run(P::Tone, u, b, img2d(self.w, self.h));
    }

    /// Wie `dehaze()` in pipeline.rs, in place.
    fn dehaze(&mut self, img: &'a Buffer, amount: f32, haze: crate::pipeline::Haze) {
        if amount == 0.0 {
            return;
        }
        let mut u = U {
            dehaze: amount,
            haze: haze.level,
            haze_lift: haze.lift,
            ..self.base_u()
        };
        let mut b = Binds {
            outa: Some(img),
            ..Default::default()
        };
        if amount > 0.0 {
            // Dunkelkanal in den Helligkeitspuffer, daraus die Karte
            let (base_u, y) = (self.base_u(), self.y);
            self.run(
                P::Dark,
                base_u,
                Binds {
                    ina: Some(img),
                    fo: Some(y),
                    ..Default::default()
                },
                img2d(self.w, self.h),
            );
            let map = &self.maps[0];
            let (mw, mh) = self.build_map(map, DEHAZE_MAP.0, DEHAZE_MAP.1);
            u.mw = mw;
            u.mh = mh;
            b.fa = Some(self.y);
            b.fb = Some(map);
        }
        self.run(P::Dehaze, u, b, img2d(self.w, self.h));
    }

    /// Wie Color Grading in pipeline.rs (`grade_px`), in place.
    fn grade(&mut self, img: &'a Buffer, g: &crate::params::ColorGrade) {
        let Some(v) = crate::pipeline::grade_setup(g) else {
            return;
        };
        let u = U {
            grade: v.wheels,
            grade_pw: [v.pivot, v.width, 0.0, 0.0],
            ..self.base_u()
        };
        self.run(
            P::Grade,
            u,
            Binds {
                outa: Some(img),
                ..Default::default()
            },
            img2d(self.w, self.h),
        );
    }

    /// Gradationskurve wie `curve::curve_px`, in place. `lut`: Puffer mit
    /// der Tabelle aus `curve_setup`.
    fn curve(&mut self, img: &'a Buffer, lut: &'a Buffer, mode: u32) {
        let u = U {
            curve_mode: mode,
            ..self.base_u()
        };
        self.run(
            P::Curve,
            u,
            Binds {
                outa: Some(img),
                fa: Some(lut),
                ..Default::default()
            },
            img2d(self.w, self.h),
        );
    }

    /// Wie `hsl()` in pipeline.rs, in place.
    fn hsl(&mut self, img: &'a Buffer, h: &crate::params::Hsl) {
        if h.is_neutral() {
            return;
        }
        let a = crate::pipeline::hsl_adjust(h);
        let mut packed = [[0f32; 4]; 6];
        for (k, vals) in [a.hue, a.sat, a.lum].iter().enumerate() {
            for (i, v) in vals.iter().enumerate() {
                packed[k * 2 + i / 4][i % 4] = *v;
            }
        }
        let u = U {
            hsl: packed,
            ..self.base_u()
        };
        self.run(
            P::Hsl,
            u,
            Binds {
                outa: Some(img),
                ..Default::default()
            },
            img2d(self.w, self.h),
        );
    }

    fn color(&mut self, img: &'a Buffer, sat: f32, vib: f32) {
        if sat == 0.0 && vib == 0.0 {
            return;
        }
        let u = U {
            sat,
            vib,
            ..self.base_u()
        };
        self.run(
            P::Color,
            u,
            Binds {
                outa: Some(img),
                ..Default::default()
            },
            img2d(self.w, self.h),
        );
    }
}

/// Maskenebene für die GPU: Index, aktiv, Überlagerung gewünscht, Alpha.
type Layer = (usize, bool, bool, Arc<Vec<f32>>);

/// Neubelichtung für `encode_global`: Karte, Lampen und Schatten samt ihren
/// Puffern
#[derive(Clone, Copy)]
struct Relit<'a, 'b> {
    map: &'b GeoMap,
    setup: &'b crate::relight::Setup,
    geo: &'a Buffer,
    lights: &'a Buffer,
    shadows: Option<&'a Buffer>,
}

/// Ausgabegröße und Fenster nach Drehen, Zuschneiden und Ausschnitt.
struct OutGeometry {
    rot: u32,
    ow: usize,
    oh: usize,
    crop_x: usize,
    crop_y: usize,
    out_w: usize,
    out_h: usize,
}

impl OutGeometry {
    fn new(w: usize, h: usize, p: &DevelopParams, opts: &RenderOptions) -> Self {
        let rot = (p.rotate % 4) as u32;
        let (ow, oh) = if rot % 2 == 1 { (h, w) } else { (w, h) };
        let (mut crop_x, mut crop_y, mut out_w, mut out_h) = match p.crop {
            Some(c) => geometry::crop_rect(ow, oh, c),
            None => (0, 0, ow, oh),
        };
        // Ausschnitt des fertigen Bildes: nur das Ausgabefenster verschieben
        if let Some(r) = opts.region.and_then(crate::pipeline::sanitize_region) {
            let (rx, ry, rw, rh) = geometry::crop_rect(out_w, out_h, r);
            crop_x += rx;
            crop_y += ry;
            out_w = rw;
            out_h = rh;
        }
        Self {
            rot,
            ow,
            oh,
            crop_x,
            crop_y,
            out_w,
            out_h,
        }
    }
}

impl Gpu {
    /// Entwickelt ein Bild. `pack`: Ergebnis als 8-Bit-RGB (Vorschau,
    /// Thumbnails), sonst als Float (Export).
    pub fn render(
        &self,
        src: &Source,
        params: &DevelopParams,
        opts: &RenderOptions,
        pack: bool,
    ) -> Result<Rendered, String> {
        self.render_masked(src, params, opts, pack, &src.image, 0)
    }

    /// Wie [`Gpu::render`]; Farbmasken werden aber auf `mask_image` bestimmt.
    /// Mit Reparaturen ist `src` die vorbereitete (reparierte, entrauschte)
    /// Fassung – die CPU bestimmt Farbmasken auf dem Original, die GPU muss
    /// es ebenso tun, sonst wählt dieselbe Maske je nach Weg andere Pixel.
    /// `ident`: Kennung der Quellfassung für den Puffer-Cache (0 = keine),
    /// siehe [`ImageKey`].
    pub(crate) fn render_masked(
        &self,
        src: &Source,
        params: &DevelopParams,
        opts: &RenderOptions,
        pack: bool,
        mask_image: &ImageF32,
        ident: u64,
    ) -> Result<Rendered, String> {
        self.render_sanitized(src, &params.sanitized(), opts, pack, mask_image, ident)
    }

    /// Wie [`Gpu::render_masked`], aber `p` ist schon bereinigt (`sanitized`).
    pub(crate) fn render_sanitized(
        &self,
        src: &Source,
        p: &DevelopParams,
        opts: &RenderOptions,
        pack: bool,
        mask_image: &ImageF32,
        ident: u64,
    ) -> Result<Rendered, String> {
        let raw = src.kind == SourceKind::Raw;
        let (w, h) = (src.image.width, src.image.height);
        let n = w * h;
        if n == 0 {
            return Err(crate::i18n::tr_s("leeres Bild", "empty image").into());
        }
        if !self.fits(n) {
            return Err(crate::tr!(
                "Bild zu groß für einen GPU-Puffer ({w}×{h}, Grenze {} MB)",
                "Image too large for a GPU buffer ({w}×{h}, limit {} MB)",
                self.max_binding >> 20
            ));
        }

        let geo = OutGeometry::new(w, h, p, opts);

        // Maskenebenen auf der CPU (zwischengespeichert)
        let mut layers = Vec::new();
        for (i, layer) in p.masks.iter().enumerate() {
            let want_overlay = opts.overlay == Some(i);
            let active = layer.enabled && !layer.adjust.is_neutral();
            if active || want_overlay {
                let alpha = masks::evaluate_cached(layer, w, h, opts.masks, Some(mask_image));
                layers.push((i, active, want_overlay, alpha));
            }
        }
        let denoised = match (&p.denoise, opts.denoised) {
            (Some(d), Some(dn)) if dn.width == w && dn.height == h => Some((d.amount / 100.0, dn)),
            _ => None,
        };
        let curve = crate::curve::curve_setup(&p.tone_curve);
        let relight = crate::pipeline::relight_for(p, opts, w, h);

        let oom = self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let val = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let mut st = self.lock_state();
        let (si, alpha_idx) = self.prepare_buffers(
            &mut st,
            src,
            ident,
            denoised,
            &layers,
            curve.as_ref().map(|c| &c.data),
            relight.as_ref(),
        );

        let result = {
            let st = &mut *st;
            let set = &st.sets[si];
            let mut cx = Ctx {
                ops: Vec::new(),
                w,
                h,
                y: &set.y,
                maps: &st.maps,
            };
            let lut = st.curve.as_ref().map(|(_, b)| b);
            let rl = relight.as_ref().and_then(|(map, s)| {
                let geo = st.geo.as_ref()?;
                let lights = st.lights.as_ref()?;
                Some(Relit {
                    map,
                    setup: s,
                    geo: &geo.1,
                    lights: &lights.1,
                    shadows: st.shadows.as_ref().map(|(_, b)| b),
                })
            });
            Self::encode_global(
                &mut cx,
                src,
                p,
                raw,
                denoised,
                (curve.as_ref(), lut),
                rl,
                set,
            );
            let overlay = Self::encode_local(&mut cx, p, set, &layers, &alpha_idx, &st.alphas);
            let cur = Self::encode_finish(&mut cx, p, set, overlay);
            let (result, out_bytes) = Self::encode_output(&mut cx, p, set, cur, &geo, pack);
            let staging = self.staging_buffer(set, out_bytes);
            cx.ops.push(Op::Copy {
                from: result,
                to: &staging,
                size: out_bytes,
            });

            // Parameterpuffer exakt nach der tatsächlichen Zahl der Durchläufe
            // bemessen (kein Überlauf im Release-Build bei vielen Masken/Stufen).
            let runs = cx
                .ops
                .iter()
                .filter(|o| matches!(o, Op::Run { .. }))
                .count() as u64;
            let need = (runs * self.uniform_stride).max(256 * self.uniform_stride);
            if st.uniform.as_ref().is_none_or(|(_, size)| *size < need) {
                let b = self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("parameter"),
                    size: need,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                let size = b.size();
                st.uniform = Some((b, size));
            }
            let (ubuf, _) = st.uniform.as_ref().expect("eben angelegt");
            self.submit(cx, ubuf, geo.out_w, geo.out_h, pack, oom, val)
        };

        Self::cleanup_sets(&mut st, si, result.is_err());
        drop(st);
        result
    }

    /// Wählt den Puffersatz und lädt Quelle, entrauschte Fassung, Masken,
    /// Parameterpuffer und Gradationskurve hoch, soweit nicht schon da.
    /// Gibt Satznummer und je Maskenebene den Index in `st.alphas` zurück.
    #[allow(clippy::too_many_arguments)]
    fn prepare_buffers(
        &self,
        st: &mut State,
        src: &Source,
        ident: u64,
        denoised: Option<(f32, &ImageF32)>,
        layers: &[Layer],
        curve: Option<&Vec<f32>>,
        relight: Option<&(Arc<GeoMap>, crate::relight::Setup)>,
    ) -> (usize, Vec<usize>) {
        let n = src.image.width * src.image.height;
        let key = image_key(&src.image, ident);
        let si = st.set_for(&self.device, n, self.max_binding);

        // Quelle und entrauschte Fassung hochladen, falls nicht schon da
        if st.sets[si].src.key != Some(key) {
            self.upload_rgba(&st.sets[si].src.buf, &src.image);
            st.sets[si].src.key = Some(key);
        }
        if let Some((_, dn)) = denoised {
            let key = image_key(dn, 0);
            let set = &mut st.sets[si];
            let cap = set.cap;
            let slot = set.dn.get_or_insert_with(|| ImgBuf {
                buf: storage(&self.device, "entrauscht", (cap * 16) as u64),
                key: None,
            });
            if slot.key != Some(key) {
                self.upload_rgba(&slot.buf, dn);
                slot.key = Some(key);
            }
        } else {
            // Wird nicht gebraucht: Grafikspeicher freigeben
            st.sets[si].dn = None;
        }
        // Masken hochladen (je Ebene ein Puffer, nach Inhalt zwischengespeichert).
        // Reihenfolge = Nutzung: Benutzte rücken ans Ende, verdrängt wird vorn.
        for (_, _, _, a) in layers {
            match st.alphas.iter().position(|(k, _)| Arc::ptr_eq(k, a)) {
                Some(pos) => touch(&mut st.alphas, pos),
                None => {
                    let buf = storage(&self.device, "maske", (a.len() * 4) as u64);
                    self.queue.write_buffer(&buf, 0, bytemuck::cast_slice(a));
                    st.alphas.push((a.clone(), buf));
                }
            }
        }
        // Höchstens so viele Masken behalten, wie gerade gebraucht + 8 (die
        // gerade gebrauchten liegen am Ende und bleiben)
        let keep = layers.len() + 8;
        if st.alphas.len() > keep {
            let drop_n = st.alphas.len() - keep;
            st.alphas.drain(..drop_n);
        }
        let alpha_idx: Vec<usize> = layers
            .iter()
            .map(|(_, _, _, a)| {
                st.alphas
                    .iter()
                    .position(|(k, _)| Arc::ptr_eq(k, a))
                    .expect("eben hochgeladen")
            })
            .collect();

        // Gradationskurve: Tabelle hochladen, wenn sie sich geändert hat (Puffer wiederverwenden)
        if let Some(data) = curve
            && st.curve.as_ref().is_none_or(|(k, _)| k != data)
        {
            let bytes = (data.len() * 4) as u64;
            let buf = match st.curve.take() {
                Some((_, b)) if b.size() >= bytes => b,
                _ => storage(&self.device, "kurve", bytes),
            };
            self.queue.write_buffer(&buf, 0, bytemuck::cast_slice(data));
            st.curve = Some((data.clone(), buf));
        }

        // Neubelichtung: Oberflächenkarte (bleibt, solange es dieselbe ist) und Lampen
        match relight {
            Some((map, s)) => {
                if st.geo.as_ref().is_none_or(|(k, _)| !Arc::ptr_eq(k, map)) {
                    let buf = storage(&self.device, "oberflaeche", (map.texels.len() * 16) as u64);
                    self.queue
                        .write_buffer(&buf, 0, bytemuck::cast_slice(&map.texels));
                    st.geo = Some((map.clone(), buf));
                }
                // Ohne Lampen ein Platzhalter (leere Puffer sind nicht erlaubt)
                let data = if s.lights.is_empty() {
                    vec![0.0; crate::relight::LIGHT_FLOATS]
                } else {
                    s.lights.clone()
                };
                if st.lights.as_ref().is_none_or(|(k, _)| *k != data) {
                    let bytes = (data.len() * 4) as u64;
                    let buf = match st.lights.take() {
                        Some((_, b)) if b.size() >= bytes => b,
                        _ => storage(&self.device, "lampen", bytes),
                    };
                    self.queue
                        .write_buffer(&buf, 0, bytemuck::cast_slice(&data));
                    st.lights = Some((data, buf));
                }
                // Schatten: neu hochladen, sobald sich ein Feld ändert (beim
                // Ziehen einer Lampe je Bild einige MB; Puffer nach Möglichkeit wiederverwenden)
                let same = |k: &Vec<Arc<Vec<f32>>>| {
                    k.len() == s.shadows.len()
                        && k.iter().zip(&s.shadows).all(|(a, b)| Arc::ptr_eq(a, b))
                };
                if s.shadows.is_empty() {
                    st.shadows = None;
                } else if st.shadows.as_ref().is_none_or(|(k, _)| !same(k)) {
                    let n: usize = s.shadows.iter().map(|f| f.len()).sum();
                    let bytes = (n * 4) as u64;
                    let buf = match st.shadows.take() {
                        Some((_, b)) if b.size() >= bytes => b,
                        _ => storage(&self.device, "schatten", bytes),
                    };
                    let mut at = 0u64;
                    for f in &s.shadows {
                        self.queue.write_buffer(&buf, at, bytemuck::cast_slice(f));
                        at += (f.len() * 4) as u64;
                    }
                    st.shadows = Some((s.shadows.clone(), buf));
                }
            }
            None => {
                st.geo = None;
                st.lights = None;
                st.shadows = None;
            }
        }
        (si, alpha_idx)
    }

    /// Szenenbezogene Stufen: Weißabgleich und Belichtung, Dunst, Tonwerte,
    /// Farbe, HSL, Color Grading und Gradationskurve.
    #[allow(clippy::too_many_arguments)]
    fn encode_global<'a>(
        cx: &mut Ctx<'a>,
        src: &Source,
        p: &DevelopParams,
        raw: bool,
        denoised: Option<(f32, &ImageF32)>,
        (curve, lut): (Option<&crate::curve::CurveLut>, Option<&'a Buffer>),
        relight: Option<Relit<'a, '_>>,
        set: &'a Bufs,
    ) {
        let (w, h) = (cx.w, cx.h);
        let wb = crate::pipeline::global_white_balance(p, src.as_shot_kelvin);
        let mut u = U {
            wbm: wb.map(|r| [r[0], r[1], r[2], 0.0]),
            gain: crate::pipeline::exposure_gain(p, src),
            ..cx.base_u()
        };
        if raw {
            u.flags |= F_RAW;
        }
        let mut b = Binds {
            ina: Some(&set.src.buf),
            outa: Some(&set.img),
            ..Default::default()
        };
        if let (Some((amount, _)), Some(dn)) = (denoised, &set.dn) {
            u.flags |= F_DENOISE;
            u.denoise = amount;
            b.inb = Some(&dn.buf);
        }
        if let Some(r) = relight {
            u.flags |= F_RELIGHT;
            u.mw = r.map.width as u32;
            u.mh = r.map.height as u32;
            u.rl_amb = r.setup.ambient;
            u.rl_focal = r.setup.focal;
            u.rl_n = (r.setup.lights.len() / crate::relight::LIGHT_FLOATS) as u32;
            [u.dw, u.dh] = r.setup.shadow_size.map(|v| v as u32);
            b.fa = Some(r.geo);
            b.fb = Some(r.lights);
            b.fc = r.shadows;
        }
        cx.run(P::Prep, u, b, img2d(w, h));

        // --- Dunst (Dunsthelligkeit wie auf der CPU aus der Quelle)
        if p.dehaze != 0.0 {
            let amount = p.dehaze / 100.0;
            let haze = crate::pipeline::haze_level(
                &src.image,
                crate::pipeline::exposure_gain(p, src),
                wb,
                raw,
                amount,
            );
            cx.dehaze(&set.img, amount, haze);
        }

        // --- Tonwerte und Farbe
        let (contrast, saturation, vibrance) = base_look(p, raw);
        cx.tone(
            &set.img,
            &Tone {
                contrast,
                highlights: p.highlights / 100.0,
                shadows: p.shadows / 100.0,
                whites: p.whites / 100.0,
                blacks: p.blacks / 100.0,
                clarity: p.clarity / 100.0,
            },
        );
        cx.color(&set.img, saturation, vibrance);
        cx.hsl(&set.img, &p.hsl);
        // Bei Schwarzweiß kommt das Color Grading erst nach der Umwandlung
        if !p.monochrome {
            cx.grade(&set.img, &p.color_grade);
        }
        if let (Some(c), Some(lut)) = (curve, lut) {
            cx.curve(&set.img, lut, c.mode);
        }
    }

    /// Lokale Anpassungen (Masken). Gibt die Maske für die Überlagerung zurück.
    fn encode_local<'a>(
        cx: &mut Ctx<'a>,
        p: &DevelopParams,
        set: &'a Bufs,
        layers: &[Layer],
        alpha_idx: &[usize],
        alphas: &'a [(Arc<Vec<f32>>, Buffer)],
    ) -> Option<&'a Buffer> {
        let (w, h) = (cx.w, cx.h);
        let n = w * h;
        let mut overlay = None;
        for ((i, active, want_overlay, _), ai) in layers.iter().zip(alpha_idx) {
            let alpha = &alphas[*ai].1;
            if *active {
                let a = &p.masks[*i].adjust;
                cx.ops.push(Op::Copy {
                    from: &set.img,
                    to: &set.loc,
                    size: (n * 16) as u64,
                });
                if a.exposure != 0.0 || a.temperature != 0.0 || a.tint != 0.0 {
                    let wb = white_balance(a.temperature / 100.0, a.tint / 100.0);
                    let u = U {
                        wb_r: wb[0],
                        wb_g: wb[1],
                        wb_b: wb[2],
                        gain: 2f32.powf(a.exposure),
                        ..cx.base_u()
                    };
                    cx.run(
                        P::LocalWb,
                        u,
                        Binds {
                            outa: Some(&set.loc),
                            ..Default::default()
                        },
                        img2d(w, h),
                    );
                }
                cx.tone(
                    &set.loc,
                    &Tone {
                        contrast: a.contrast / 100.0,
                        highlights: a.highlights / 100.0,
                        shadows: a.shadows / 100.0,
                        whites: 0.0,
                        blacks: 0.0,
                        clarity: a.clarity / 100.0,
                    },
                );
                cx.color(&set.loc, a.saturation / 100.0, 0.0);
                let u = cx.base_u();
                cx.run(
                    P::Blend,
                    u,
                    Binds {
                        outa: Some(&set.img),
                        ina: Some(&set.loc),
                        fa: Some(alpha),
                        ..Default::default()
                    },
                    img2d(w, h),
                );
            }
            if *want_overlay {
                overlay = Some(alpha);
            }
        }
        overlay
    }

    /// Schwarzweiß (wie pipeline.rs: nach den lokalen Anpassungen), Schärfen
    /// und Maskenüberlagerung. Gibt den Puffer mit dem Zwischenergebnis zurück.
    fn encode_finish<'a>(
        cx: &mut Ctx<'a>,
        p: &DevelopParams,
        set: &'a Bufs,
        overlay: Option<&'a Buffer>,
    ) -> &'a Buffer {
        let (w, h) = (cx.w, cx.h);
        // --- Schwarzweiß
        if p.monochrome {
            let u = cx.base_u();
            cx.run(
                P::Mono,
                u,
                Binds {
                    outa: Some(&set.img),
                    ..Default::default()
                },
                img2d(w, h),
            );
            cx.grade(&set.img, &p.color_grade);
        }

        // --- Schärfen
        let mut cur = &set.img;
        if p.sharpen > 0.0 {
            cx.luma(&set.img);
            let u = U {
                amount: p.sharpen / 100.0,
                ..cx.base_u()
            };
            cx.run(
                P::Sharpen,
                u,
                Binds {
                    ina: Some(&set.img),
                    fa: Some(&set.y),
                    outa: Some(&set.tmp),
                    ..Default::default()
                },
                img2d(w, h),
            );
            cur = &set.tmp;
        }
        if let Some(alpha) = overlay {
            let u = cx.base_u();
            cx.run(
                P::Overlay,
                u,
                Binds {
                    outa: Some(cur),
                    fa: Some(alpha),
                    ..Default::default()
                },
                img2d(w, h),
            );
        }
        cur
    }

    /// Geometrie und Ausgabe. Gibt den Ergebnispuffer und seine Größe in
    /// Bytes zurück.
    fn encode_output<'a>(
        cx: &mut Ctx<'a>,
        p: &DevelopParams,
        set: &'a Bufs,
        cur: &'a Buffer,
        geo: &OutGeometry,
        pack: bool,
    ) -> (&'a Buffer, u64) {
        let mut u = U {
            out_w: geo.out_w as u32,
            out_h: geo.out_h as u32,
            rot: geo.rot,
            flip: p.flip_horizontal as u32,
            ow: geo.ow as u32,
            oh: geo.oh as u32,
            crop_x: geo.crop_x as u32,
            crop_y: geo.crop_y as u32,
            ..cx.base_u()
        };
        if let Some(w) = geometry::Warp::new(geo.ow, geo.oh, p) {
            u.flags |= F_WARP;
            u.warp = std::array::from_fn(|r| [w.m[r * 3], w.m[r * 3 + 1], w.m[r * 3 + 2], 0.0]);
        }
        let out_px = geo.out_w * geo.out_h;
        let (result, out_bytes) = if pack {
            u.flags |= F_PACK;
            (&set.packed, (out_px * 4) as u64)
        } else {
            let dst = if std::ptr::eq(cur, &set.tmp) {
                &set.loc
            } else {
                &set.tmp
            };
            (dst, (out_px * 16) as u64)
        };
        let mut b = Binds {
            ina: Some(cur),
            ..Default::default()
        };
        if pack {
            b.packed = Some(result);
        } else {
            b.outa = Some(result);
        }
        cx.run(P::Geom, u, b, img2d(geo.out_w, geo.out_h));
        (result, out_bytes)
    }

    /// Rücklesepuffer anlegen bzw. nur bei größerem Bedarf neu erstellen.
    fn staging_buffer(&self, set: &Bufs, out_bytes: u64) -> Buffer {
        let mut g = set.staging.locked();
        if g.as_ref().is_none_or(|(_, size)| *size < out_bytes) {
            *g = Some((
                self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("rücklesen"),
                    size: out_bytes,
                    usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }),
                out_bytes,
            ));
        }
        g.as_ref().map(|(b, _)| b.clone()).expect("angelegt")
    }

    /// Aufräumen nach dem Rendern: bei Fehler Puffer verwerfen, sehr große
    /// Sätze nicht behalten, Masken begrenzen.
    fn cleanup_sets(st: &mut State, si: usize, failed: bool) {
        if failed {
            // Womöglich unvollständig angelegte Puffer (z. B. Speicher voll)
            // nicht wiederverwenden – sonst schlüge jedes weitere Rendern fehl.
            st.sets.remove(si);
            st.alphas.clear();
            st.uniform = None;
        } else if st.sets[si].cap > KEEP_LARGE_MAX {
            // Sehr große Puffer (Export großer Panoramen) nicht dauerhaft belegen
            st.sets.remove(si);
        }
        // Masken in voller Auflösung nicht unbegrenzt sammeln (Export-Stapel);
        // die zuletzt benutzten (am Ende) bleiben.
        evict_oldest(&mut st.alphas, |(a, _)| a.len() * 4, 512 << 20);
    }

    #[allow(clippy::too_many_arguments)]
    fn submit(
        &self,
        cx: Ctx<'_>,
        ubuf: &Buffer,
        out_w: usize,
        out_h: usize,
        pack: bool,
        oom: wgpu::ErrorScopeGuard,
        val: wgpu::ErrorScopeGuard,
    ) -> Result<Rendered, String> {
        let stride = self.uniform_stride as usize;
        let mut ubytes = Vec::new();
        for op in &cx.ops {
            if let Op::Run { u, .. } = op {
                let start = ubytes.len();
                ubytes.extend_from_slice(bytemuck::bytes_of(u));
                ubytes.resize(start + stride, 0);
            }
        }
        self.queue.write_buffer(ubuf, 0, &ubytes);

        let mut enc = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        let mut i = 0;
        let mut slot = 0u32;
        let mut copy_size = 0;
        let mut staging: Option<&Buffer> = None;
        while i < cx.ops.len() {
            match &cx.ops[i] {
                Op::Copy { from, to, size } => {
                    enc.copy_buffer_to_buffer(from, 0, to, 0, *size);
                    copy_size = *size;
                    staging = Some(to);
                    i += 1;
                }
                Op::Run { .. } => {
                    let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                        label: None,
                        timestamp_writes: None,
                    });
                    while let Some(Op::Run { p, b, groups, .. }) = cx.ops.get(i) {
                        let bufs = [b.ina, b.inb, b.outa, b.fa, b.fb, b.fc, b.fo, b.packed];
                        let entries = [
                            wgpu::BindGroupEntry {
                                binding: 0,
                                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                                    buffer: ubuf,
                                    offset: 0,
                                    size: std::num::NonZeroU64::new(std::mem::size_of::<U>() as u64),
                                }),
                            },
                            wgpu::BindGroupEntry {
                                binding: 1,
                                resource: bufs[0].unwrap_or(&self.dummies[0]).as_entire_binding(),
                            },
                            wgpu::BindGroupEntry {
                                binding: 2,
                                resource: bufs[1].unwrap_or(&self.dummies[1]).as_entire_binding(),
                            },
                            wgpu::BindGroupEntry {
                                binding: 3,
                                resource: bufs[2].unwrap_or(&self.dummies[2]).as_entire_binding(),
                            },
                            wgpu::BindGroupEntry {
                                binding: 4,
                                resource: bufs[3].unwrap_or(&self.dummies[3]).as_entire_binding(),
                            },
                            wgpu::BindGroupEntry {
                                binding: 5,
                                resource: bufs[4].unwrap_or(&self.dummies[4]).as_entire_binding(),
                            },
                            wgpu::BindGroupEntry {
                                binding: 6,
                                resource: bufs[5].unwrap_or(&self.dummies[5]).as_entire_binding(),
                            },
                            wgpu::BindGroupEntry {
                                binding: 7,
                                resource: bufs[6].unwrap_or(&self.dummies[6]).as_entire_binding(),
                            },
                            wgpu::BindGroupEntry {
                                binding: 8,
                                resource: bufs[7].unwrap_or(&self.dummies[7]).as_entire_binding(),
                            },
                        ];
                        let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                            label: None,
                            layout: &self.layout,
                            entries: &entries,
                        });
                        pass.set_pipeline(&self.pipes[*p as usize]);
                        pass.set_bind_group(0, &bg, &[slot * stride as u32]);
                        pass.dispatch_workgroups(groups[0], groups[1], groups[2]);
                        slot += 1;
                        i += 1;
                    }
                }
            }
        }
        self.queue.submit([enc.finish()]);

        let fail = |what: &str, e: wgpu::Error| format!("{what}: {e}");
        if let Some(e) = pollster::block_on(val.pop()) {
            return Err(fail(crate::i18n::tr_s("Validierung", "Validation"), e));
        }
        if let Some(e) = pollster::block_on(oom.pop()) {
            return Err(fail(crate::i18n::tr_s("Grafikspeicher", "GPU memory"), e));
        }

        let staging = staging.ok_or(crate::i18n::tr_s("Puffergröße", "buffer size"))?;
        let slice = staging.slice(0..copy_size);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| crate::tr!("Warten auf die GPU: {e}", "Waiting for the GPU: {e}"))?;
        rx.recv()
            .map_err(|e| e.to_string())?
            .map_err(|e| crate::tr!("Rücklesen: {e}", "Readback: {e}"))?;
        let out = {
            let view = slice
                .get_mapped_range()
                .map_err(|e| crate::tr!("Rücklesen: {e}", "Readback: {e}"))?;
            // Umrechnen parallel (ohne rayon, siehe `par_scoped`)
            if pack {
                let px: &[u32] = bytemuck::cast_slice(&view);
                let mut rgb = vec![0u8; px.len() * 3];
                par_scoped(&mut rgb, 3, px, 1, |o, i| {
                    for (o, v) in o.as_chunks_mut::<3>().0.iter_mut().zip(i) {
                        let b = v.to_le_bytes();
                        *o = [b[0], b[1], b[2]];
                    }
                });
                Rendered::Rgb8(
                    image::RgbImage::from_raw(out_w as u32, out_h as u32, rgb)
                        .ok_or(crate::i18n::tr_s("Puffergröße", "buffer size"))?,
                )
            } else {
                let px: &[[f32; 4]] = bytemuck::cast_slice(&view);
                let mut data = vec![[0f32; 3]; px.len()];
                par_scoped(&mut data, 1, px, 1, |o, i| {
                    for (o, p) in o.iter_mut().zip(i) {
                        *o = [p[0], p[1], p[2]];
                    }
                });
                Rendered::Float(ImageF32 {
                    width: out_w,
                    height: out_h,
                    data,
                })
            }
        };
        staging.unmap();
        Ok(out)
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    /// Byte-Größe eines WGSL-Feldtyps (nur die hier benutzten Typen).
    fn wgsl_size(ty: &str) -> usize {
        let ty = ty.trim();
        if let Some(inner) = ty.strip_prefix("array<").and_then(|t| t.strip_suffix('>')) {
            let (elem, n) = inner.rsplit_once(',').expect("array<T, N>");
            return wgsl_size(elem) * n.trim().parse::<usize>().expect("Länge");
        }
        match ty {
            "u32" | "i32" | "f32" => 4,
            "vec2<f32>" => 8,
            "vec3<f32>" | "vec4<f32>" => 16,
            _ => panic!("unbekannter WGSL-Typ {ty}"),
        }
    }

    /// `struct U` in Rust und im Shader müssen gleich groß sein, sonst liest
    /// der Shader verschobene Werte (oder die Bindung scheitert erst auf der GPU).
    #[test]
    fn uniform_struct_matches_wgsl() {
        let src = include_str!("pipeline.wgsl");
        let start = src.find("struct U {").expect("struct U");
        let body = &src[start + "struct U {".len()..];
        let body = &body[..body.find("};").expect("Ende von struct U")];
        let mut size = 0;
        for line in body.lines() {
            let line = line.split("//").next().unwrap().trim();
            // Felder durch Komma getrennt; Typen mit Komma (array<..., N>) beachten
            let mut depth = 0;
            let mut field = String::new();
            let mut fields = Vec::new();
            for ch in line.chars() {
                match ch {
                    '<' => depth += 1,
                    '>' => depth -= 1,
                    _ => {}
                }
                if ch == ',' && depth == 0 {
                    fields.push(std::mem::take(&mut field));
                } else {
                    field.push(ch);
                }
            }
            fields.push(field);
            for f in fields.iter().filter(|f| !f.trim().is_empty()) {
                let (_, ty) = f.split_once(':').expect("Name: Typ");
                size += wgsl_size(ty);
            }
        }
        assert_eq!(std::mem::size_of::<U>(), size.next_multiple_of(16));
    }
}
