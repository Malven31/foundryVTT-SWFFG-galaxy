//! `spacegen`: command-line front end, a development and test tool. The
//! editor lives in the Foundry module (`module/editor`).

use anyhow::{bail, Context, Result};
use clap::{Args, Parser, Subcommand, ValueEnum};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use space_system_generator::asteroid::{self, AsteroidParams};
use space_system_generator::canon;
use space_system_generator::canvas::{Canvas, Sprite};
use space_system_generator::color::Color;
use space_system_generator::config::{self, NebulaScene};
use space_system_generator::galaxy;
use space_system_generator::nebula;
use space_system_generator::output::{self, WebpOptions, MAX_DIMENSION};
use space_system_generator::planet::{self, Lighting, PlanetParams, RingParams};
use space_system_generator::presets::PlanetKind;
use space_system_generator::random;
use space_system_generator::rng::Rng;
use space_system_generator::starfield::{self, StarfieldParams};
use space_system_generator::system;
use space_system_generator::texture::{self, Texel};

const EXAMPLE_SYSTEM: &str = include_str!("../examples/eriadu.toml");
const EXAMPLE_PLANET: &str = include_str!("../examples/planet.toml");
const EXAMPLE_NEBULA: &str = include_str!("../examples/nebula.toml");

#[derive(Parser)]
#[command(
    name = "spacegen",
    version,
    about = "Procedural star-system map generator: planets, moons, asteroids, nebulas and system maps, rendered to WebP"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Render a star-system map from a TOML config, or a random one from a seed
    System(SystemArgs),
    /// Render a single planet or moon (transparent WebP by default)
    Planet(PlanetArgs),
    /// Render a planet's seamless equirectangular texture
    Texture(TextureArgs),
    /// Render a single asteroid (transparent WebP by default)
    Asteroid(AsteroidArgs),
    /// Render a nebula backdrop with stars
    Nebula(NebulaArgs),
    /// Render the galaxy map's background (a spiral galaxy, no text)
    Galaxy(GalaxyArgs),
    /// Print an example config to stdout
    Example {
        #[arg(value_enum, default_value_t = ExampleKind::System)]
        kind: ExampleKind,
    },
    /// List the planet presets and where each may orbit
    Presets,
}

#[derive(Clone, Copy, ValueEnum)]
enum ExampleKind {
    System,
    Planet,
    Nebula,
}

#[derive(Args, Clone, Copy)]
struct EncodeArgs {
    /// Lossy WebP quality (0-100)
    #[arg(long, default_value_t = 90.0)]
    quality: f32,
    /// Lossless WebP (larger files)
    #[arg(long)]
    lossless: bool,
}

impl EncodeArgs {
    fn options(self) -> WebpOptions {
        WebpOptions {
            quality: self.quality,
            lossless: self.lossless,
        }
    }
}

#[derive(Args)]
struct SystemArgs {
    /// System config (TOML). Without it, a random system is generated.
    config: Option<PathBuf>,
    #[arg(short, long, default_value = "system.webp")]
    output: PathBuf,
    /// Master seed (overrides the config's)
    #[arg(long)]
    seed: Option<u64>,
    /// Image width in pixels
    #[arg(long)]
    width: Option<u32>,
    /// Image height in pixels
    #[arg(long)]
    height: Option<u32>,
    /// Write a title on the image (nothing is written by default)
    #[arg(long)]
    title: Option<String>,
    /// Write a subtitle under the title
    #[arg(long)]
    subtitle: Option<String>,
    /// Planet supersampling (1-4)
    #[arg(long)]
    supersample: Option<u32>,
    /// Also write the fully resolved config (every parameter) to this TOML file
    #[arg(long)]
    dump_config: Option<PathBuf>,
    /// Generate a galaxy system from what is known of it (a JSON file: name,
    /// sector, region, suns, moons, slot...) instead of a random one, and
    /// print its game data
    #[arg(long, conflicts_with = "config")]
    canon: Option<PathBuf>,
    #[command(flatten)]
    encode: EncodeArgs,
}

