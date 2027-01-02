//! The module under Wasmtime.

use std::fmt::{self, Debug};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use quillmark_latex::{TexEngine, TexFailure, TexJob, TexOutput};
use wasmtime::{
    Config, Engine, InstancePre, Linker, Module, Store, StoreLimits, StoreLimitsBuilder,
};
use wasmtime_wasi::p1::{WasiP1Ctx, add_to_linker_sync};
use wasmtime_wasi::p2::pipe::MemoryOutputPipe;
use wasmtime_wasi::{FsPerms, I32Exit, WasiCtxBuilder};

type Error = Box<dyn std::error::Error + Send + Sync>;

const FORMAT: &str = "latex.fmt";
/// The file Tectonic builds a format from.
const FORMAT_SOURCE: &str = "tectonic-format-latex.tex";
const LOG_BYTES: usize = 4 << 20;
const MEMORY_BYTES: usize = 1 << 30;
const TICK: Duration = Duration::from_millis(100);

/// The module and a bundle: one flat directory of every class, package and
/// font file, with the `latex.fmt` [`write_format`](Self::write_format) builds.
///
/// Each job runs in an instance of its own that sees its own files and the
/// bundle, and no network. One past the time limit is stopped, since a plate
/// can loop.
pub struct TectonicEngine {
    engine: Engine,
    instance: InstancePre<Host>,
    bundle: PathBuf,
    limit: Duration,
    stopped: Arc<AtomicBool>,
}

struct Host {
    wasi: WasiP1Ctx,
    limits: StoreLimits,
}

impl Debug for TectonicEngine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TectonicEngine")
            .field("bundle", &self.bundle)
            .finish_non_exhaustive()
    }
}

impl Drop for TectonicEngine {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
    }
}

impl TectonicEngine {
    /// Compile `module`, which takes seconds, for jobs of up to 30 seconds
    /// each.
    pub fn new(module: &Path, bundle: &Path) -> Result<Self, Error> {
        let mut config = Config::new();
        config.epoch_interruption(true);
        let engine = Engine::new(&config)?;
        let module = Module::from_file(&engine, module)?;
        let mut linker = Linker::new(&engine);
        add_to_linker_sync(&mut linker, |host: &mut Host| &mut host.wasi)?;
        let instance = linker.instantiate_pre(&module)?;
        let stopped = Arc::new(AtomicBool::new(false));
        std::thread::spawn({
            let (engine, stopped) = (engine.clone(), stopped.clone());
            move || {
                while !stopped.load(Ordering::Relaxed) {
                    std::thread::sleep(TICK);
                    engine.increment_epoch();
                }
            }
        });
        Ok(Self {
            engine,
            instance,
            bundle: bundle.to_path_buf(),
            limit: Duration::from_secs(30),
            stopped,
        })
    }

    pub fn with_time_limit(mut self, limit: Duration) -> Self {
        self.limit = limit;
        self
    }

    /// Build the bundle's `latex.fmt` from its own LaTeX files, which takes
    /// about ten seconds.
    pub fn write_format(&self) -> Result<(), Error> {
        std::fs::write(self.bundle.join(FORMAT_SOURCE), "\\input xelatex.ini\n")?;
        let dirs = Dirs::new()?;
        let limit = self.limit.max(Duration::from_secs(120));
        let (code, log) = self.run(&dirs, 0, limit, |store, instance| {
            instance
                .get_typed_func::<(), i32>(&mut *store, "tectonic_generate_format")?
                .call(&mut *store, ())
        });
        let built = std::fs::read_dir(dirs.cache.path())?
            .filter_map(|e| Some(e.ok()?.path()))
            .find(|p| p.extension().is_some_and(|e| e == "fmt"));
        match (code, built) {
            (Ok(0), Some(built)) => {
                std::fs::copy(built, self.bundle.join(FORMAT))?;
                Ok(())
            }
            (code, _) => Err(format!("no format was built ({code:?}): {log}").into()),
        }
    }

