//! `spacegen ui`: the standalone editor.
//!
//! Serves the editor UI (embedded at build time, see `build.rs`) on
//! localhost, opens it in an app window, and renders natively for it on every
//! core: the same UI inside Foundry VTT renders with WebAssembly workers
//! instead. Requests are answered by a small built-in HTTP/1.1 server, one
//! thread per connection.
//!
//! API (POST, JSON body, header `X-Spacegen: 1`):
//!
//! | Path | Body | Answer |
//! | --- | --- | --- |
//! | `/api/body` | `{look, lighting, adjust?, radius, supersample}` | image |
//! | `/api/backdrop` | `{config, width, height}` | image |
//! | `/api/belt-library` | `{belt, lighting, lib_px}` | image (rocks stacked) |
//! | `/api/render` | `{config}` | image (the full map) |
//! | `/api/export` | `{config, quality, lossless}` | WebP file |
//!
//! Images are RGBA8 (sRGB, straight alpha). Every answer is an envelope: a
//! little-endian `u32` length, that many bytes of JSON metadata (`width`,
//! `height`, `warnings`), then the payload.

use anyhow::{anyhow, bail, Context, Result};
use serde::Deserialize;
use serde_json::json;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::process::Command;
use std::thread;

use space_system_generator::asteroid::{self, BeltParams};
use space_system_generator::canvas::Canvas;
use space_system_generator::output::{self, WebpOptions};
use space_system_generator::planet::{self, Lighting, PlanetParams};
use space_system_generator::system::{self, Adjust, FontSource, SystemConfig};

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/ui_files.rs"));
}

/// Largest request body accepted (configs are a few dozen KiB).
const MAX_BODY: usize = 16 << 20;

pub struct Options {
    pub port: u16,
    pub open: bool,
}

pub fn run(opts: Options) -> Result<()> {
    if !embedded::UI_FILES.iter().any(|(p, _)| *p == "index.html") {
        bail!("this build of spacegen has no editor UI: run scripts/build-ui.ps1, then rebuild");
    }
    let listener = TcpListener::bind(("127.0.0.1", opts.port))
        .or_else(|_| TcpListener::bind(("127.0.0.1", 0)))
        .context("cannot open a local port for the editor")?;
    let addr = listener.local_addr()?;
    let url = format!("http://{addr}/");
    eprintln!("Star system editor running at {url}");
    eprintln!("Keep this window open while you use it; close it (or press Ctrl+C) to quit.");
    if opts.open {
        open_window(&url);
    }
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        thread::spawn(move || {
            if let Err(e) = serve(&stream, addr) {
                eprintln!("request failed: {e:#}");
            }
        });
    }
    Ok(())
}

/// Opens `url` in a chromeless app window (Chrome or Edge), else in the
/// default browser.
fn open_window(url: &str) {
    let app = format!("--app={url}");
    let mut candidates: Vec<String> = Vec::new();
    if cfg!(windows) {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            candidates.push(format!(r"{local}\Google\Chrome\Application\chrome.exe"));
        }
        for base in [r"C:\Program Files", r"C:\Program Files (x86)"] {
            candidates.push(format!(r"{base}\Google\Chrome\Application\chrome.exe"));
            candidates.push(format!(r"{base}\Microsoft\Edge\Application\msedge.exe"));
        }
    } else if cfg!(target_os = "macos") {
        candidates.push("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome".into());
        candidates.push("/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge".into());
    } else {
        candidates.extend(["google-chrome", "chromium", "chromium-browser", "microsoft-edge"].map(String::from));
    }
    for exe in &candidates {
        let exists = !Path::new(exe).is_absolute() || Path::new(exe).exists();
        if exists && Command::new(exe).args([app.as_str(), "--window-size=1600,960"]).spawn().is_ok() {
            return;
        }
    }
    let opened = if cfg!(windows) {
        Command::new("cmd").args(["/C", "start", "", url]).spawn()
    } else if cfg!(target_os = "macos") {
        Command::new("open").arg(url).spawn()
    } else {
        Command::new("xdg-open").arg(url).spawn()
    };
    if opened.is_err() {
        eprintln!("open {url} in your browser");
    }
}