#[derive(Args)]
struct PlanetArgs {
    /// Planet config (TOML, with an optional [lighting] table)
    config: Option<PathBuf>,
    /// Preset to use when the config sets none (see `spacegen presets`)
    #[arg(long)]
    kind: Option<PlanetKind>,
    #[arg(long)]
    seed: Option<u64>,
    #[arg(short, long, default_value = "planet.webp")]
    output: PathBuf,
    /// Planet diameter in pixels (rings and halo extend beyond it)
    #[arg(long, default_value_t = 1024)]
    size: u32,
    #[arg(long, default_value_t = 2)]
    supersample: u32,
    /// Add default rings
    #[arg(long)]
    rings: bool,
    /// Light phase angle in degrees (0 = fully lit, 90 = half lit)
    #[arg(long)]
    phase: Option<f32>,
    /// Render over a starfield instead of a transparent background
    #[arg(long)]
    opaque: bool,
    /// Also save the equirectangular texture used
    #[arg(long)]
    texture: Option<PathBuf>,
    #[command(flatten)]
    encode: EncodeArgs,
}

#[derive(Args)]
struct TextureArgs {
    /// Planet config (TOML)
    config: Option<PathBuf>,
    /// Preset to use when the config sets none
    #[arg(long)]
    kind: Option<PlanetKind>,
    #[arg(long)]
    seed: Option<u64>,
    #[arg(short, long, default_value = "texture.webp")]
    output: PathBuf,
    /// Texture width in pixels (height = width / 2)
    #[arg(long, default_value_t = 2048)]
    width: u32,
    /// Also write height, specular and cloud maps next to the output
    #[arg(long)]
    maps: bool,
    #[command(flatten)]
    encode: EncodeArgs,
}

#[derive(Args)]
struct AsteroidArgs {
    #[arg(long)]
    seed: Option<u64>,
    #[arg(short, long, default_value = "asteroid.webp")]
    output: PathBuf,
    /// Bounding diameter in pixels
    #[arg(long, default_value_t = 512)]
    size: u32,
    /// Rock color (#rrggbb)
    #[arg(long)]
    color: Option<String>,
    /// Large-scale shape deformation
    #[arg(long, default_value_t = 0.35)]
    lumpiness: f32,
    /// Stretch along one axis (1 = round)
    #[arg(long, default_value_t = 1.35)]
    elongation: f32,
    /// Crater density (0-1)
    #[arg(long, default_value_t = 0.4)]
    craters: f32,
    /// Light phase angle in degrees
    #[arg(long)]
    phase: Option<f32>,
    #[arg(long, default_value_t = 2)]
    supersample: u32,
    /// Render over a starfield instead of a transparent background
    #[arg(long)]
    opaque: bool,
    #[command(flatten)]
    encode: EncodeArgs,
}

#[derive(Args)]
struct NebulaArgs {
    /// Nebula scene config (TOML). Without it, random layers are generated.
    config: Option<PathBuf>,
    #[arg(long)]
    seed: Option<u64>,
    #[arg(short, long, default_value = "nebula.webp")]
    output: PathBuf,
    #[arg(long, default_value_t = 1920)]
    width: u32,
    #[arg(long, default_value_t = 1080)]
    height: u32,
    /// Skip the starfield
    #[arg(long)]
    no_stars: bool,
    #[command(flatten)]
    encode: EncodeArgs,
}

#[derive(Args)]
struct GalaxyArgs {
    #[arg(long, default_value_t = 1)]
    seed: u64,
    #[arg(short, long, default_value = "galaxy.webp")]
    output: PathBuf,
    /// Width and height in pixels (the image is square)
    #[arg(long, default_value_t = 4096)]
    size: u32,
    /// Center of the galaxy, as fractions of the width and height
    #[arg(long, default_value_t = 0.5)]
    center_x: f32,
    #[arg(long, default_value_t = 0.5)]
    center_y: f32,
    /// Outer edge of the disc, as a fraction of the width
    #[arg(long, default_value_t = 0.48)]
    radius: f32,
    #[arg(long, default_value_t = 4)]
    arms: u32,
    /// Arm pitch angle in degrees
    #[arg(long, default_value_t = 21.0)]
    pitch: f32,
    /// Turns the arm pattern, in degrees
    #[arg(long, default_value_t = 0.0)]
    rotation: f32,
    #[command(flatten)]
    encode: EncodeArgs,
}

