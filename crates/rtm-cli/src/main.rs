//! `rtm`, the command line task manager.

mod bench;
mod json;
mod reading;
mod table;
mod top;

use clap::{Args, Parser, Subcommand, ValueEnum};
use rtm_end::Target;
use rtm_end_wire::Verdict;
use rtm_engine::Sampler;
use rtm_model::{Action, Pid, Snapshot, total};
use rtm_simd::Needle;
use rtm_view::{Layout, Query, SortKey, format, rows};
use rustc_hash::FxHashSet;
use std::{
    io::{self, Write},
    process::ExitCode,
    thread::sleep,
    time::Duration,
};
use table::{Align, Table, cell};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Parser)]
#[command(
    name = "rtm",
    version,
    about = "Task manager for Linux, macOS and Windows"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Show a live process list (the default)
    Top(ListArgs),
    /// Print the processes once
    List {
        #[command(flatten)]
        list: ListArgs,
        /// Print JSON
        #[arg(long)]
        json: bool,
    },
    /// Print CPU, memory, disk and network use
    Status {
        /// Print JSON
        #[arg(long)]
        json: bool,
    },
    /// Print open ports and connections, and the processes that own them
    Ports {
        /// Only this local port
        port: Option<u16>,
        /// Only sockets that wait for connections
        #[arg(short, long)]
        listening: bool,
        /// Print JSON
        #[arg(long)]
        json: bool,
    },
    /// Print the raw counters once, as JSON for another program to compare
    Reading {
        /// Also list the open ports and connections
        #[arg(long)]
        ports: bool,
    },
    /// Ask processes to exit
    Kill {
        /// A process ID, or PID:START to end it only if it started then, as
        /// `rtm list --json` says
        #[arg(required = true, value_name = "PID[:START]")]
        pids: Vec<Target>,
        /// End them at once, without a chance to save
        #[arg(short, long)]
        force: bool,
        /// Also end every process that they started
        #[arg(short, long)]
        tree: bool,
        /// Print what became of each process as JSON
        #[arg(long)]
        json: bool,
    },
    /// Measure how fast this program reads and searches on this computer
    Bench,
}

#[derive(Args, Default)]
struct ListArgs {
    /// Only processes whose name, command, user or ID contains this text
    filter: Option<String>,
    #[arg(short, long, value_enum, default_value_t)]
    sort: Sort,
    /// How many rows to print. All of them by default
    #[arg(short = 'n', long)]
    limit: Option<usize>,
    #[arg(short, long, value_enum, default_value_t)]
    layout: LayoutArg,
}

#[derive(Clone, Copy, Default, ValueEnum)]
enum Sort {
    #[default]
    Cpu,
    Memory,
    Io,
    Name,
    Pid,
    User,
    Threads,
}

#[derive(Clone, Copy, Default, ValueEnum)]
enum LayoutArg {
    #[default]
    List,
    Apps,
    Tree,
}

impl ListArgs {
    fn query(&self) -> Query {
        let layout = match self.layout {
            LayoutArg::List => Layout::List,
            LayoutArg::Apps => Layout::Apps,
            LayoutArg::Tree => Layout::Tree,
        };
        let sort = match self.sort {
            Sort::Cpu => SortKey::Cpu,
            Sort::Memory => SortKey::Memory,
            Sort::Io => SortKey::Io,
            Sort::Name => SortKey::Name,
            Sort::Pid => SortKey::Pid,
            Sort::User => SortKey::User,
            Sort::Threads => SortKey::Threads,
        };
        Query {
            needle: Needle::new(self.filter.as_deref().unwrap_or("")),
            ..Query::new(layout, sort)
        }
    }
}

