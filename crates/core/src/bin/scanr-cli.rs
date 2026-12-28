//! A small command line front end, mainly for testing and measuring the engine without the interface.

use scanr_core::document::{ExportOptions, Page, Session, export_pdf};
use scanr_core::page::Rotation;
use scanr_core::scanner::{ColorMode, Command, Event, Scanner, Settings};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::channel;
use std::time::Instant;

const USAGE: &str = "usage: scanr-cli list
       scanr-cli info DEVICE
       scanr-cli scan DEVICE OUTPUT.pdf [--dpi N] [--mode color|gray|bw] [--source NAME] [--size WxH in mm] [--ocr LANGS] [--reduce]";

fn memory(field: &str) -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    status.lines().find_map(|l| l.strip_prefix(field)?.trim_start_matches(':').split_whitespace().next()?.parse().ok()).unwrap_or(0) / 1024
}

fn main() {
    if let Err(message) = run() {
        eprintln!("{message}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let base = std::env::temp_dir().join("scanr-cli");
    let session = Session::create(&base).map_err(|e| e.to_string())?;
    let (sender, events) = channel();
    let scanner = Scanner::spawn(session.folder().into(), Default::default(), move |event| {
        let _ = sender.send((Instant::now(), event));
    });
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["list"] => {
            scanner.send(Command::FindDevices);
            if let Ok((_, Event::Devices(devices))) = events.recv() {
                for d in devices.map_err(|e| e.to_string())? {
                    println!("{}\t{} {}", d.name, d.vendor, d.model);
                }
            }
            Ok(())
        }
        ["info", device] => {
            scanner.send(Command::Select((*device).into()));
            if let Ok((_, Event::Selected(capabilities))) = events.recv() {
                println!("{:#?}", capabilities.map_err(|e| e.to_string())?);
            }
            Ok(())
        }
        ["scan", device, output, rest @ ..] => {
            let mut settings =
                Settings { mode: ColorMode::Color, resolution: 300, source: None, size: Some((210.0, 297.0)), brightness: 0, contrast: 0 };
            let (mut languages, mut reduce) = (None, false);
            let mut rest = rest.iter();
            while let Some(option) = rest.next() {
                let mut value = || rest.next().copied().ok_or(format!("{option} needs a value"));
                match *option {
                    "--dpi" => settings.resolution = value()?.parse().map_err(|_| "invalid resolution")?,
                    "--mode" => {
                        settings.mode = match value()? {
                            "color" => ColorMode::Color,
                            "gray" => ColorMode::Gray,
                            "bw" => ColorMode::BlackWhite,
                            other => return Err(format!("unknown mode {other}")),
                        }
                    }
                    "--source" => settings.source = Some(value()?.into()),
                    "--size" => {
                        let (w, h) = value()?.split_once('x').ok_or("use WIDTHxHEIGHT")?;
                        settings.size = Some((w.parse().map_err(|_| "invalid width")?, h.parse().map_err(|_| "invalid height")?));
                    }
                    "--ocr" => languages = Some(value()?.to_owned()),
                    "--reduce" => reduce = true,
                    other => return Err(format!("unknown option {other}\n{USAGE}")),
                }
            }
            let begin = Instant::now();
            scanner.send(Command::Select((*device).into()));
            scanner.send(Command::Scan(settings));
            let mut pages = Vec::new();
            let mut first = None;
            let mut steps = 0;
            for (at, event) in events {
                match event {
                    Event::Selected(result) => {
                        result.map_err(|e| e.to_string())?;
                        eprintln!("opened after {:.2} s", (at - begin).as_secs_f64());
                    }
                    Event::Progress(p) => {
                        steps += 1;
                        if p > 0.0 && first.is_none() {
                            first = Some(at);
                            eprintln!("first rows after {:.2} s", (at - begin).as_secs_f64());
                        }
                    }
                    Event::Page(image) => {
                        let size = std::fs::metadata(&image.path).map_or(0, |m| m.len());
                        eprintln!(
                            "page {}×{} {} KB after {:.2} s, {steps} updates",
                            image.width,
                            image.height,
                            size / 1024,
                            (at - begin).as_secs_f64()
                        );
                        pages.push(Page { image, rotation: Rotation::None });
                    }
                    Event::Finished(result) => {
                        result.map_err(|e| e.to_string())?;
                        break;
                    }
                    Event::Devices(_) => {}
                }
            }
            let begin = Instant::now();
            let options = ExportOptions { title: "scanr-cli".into(), reduce, languages, work_folder: session.folder().into() };
            export_pdf(&pages, &PathBuf::from(output), &options, &AtomicBool::new(false), &|_| {}).map_err(|e| e.to_string())?;
            eprintln!("PDF written in {:.2} s, peak memory {} MB", begin.elapsed().as_secs_f64(), memory("VmHWM"));
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}