    fn run(
        &self,
        dirs: &Dirs,
        epoch: i64,
        limit: Duration,
        call: impl FnOnce(&mut Store<Host>, &wasmtime::Instance) -> wasmtime::Result<i32>,
    ) -> (Result<i32, String>, String) {
        let printed = MemoryOutputPipe::new(LOG_BYTES);
        let mut wasi = WasiCtxBuilder::new();
        wasi.env("TECTONIC_FONT_DIR", "/fonts")
            .env("TECTONIC_CACHE_DIR", "/cache")
            .env("SOURCE_DATE_EPOCH", epoch.to_string())
            .stdout(printed.clone())
            .stderr(printed.clone());
        let mounts: [(&Path, _, _); 5] = [
            (dirs.input.path(), "/input", FsPerms::ReadOnly),
            (dirs.output.path(), "/output", FsPerms::ReadWrite),
            (dirs.cache.path(), "/cache", FsPerms::ReadWrite),
            (&self.bundle, "/bundle", FsPerms::ReadOnly),
            (dirs.fonts.path(), "/fonts", FsPerms::ReadOnly),
        ];
        for (host, guest, perms) in mounts {
            if let Err(e) = wasi.preopened_dir(host, guest, perms) {
                return (Err(format!("{}: {e}", host.display())), String::new());
            }
        }
        let host = Host {
            wasi: wasi.build_p1(),
            limits: StoreLimitsBuilder::new().memory_size(MEMORY_BYTES).build(),
        };
        let mut store = Store::new(&self.engine, host);
        store.limiter(|host| &mut host.limits);
        store.set_epoch_deadline(limit.as_millis().div_ceil(TICK.as_millis()) as u64);
        let started = Instant::now();
        let code = self
            .instance
            .instantiate(&mut store)
            .and_then(|instance| call(&mut store, &instance))
            .or_else(|e| match e.downcast_ref::<I32Exit>() {
                Some(exit) => Ok(exit.0),
                None => Err(e),
            })
            .map_err(|e| {
                if started.elapsed() >= limit {
                    format!("TeX was stopped after {} s", limit.as_secs())
                } else {
                    format!("{e:?}")
                }
            });
        drop(store);
        let log = String::from_utf8_lossy(&printed.contents()).into_owned();
        (code, log)
    }
}

struct Dirs {
    input: tempfile::TempDir,
    /// The job's own fonts, which a plate names by family. The bundle's it
    /// names by file: XeTeX lists this directory, and Wasmtime lists one in
    /// time quadratic in its files.
    fonts: tempfile::TempDir,
    output: tempfile::TempDir,
    cache: tempfile::TempDir,
}

impl Dirs {
    fn new() -> std::io::Result<Self> {
        Ok(Self {
            input: tempfile::tempdir()?,
            fonts: tempfile::tempdir()?,
            output: tempfile::tempdir()?,
            cache: tempfile::tempdir()?,
        })
    }
}

fn is_font(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    [".otf", ".ttf", ".ttc"].iter().any(|e| name.ends_with(e))
}

/// `tectonic_compile`'s three paths, each a string of the module's memory.
fn compile(store: &mut Store<Host>, instance: &wasmtime::Instance) -> wasmtime::Result<i32> {
    let memory = instance
        .get_memory(&mut *store, "memory")
        .ok_or_else(|| wasmtime::format_err!("the module exports no memory"))?;
    let malloc = instance.get_typed_func::<i32, i32>(&mut *store, "malloc")?;
    let mut args = [0i32; 6];
    for (path, arg) in ["/input/main.tex", "/output", "/bundle"]
        .iter()
        .zip(args.chunks_mut(2))
    {
        let at = malloc.call(&mut *store, path.len() as i32)?;
        memory.write(&mut *store, at as usize, path.as_bytes())?;
        arg.copy_from_slice(&[at, path.len() as i32]);
    }
    instance
        .get_typed_func::<(i32, i32, i32, i32, i32, i32), i32>(&mut *store, "tectonic_compile")?
        .call(&mut *store, args.into())
}

impl TexEngine for TectonicEngine {
    fn typeset(&self, job: &TexJob) -> Result<TexOutput, TexFailure> {
        let host = |e: std::io::Error| TexFailure::Engine {
            message: format!("a TeX job could not use its directory: {e}"),
        };
        let dirs = Dirs::new().map_err(host)?;
        for (name, bytes) in &job.files {
            let path = dirs.input.path().join(name);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(host)?;
            }
            std::fs::write(&path, bytes).map_err(host)?;
            if let Some(font) = path.file_name().filter(|_| is_font(name)) {
                std::fs::write(dirs.fonts.path().join(font), bytes).map_err(host)?;
            }
        }
        let (code, log) = self.run(&dirs, job.epoch, self.limit, compile);
        match code {
            Ok(0) => Ok(TexOutput {
                pdf: std::fs::read(dirs.output.path().join("main.pdf")).map_err(host)?,
                log,
            }),
            Ok(_) => Err(TexFailure::Document { log }),
            Err(message) => {
                let skip = log.chars().count().saturating_sub(300);
                let tail: String = log.chars().skip(skip).collect();
                let message = format!("{message}; it last printed: {}", tail.trim());
                Err(TexFailure::Engine { message })
            }
        }
    }
}