fn main() -> ExitCode {
    let command = Cli::parse()
        .command
        .unwrap_or_else(|| Command::Top(ListArgs::default()));
    match run(command) {
        Ok(code) => code,
        // The reader has gone, as in `rtm list | head`.
        Err(error)
            if error
                .downcast_ref::<io::Error>()
                .is_some_and(|error| error.kind() == io::ErrorKind::BrokenPipe) =>
        {
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("rtm: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(command: Command) -> Result<ExitCode> {
    match command {
        Command::Top(args) => top::run(args.query(), args.limit)?,
        Command::List { list, json } => {
            let snapshot = measure()?;
            let text = if json {
                json::processes(&snapshot, &list.query(), list.limit)?
            } else {
                process_table(&snapshot, &list.query(), list.limit).to_string()
            };
            print(&text)?;
        }
        Command::Status { json } => {
            let mut sampler = Sampler::new(rtm_platform::backend()?);
            let snapshot = measure_with(&mut sampler)?;
            let volumes = sampler.volumes();
            print(&if json {
                json::status(&snapshot, &volumes)?
            } else {
                status(&snapshot, &volumes)
            })?;
        }
        Command::Ports {
            port,
            listening,
            json,
        } => {
            let mut backend = rtm_platform::backend()?;
            let mut connections = backend.connections()?;
            connections.retain(|connection| {
                port.is_none_or(|port| connection.local.port() == port)
                    && (!listening || connection.state == "Listening")
            });
            connections.sort_by_key(|connection| (connection.local.port(), connection.pid));
            let snapshot = Sampler::new(backend).sample()?;
            let name = |pid: Option<Pid>| {
                snapshot
                    .processes
                    .iter()
                    .find(|process| Some(process.key.pid) == pid)
                    .map_or("", |process| &process.text.name)
            };
            if json {
                print(&json::connections(&connections, name)?)?;
            } else {
                let mut table = Table::new(&[
                    ("PROTO", Align::Left),
                    ("LOCAL", Align::Left),
                    ("REMOTE", Align::Left),
                    ("STATE", Align::Left),
                    ("PID", Align::Right),
                    ("NAME", Align::Left),
                ]);
                for connection in &connections {
                    table.row([
                        connection.protocol.label().into(),
                        connection.local.to_string(),
                        connection
                            .remote
                            .map(|remote| remote.to_string())
                            .unwrap_or_default(),
                        connection.state.into(),
                        connection
                            .pid
                            .map(|pid| pid.to_string())
                            .unwrap_or_default(),
                        name(connection.pid).into(),
                    ]);
                }
                print(&table.to_string())?;
            }
        }
        Command::Reading { ports } => print(&reading::read(ports)?)?,
        Command::Kill {
            pids,
            force,
            tree,
            json,
        } => return kill(&pids, force, tree, json),
        Command::Bench => print(&bench::run()?)?,
    }
    Ok(ExitCode::SUCCESS)
}

fn print(text: &str) -> io::Result<()> {
    let mut out = io::stdout().lock();
    out.write_all(text.as_bytes())?;
    out.flush()
}

/// Rates need two samples.
fn measure() -> io::Result<Snapshot> {
    measure_with(&mut Sampler::new(rtm_platform::backend()?))
}

fn measure_with(sampler: &mut Sampler) -> io::Result<Snapshot> {
    sampler.sample()?;
    sleep(Duration::from_millis(500));
    sampler.sample()
}

fn process_table(snapshot: &Snapshot, query: &Query, limit: Option<usize>) -> Table {
    let mut table = Table::new(&[
        ("PID", Align::Right),
        ("NAME", Align::Left),
        ("CPU", Align::Right),
        ("MEMORY", Align::Right),
        ("READ", Align::Right),
        ("WRITE", Align::Right),
        ("THREADS", Align::Right),
        ("USER", Align::Left),
        ("COMMAND", Align::Left),
    ]);
    let rows = rows(snapshot, query, &FxHashSet::default());
    for row in rows.iter().take(limit.unwrap_or(usize::MAX)) {
        let process = &snapshot.processes[row.index];
        let mut name = "  ".repeat(usize::from(row.depth)) + &process.text.name;
        if row.count > 1 {
            name += &format!(" ({})", row.count);
        }
        let io = row.totals.io;
        table.row([
            process.key.pid.to_string(),
            name,
            cell(row.totals.cpu, format::percent),
            cell(row.totals.memory, format::bytes),
            cell(io.map(|io| io.0), format::rate),
            cell(io.map(|io| io.1), format::rate),
            row.totals.threads.to_string(),
            process.text.user.clone(),
            process.text.command.clone(),
        ]);
    }
    table
}

fn status(snapshot: &Snapshot, volumes: &[rtm_model::Volume]) -> String {
    let memory = snapshot.memory;
    let (read, write) = total(&snapshot.disks);
    let (received, sent) = total(&snapshot.networks);
    let mut table = Table::new(&[("", Align::Left), ("", Align::Left)]);
    let used = |used, total| format!("{} of {}", format::bytes(used), format::bytes(total));
    table.row([
        "CPU".into(),
        format!(
            "{} on {} logical CPUs",
            format::percent(snapshot.cpu),
            snapshot.cores.len()
        ),
    ]);
    table.row(["Memory".into(), used(memory.used, memory.total)]);
    table.row(["Swap".into(), used(memory.swap_used, memory.swap_total)]);
    table.row([
        "Disk".into(),
        format!("read {}, write {}", format::rate(read), format::rate(write)),
    ]);
    table.row([
        "Network".into(),
        format!(
            "received {}, sent {}",
            format::rate(received),
            format::rate(sent)
        ),
    ]);
    for (index, gpu) in snapshot.gpus.iter().enumerate() {
        let mut values = vec![gpu.name.to_string()];
        values.extend(gpu.busy.map(format::percent));
        if let Some((now, most)) = gpu.vram_used.zip(gpu.vram_total) {
            values.push(format!("memory {}", used(now, most)));
        }
        values.extend(gpu.temperature.map(format::celsius));
        table.row([format!("GPU {index}"), values.join(", ")]);
    }
    for volume in volumes {
        table.row([
            volume.mount.clone(),
            used(volume.total - volume.free, volume.total),
        ]);
    }
    let threads: u32 = snapshot
        .processes
        .iter()
        .map(|process| process.threads)
        .sum();
    table.row([
        "Processes".into(),
        format!("{} with {threads} threads", snapshot.processes.len()),
    ]);
    table.without_header()
}

fn kill(targets: &[Target], force: bool, tree: bool, json: bool) -> Result<ExitCode> {
    let snapshot = Sampler::new(rtm_platform::backend()?).sample()?;
    let action = if force { Action::Kill } else { Action::End };
    let ended = rtm_end::end(&snapshot, targets, action, tree, |process, action| {
        rtm_platform::act(process.key, &process.text.name, process.kernel, action)
    });
    let code = if ended.iter().all(|one| one.result.is_ok()) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    };
    if json {
        let results: Vec<Verdict> = ended
            .into_iter()
            .map(|one| Verdict {
                pid: one.pid,
                start: one.start,
                result: one.result,
            })
            .collect();
        print(&(rtm_end_wire::answer(&results) + "\n"))?;
        return Ok(code);
    }
    for one in ended {
        let pid = one.pid;
        match (one.name, one.result) {
            (Some(name), Ok(())) => println!(
                "{pid} {}: {}",
                table::clean(&name),
                if force || cfg!(windows) {
                    "ended"
                } else {
                    "asked to exit"
                }
            ),
            (Some(name), Err(error)) => eprintln!("rtm: {pid} {}: {error}", table::clean(&name)),
            // With a start time, another process may well have the ID now.
            (None, Err(error)) if one.start.is_some() => eprintln!("rtm: {pid}: {error}"),
            (None, _) => eprintln!("rtm: {pid}: no such process"),
        }
    }
    Ok(code)
}