fn cmd_galaxy(a: GalaxyArgs) -> Result<()> {
    let started = Instant::now();
    check_size(a.size, a.size)?;
    let params = galaxy::GalaxyParams {
        seed: a.seed,
        center: [a.center_x, a.center_y],
        radius: a.radius,
        arms: a.arms,
        pitch: a.pitch,
        rotation: a.rotation,
        ..Default::default()
    };
    let canvas = galaxy::render(&params, a.size as usize, a.size as usize);
    let bytes = output::write_rgb(&a.output, &canvas.to_rgb8(true), a.size, a.size, a.encode.options())?;
    report(&a.output, a.size, a.size, bytes, started);
    Ok(())
}

fn main() {
    if let Err(e) = run(Cli::parse()) {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Command::System(a) => cmd_system(a),
        Command::Planet(a) => cmd_planet(a),
        Command::Texture(a) => cmd_texture(a),
        Command::Asteroid(a) => cmd_asteroid(a),
        Command::Nebula(a) => cmd_nebula(a),
        Command::Galaxy(a) => cmd_galaxy(a),
        Command::Example { kind } => {
            print!(
                "{}",
                match kind {
                    ExampleKind::System => EXAMPLE_SYSTEM,
                    ExampleKind::Planet => EXAMPLE_PLANET,
                    ExampleKind::Nebula => EXAMPLE_NEBULA,
                }
            );
            Ok(())
        }
        Command::Presets => {
            for k in PlanetKind::ALL {
                let zone = match k.temperature_range() {
                    (lo, hi) if lo <= 0.0 && hi >= 5000.0 => "any orbit".to_string(),
                    (lo, hi) if hi >= 5000.0 => format!("{lo:.0} K and up"),
                    (lo, hi) if lo <= 0.0 => format!("up to {hi:.0} K"),
                    (lo, hi) => format!("{lo:.0}-{hi:.0} K"),
                };
                println!("{:<13} {:<15} {}", k.name(), zone, k.description());
            }
            Ok(())
        }
    }
}

/// A clock-based seed for "surprise me" runs.
fn time_seed() -> u64 {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    ((nanos as u64) ^ ((nanos >> 64) as u64)) & ((1 << 52) - 1)
}

/// The given seed, or a fresh one that is printed so the run can be reproduced.
fn seed_or_random(seed: Option<u64>) -> u64 {
    seed.unwrap_or_else(|| {
        let s = time_seed();
        eprintln!("seed: {s}");
        s
    })
}

fn read(path: &Path) -> Result<String> {
    std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))
}

fn report(path: &Path, w: u32, h: u32, bytes: usize, started: Instant) {
    eprintln!(
        "wrote {} ({w}x{h}, {} KiB) in {:.2} s",
        path.display(),
        bytes.div_ceil(1024),
        started.elapsed().as_secs_f32()
    );
}

fn check_size(w: u32, h: u32) -> Result<()> {
    if w == 0 || h == 0 || w > MAX_DIMENSION || h > MAX_DIMENSION {
        bail!("image size must be 1..={MAX_DIMENSION} pixels per side, got {w}x{h}");
    }
    Ok(())
}