struct Request {
    method: String,
    path: String,
    host: String,
    spacegen: bool,
    body: Vec<u8>,
}

fn read_request(stream: &TcpStream) -> Result<Request> {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_string();
    let target = parts.next().unwrap_or("/");
    let path = target.split(['?', '#']).next().unwrap_or("/").to_string();
    let (mut host, mut spacegen, mut length) = (String::new(), false, 0usize);
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h)? == 0 || h == "\r\n" || h == "\n" {
            break;
        }
        if let Some((name, value)) = h.split_once(':') {
            let value = value.trim();
            match name.trim().to_ascii_lowercase().as_str() {
                "host" => host = value.to_string(),
                "x-spacegen" => spacegen = true,
                "content-length" => length = value.parse().unwrap_or(0),
                _ => {}
            }
        }
    }
    if length > MAX_BODY {
        bail!("request body too large ({length} bytes)");
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    Ok(Request {
        method,
        path,
        host,
        spacegen,
        body,
    })
}

fn respond(mut stream: &TcpStream, status: &str, content_type: &str, body: &[u8]) -> Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()?;
    Ok(())
}

fn content_type(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "wasm" => "application/wasm",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "webp" => "image/webp",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

fn serve(stream: &TcpStream, addr: SocketAddr) -> Result<()> {
    let req = read_request(stream)?;
    if let Some(api) = req.path.strip_prefix("/api/") {
        // Only this app may call the API: the host must be ours (no DNS
        // rebinding) and the custom header forces a CORS preflight on any
        // other site, which this server never grants.
        let ours = [format!("127.0.0.1:{}", addr.port()), format!("localhost:{}", addr.port())];
        if !ours.contains(&req.host) || (req.method == "POST" && !req.spacegen) {
            return respond(stream, "403 Forbidden", "text/plain", b"forbidden");
        }
        return match api_call(api, &req) {
            Ok(body) => respond(stream, "200 OK", "application/octet-stream", &body),
            Err(e) => respond(stream, "400 Bad Request", "text/plain; charset=utf-8", format!("{e:#}").as_bytes()),
        };
    }
    if req.method != "GET" {
        return respond(stream, "405 Method Not Allowed", "text/plain", b"method not allowed");
    }
    let rel = req.path.trim_start_matches('/');
    let rel = if rel.is_empty() { "index.html" } else { rel };
    // Development: SPACEGEN_UI_DIR serves the UI from disk instead of the
    // copy built into the binary.
    if let Some(dir) = std::env::var_os("SPACEGEN_UI_DIR") {
        let safe = rel.split('/').all(|s| !s.is_empty() && s != ".." && !s.contains(['\\', ':']));
        if !safe {
            return respond(stream, "404 Not Found", "text/plain", b"not found");
        }
        return match std::fs::read(std::path::Path::new(&dir).join(rel)) {
            Ok(bytes) => respond(stream, "200 OK", content_type(rel), &bytes),
            Err(_) => respond(stream, "404 Not Found", "text/plain", b"not found"),
        };
    }
    match embedded::UI_FILES.iter().find(|(p, _)| *p == rel) {
        Some((p, bytes)) => respond(stream, "200 OK", content_type(p), bytes),
        None => respond(stream, "404 Not Found", "text/plain", b"not found"),
    }
}

/// An answer: JSON metadata, then the payload.
fn envelope(meta: serde_json::Value, payload: &[u8]) -> Vec<u8> {
    let meta = meta.to_string();
    let mut out = Vec::with_capacity(4 + meta.len() + payload.len());
    out.extend_from_slice(&(meta.len() as u32).to_le_bytes());
    out.extend_from_slice(meta.as_bytes());
    out.extend_from_slice(payload);
    out
}

fn image(width: usize, height: usize, rgba: &[u8], warnings: &[String]) -> Vec<u8> {
    envelope(json!({ "width": width, "height": height, "warnings": warnings }), rgba)
}

fn canvas_rgba(c: &Canvas, dither: bool) -> Vec<u8> {
    let rgb = c.to_rgb8(dither);
    let mut out = Vec::with_capacity(c.width * c.height * 4);
    for &[r, g, b] in rgb.as_chunks::<3>().0 {
        out.extend_from_slice(&[r, g, b, 255]);
    }
    out
}

fn parse<'a, T: Deserialize<'a>>(body: &'a [u8]) -> Result<T> {
    serde_json::from_slice(body).map_err(|e| anyhow!("invalid request: {e}"))
}

fn api_call(api: &str, req: &Request) -> Result<Vec<u8>> {
    match api {
        "version" => Ok(envelope(
            json!({
                "version": env!("CARGO_PKG_VERSION"),
                "native": true,
                "threads": thread::available_parallelism().map_or(1, |n| n.get()),
            }),
            &[],
        )),
        "body" => {
            #[derive(Deserialize)]
            struct Args {
                look: PlanetParams,
                lighting: Lighting,
                adjust: Option<Adjust>,
                radius: f32,
                supersample: u32,
            }
            let mut a: Args = parse(&req.body)?;
            if let Some(adjust) = &a.adjust {
                adjust.apply(&mut a.look);
            }
            let r = a.radius.clamp(1.0, 4096.0);
            let body = planet::render_planet(&a.look, r, &a.lighting, system::supersample_for(a.supersample, r));
            let s = &body.sprite;
            Ok(image(s.width, s.height, &s.to_rgba8(), &[]))
        }
        "backdrop" => {
            #[derive(Deserialize)]
            struct Args {
                config: SystemConfig,
                width: u32,
                height: u32,
            }
            let a: Args = parse(&req.body)?;
            let (w, h) = (a.width.clamp(16, system::MAX_DIMENSION), a.height.clamp(16, system::MAX_DIMENSION));
            let c = system::render_backdrop(&a.config, w as usize, h as usize);
            Ok(image(c.width, c.height, &canvas_rgba(&c, a.config.dither), &[]))
        }
        "belt-library" => {
            #[derive(Deserialize)]
            struct Args {
                belt: BeltParams,
                lighting: Lighting,
                lib_px: f32,
            }
            let a: Args = parse(&req.body)?;
            let lib = asteroid::belt_library(&a.belt, a.lib_px.clamp(4.0, 512.0), &a.lighting);
            let side = lib.first().map_or(1, |s| s.width);
            let rgba: Vec<u8> = lib.iter().flat_map(|s| s.to_rgba8()).collect();
            Ok(image(side, side * lib.len(), &rgba, &[]))
        }
        "render" | "export" => {
            #[derive(Deserialize)]
            struct Args {
                config: SystemConfig,
                #[serde(default)]
                quality: Option<f32>,
                #[serde(default)]
                lossless: bool,
            }
            let a: Args = parse(&req.body)?;
            a.config.validate()?;
            let cfg = a.config;
            let out = system::render_system_with(&cfg, FontSource::Files(None))?;
            let (w, h) = (out.canvas.width, out.canvas.height);
            if api == "render" {
                return Ok(image(w, h, &canvas_rgba(&out.canvas, cfg.dither), &out.warnings));
            }
            let opts = WebpOptions {
                quality: a.quality.unwrap_or(90.0),
                lossless: a.lossless,
            };
            let webp = output::encode_rgb(&out.canvas.to_rgb8(cfg.dither), w as u32, h as u32, opts)?;
            Ok(envelope(json!({ "width": w, "height": h, "warnings": out.warnings }), &webp))
        }
        _ => bail!("unknown API call '{api}'"),
    }
}
