use clap::{Parser, Subcommand, ValueEnum};
use std::fs::File;
use std::io::{self, BufReader, BufWriter};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "vcomp", about = "Bit-exact lossless file compressor (zstd-based)")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Compress a file (output is bit-exact recoverable). Also: compress:<level>
    Compress {
        #[arg(short, long, value_enum, default_value_t = Level::Balanced)]
        level: Level,
        /// Input file (quote paths with spaces)
        input: PathBuf,
        /// Output file [default: <input>.vcz next to the input]
        output: Option<PathBuf>,
    },
    /// Decompress back to the original, bit-identical file
    Decompress {
        /// Input .vcz file
        input: PathBuf,
        /// Output file [default: input path minus .vcz]
        output: Option<PathBuf>,
    },
    /// Re-encode to H.265 (visually lossless, NOT bit-exact, one-way). Also: shrink:<level>
    Shrink {
        #[arg(short, long, value_enum, default_value_t = Level::Balanced)]
        level: Level,
        /// Input video (quote paths with spaces)
        input: PathBuf,
        /// Output file [default: <input>_small.<ext> next to the input]
        output: Option<PathBuf>,
    },
}

#[derive(Copy, Clone, ValueEnum)]
enum Level {
    Fast,     // zstd 3
    Balanced, // zstd 12
    Max,      // zstd 19
}

impl Level {
    fn zstd(self) -> i32 {
        match self {
            Level::Fast => 3,
            Level::Balanced => 12,
            Level::Max => 19,
        }
    }

    /// (crf, preset): max = smallest file, slowest encode
    fn x265(self) -> (&'static str, &'static str) {
        match self {
            Level::Fast => ("20", "fast"),
            Level::Balanced => ("21", "medium"),
            Level::Max => ("23", "slow"),
        }
    }
}

fn append_ext(p: &std::path::Path, suffix: &str) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

fn report(input: &std::path::Path, output: &std::path::Path, note: &str) -> io::Result<()> {
    let (i, o) = (std::fs::metadata(input)?.len(), std::fs::metadata(output)?.len());
    println!(
        "{} -> {} ({} -> {} bytes, {:.2}% of original){}",
        input.display(), output.display(), i, o,
        o as f64 / i as f64 * 100.0, note
    );
    Ok(())
}

fn probe_duration(input: &std::path::Path) -> Option<f64> {
    let out = std::process::Command::new("ffprobe")
        .args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"])
        .arg(input)
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

/// Reads ffmpeg -progress output and redraws one line: "42.3% | ETA 3m12s"
fn show_progress(pipe: impl io::Read, duration: Option<f64>) {
    use std::io::{BufRead, Write};
    let start = std::time::Instant::now();
    let mut last = String::new();
    for line in BufReader::new(pipe).lines().map_while(Result::ok) {
        // ponytail: out_time_ms is microseconds (historic ffmpeg quirk), same as out_time_us
        let Some(us) = line.strip_prefix("out_time_us=").or(line.strip_prefix("out_time_ms=")) else {
            continue;
        };
        if us == last {
            continue; // ffmpeg emits both keys per block
        }
        last = us.to_string();
        let done_secs = us.parse::<f64>().unwrap_or(0.0) / 1e6;
        let elapsed = start.elapsed().as_secs_f64();
        match duration {
            Some(d) if d > 0.0 && done_secs > 0.0 => {
                let pct = (done_secs / d * 100.0).min(100.0);
                let eta = (elapsed * (d - done_secs) / done_secs).max(0.0) as u64;
                print!("\r{:5.1}% | ETA {}m{:02}s   ", pct, eta / 60, eta % 60);
            }
            _ => print!("\rencoding... {:.0}s elapsed   ", elapsed),
        }
        let _ = io::stdout().flush();
    }
    println!("\r100.0% | done          ");
}

fn main() -> io::Result<()> {
    // ponytail: expand "compress:max" / "shrink:fast" into "compress --level max"
    let args = std::env::args().flat_map(|a| match a.split_once(':') {
        Some((cmd @ ("compress" | "shrink"), lvl)) => {
            vec![cmd.to_string(), "--level".into(), lvl.to_string()]
        }
        _ => vec![a],
    });
    match Cli::parse_from(args).cmd {
        Cmd::Compress { level, input, output } => {
            let output = output.unwrap_or_else(|| append_ext(&input, ".vcz"));
            let mut reader = BufReader::new(File::open(&input)?);
            let writer = BufWriter::new(File::create(&output)?);
            let mut enc = zstd::Encoder::new(writer, level.zstd())?;
            enc.include_checksum(true)?;
            enc.multithread(std::thread::available_parallelism()?.get() as u32)?;
            let mut enc = enc.auto_finish();
            io::copy(&mut reader, &mut enc)?;
            drop(enc);
            report(&input, &output, "")?;
        }
        Cmd::Decompress { input, output } => {
            let output = match output {
                Some(o) => o,
                None => match (input.extension(), input.file_stem()) {
                    (Some(e), Some(_)) if e == "vcz" => input.with_extension(""),
                    _ => return Err(io::Error::other(
                        "input has no .vcz extension; specify the output path",
                    )),
                },
            };
            // write to a temp file first so a corrupt archive can't clobber the target
            let tmp = append_ext(&output, ".tmp");
            let mut dec = zstd::Decoder::new(BufReader::new(File::open(&input)?))?;
            io::copy(&mut dec, &mut BufWriter::new(File::create(&tmp)?))?;
            std::fs::rename(&tmp, &output)?;
            println!("{} -> {}", input.display(), output.display());
        }
        Cmd::Shrink { level, input, output } => {
            let output = output.unwrap_or_else(|| {
                let ext = input.extension().and_then(|e| e.to_str()).unwrap_or("mp4");
                input.with_extension(format!("small.{ext}")) // ponytail: video.mp4 -> video.small.mp4
            });
            let (crf, preset) = level.x265();
            let duration = probe_duration(&input);
            let mut child = std::process::Command::new("ffmpeg")
                .arg("-y").arg("-i").arg(&input)
                .args(["-c:v", "libx265", "-crf", crf, "-preset", preset])
                .args(["-tag:v", "hvc1", "-c:a", "copy"])
                .args(["-loglevel", "error", "-nostats", "-progress", "pipe:1"])
                .arg(&output)
                .stdout(std::process::Stdio::piped())
                .spawn()
                .map_err(|e| io::Error::new(e.kind(), "ffmpeg not found — install it (brew/apt/choco install ffmpeg)"))?;
            show_progress(child.stdout.take().unwrap(), duration);
            if !child.wait()?.success() {
                return Err(io::Error::other("ffmpeg failed"));
            }
            report(&input, &output, " [visually lossless, not reversible]")?;
        }
    }
    Ok(())
}