fn cmd_system(a: SystemArgs) -> Result<()> {
    let started = Instant::now();
    let (mut cfg, base_dir) = match &a.config {
        Some(path) => {
            let cfg = config::parse_system(&read(path)?, a.seed).with_context(|| format!("in {}", path.display()))?;
            (cfg, path.parent().map(Path::to_path_buf))
        }
        None => match &a.canon {
            Some(path) => {
                let known: canon::Canon = serde_json::from_str(&read(path)?).with_context(|| format!("in {}", path.display()))?;
                let sys = canon::galaxy_system(seed_or_random(a.seed), &known);
                println!("{}", serde_json::to_string_pretty(&sys.data)?);
                (sys.config, None)
            }
            None => (random::random_system(seed_or_random(a.seed)), None),
        },
    };
    if let Some(w) = a.width {
        cfg.width = w;
    }
    if let Some(h) = a.height {
        cfg.height = h;
    }
    if let Some(t) = a.title {
        cfg.title = t;
    }
    if let Some(s) = a.subtitle {
        cfg.subtitle = s;
    }
    if let Some(s) = a.supersample {
        cfg.supersample = s;
    }
    cfg.validate()?;
    if let Some(path) = &a.dump_config {
        std::fs::write(path, config::to_toml(&cfg)?).with_context(|| format!("cannot write {}", path.display()))?;
        eprintln!("resolved config written to {}", path.display());
    }

    if !cfg.name.is_empty() {
        let sector = if cfg.sector.is_empty() { String::new() } else { format!(", {} sector", cfg.sector) };
        eprintln!("system: {}{sector}", cfg.name);
    }
    let out = system::render_system(&cfg, base_dir.as_deref())?;
    for w in &out.warnings {
        eprintln!("warning: {w}");
    }
    let encode_start = Instant::now();
    let rgb = out.canvas.to_rgb8(cfg.dither);
    let bytes = output::write_rgb(&a.output, &rgb, cfg.width, cfg.height, a.encode.options())?;
    for (name, d) in &out.timings {
        eprintln!("  {name:<20} {:>7.0} ms", d.as_secs_f64() * 1e3);
    }
    eprintln!("  {:<20} {:>7.0} ms", "encode", encode_start.elapsed().as_secs_f64() * 1e3);
    report(&a.output, cfg.width, cfg.height, bytes, started);
    Ok(())
}

fn load_planet(file: Option<&Path>, kind: Option<PlanetKind>, seed: Option<u64>) -> Result<(PlanetParams, Lighting)> {
    match file {
        Some(path) => config::parse_planet(&read(path)?, seed, kind).with_context(|| format!("in {}", path.display())),
        None => Ok((
            config::planet_from_kind(kind.unwrap_or_default(), seed_or_random(seed)),
            Lighting::default(),
        )),
    }
}

/// Writes a sprite as transparent RGBA, or flattened over a starfield.
fn write_sprite(path: &Path, sprite: &Sprite, opaque: bool, seed: u64, encode: EncodeArgs) -> Result<(usize, u32, u32)> {
    let (w, h) = (sprite.width as u32, sprite.height as u32);
    let bytes = if opaque {
        let mut canvas = Canvas::new(sprite.width, sprite.height, Color::hex("#030405").expect("valid color"));
        let stars = StarfieldParams {
            seed,
            ..Default::default()
        };
        starfield::render(&mut canvas, &stars, sprite.height as f32 / 1000.0);
        canvas.composite(sprite, 0, 0);
        output::write_rgb(path, &canvas.to_rgb8(true), w, h, encode.options())?
    } else {
        output::write_rgba(path, &sprite.to_rgba8(), w, h, encode.options())?
    };
    Ok((bytes, w, h))
}

fn cmd_planet(a: PlanetArgs) -> Result<()> {
    let started = Instant::now();
    let (mut params, mut lighting) = load_planet(a.config.as_deref(), a.kind, a.seed)?;
    if a.rings && params.rings.is_none() {
        params.rings = Some(RingParams::default());
        if params.inclination.abs() < 10.0 {
            params.inclination = 16.0;
        }
    }
    if let Some(p) = a.phase {
        lighting.phase = p;
    }
    let radius = a.size.max(2) as f32 / 2.0;
    let ss = a.supersample.clamp(1, 8) as usize;
    let tex = texture::generate(&params, texture::auto_width(radius * ss as f32));
    if let Some(path) = &a.texture {
        let c = tex.color_canvas(&params.clouds);
        let (w, h) = (c.width as u32, c.height as u32);
        let n = output::write_rgb(path, &c.to_rgb8(false), w, h, a.encode.options())?;
        report(path, w, h, n, started);
    }
    let body = planet::render_with_texture(&params, &tex, radius, &lighting, ss);
    let (bytes, w, h) = write_sprite(&a.output, &body.sprite, a.opaque, params.seed, a.encode)?;
    report(&a.output, w, h, bytes, started);
    Ok(())
}

fn cmd_texture(a: TextureArgs) -> Result<()> {
    let started = Instant::now();
    let (params, _) = load_planet(a.config.as_deref(), a.kind, a.seed)?;
    // Generation rounds to an even width; keep the result within WebP limits.
    let tex = texture::generate(&params, a.width.clamp(16, MAX_DIMENSION - 1) as usize);
    let (w, h) = (tex.width as u32, tex.height as u32);
    let color = tex.color_canvas(&params.clouds);
    let bytes = output::write_rgb(&a.output, &color.to_rgb8(false), w, h, a.encode.options())?;
    report(&a.output, w, h, bytes, started);
    if a.maps {
        type Channel = fn(&Texel) -> f32;
        let maps: [(&str, Channel); 6] = [
            ("height", |t| t.height),
            ("specular", |t| t.specular),
            ("clouds", |t| t.cloud),
            ("veil", |t| t.veil),
            ("lightning", |t| t.flash),
            ("lights", |t| t.lights),
        ];
        let lossless = WebpOptions {
            lossless: true,
            ..a.encode.options()
        };
        for (suffix, get) in maps {
            let stem = a.output.file_stem().and_then(|s| s.to_str()).unwrap_or("texture");
            let path = a.output.with_file_name(format!("{stem}_{suffix}.webp"));
            let n = output::write_rgb(&path, &tex.map_rgb8(get), w, h, lossless)?;
            report(&path, w, h, n, started);
        }
    }
    Ok(())
}

fn cmd_asteroid(a: AsteroidArgs) -> Result<()> {
    let started = Instant::now();
    let mut params = AsteroidParams {
        seed: seed_or_random(a.seed),
        lumpiness: a.lumpiness,
        elongation: a.elongation,
        craters: a.craters,
        ..Default::default()
    };
    if let Some(c) = &a.color {
        params.color = Color::hex(c).map_err(anyhow::Error::msg)?;
    }
    let mut lighting = Lighting::default();
    if let Some(p) = a.phase {
        lighting.phase = p;
    }
    check_size(a.size, a.size)?;
    let sprite = asteroid::render_asteroid(&params, a.size.max(4) as f32, &lighting, a.supersample.clamp(1, 8) as usize);
    let (bytes, w, h) = write_sprite(&a.output, &sprite, a.opaque, params.seed, a.encode)?;
    report(&a.output, w, h, bytes, started);
    Ok(())
}

fn cmd_nebula(a: NebulaArgs) -> Result<()> {
    let started = Instant::now();
    check_size(a.width, a.height)?;
    let scene = match &a.config {
        Some(path) => config::parse_nebula_scene(&read(path)?, a.seed).with_context(|| format!("in {}", path.display()))?,
        None => {
            let seed = seed_or_random(a.seed);
            let mut rng = Rng::new(seed);
            NebulaScene {
                seed,
                stars: StarfieldParams {
                    seed: rng.seed(),
                    ..Default::default()
                },
                nebulas: vec![random::random_nebula(&mut rng, 1.0), random::random_nebula(&mut rng, 0.5)],
                ..Default::default()
            }
        }
    };
    let mut canvas = Canvas::new(a.width as usize, a.height as usize, scene.background);
    let units = a.height as f32 / 1000.0;
    for layer in &scene.nebulas {
        nebula::render(&mut canvas, layer, units);
    }
    if !a.no_stars {
        starfield::render(&mut canvas, &scene.stars, units);
    }
    let bytes = output::write_rgb(&a.output, &canvas.to_rgb8(true), a.width, a.height, a.encode.options())?;
    report(&a.output, a.width, a.height, bytes, started);
    Ok(())
}
