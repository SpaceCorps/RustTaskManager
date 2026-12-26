//! Reads every process under `/proc`.

use crate::{parse, read_short};
use rtm_model::{Pid, ProcessKey, ProcessText, RawProcess};
use rustc_hash::FxHashMap;
use std::{
    ffi::CStr,
    fs::{self, File},
    io,
    os::unix::fs::MetadataExt,
    sync::Arc,
};

/// What stays the same between two samples of one process.
struct Known {
    start: u64,
    /// The kernel's short name, which changes when the process runs a new program.
    short_name: Vec<u8>,
    text: Arc<ProcessText>,
    /// `None` when too many files are open already.
    stat: Option<File>,
    io: Io,
    seen: u64,
}

enum Io {
    Open(File),
    /// Reopen for each sample, because too many files are open already.
    Reopen,
    /// Another user's process. The answer does not change, so ask once.
    Denied,
}

pub struct Processes {
    known: FxHashMap<Pid, Known>,
    users: FxHashMap<u32, String>,
    buffer: Vec<u8>,
    round: u64,
    open_files: usize,
    max_open_files: usize,
    ns_per_tick: u64,
    page_size: u64,
}

impl Processes {
    pub fn new() -> Self {
        // SAFETY: `sysconf` has no preconditions.
        let (ticks, page_size) = unsafe {
            (
                libc::sysconf(libc::_SC_CLK_TCK),
                libc::sysconf(libc::_SC_PAGESIZE),
            )
        };
        Self {
            known: FxHashMap::default(),
            users: FxHashMap::default(),
            buffer: Vec::new(),
            round: 0,
            open_files: 0,
            max_open_files: open_file_budget(),
            ns_per_tick: 1_000_000_000 / ticks.max(1) as u64,
            page_size: page_size.max(1) as u64,
        }
    }

    pub fn sample(&mut self, out: &mut Vec<RawProcess>) -> io::Result<()> {
        out.clear();
        self.round += 1;
        for entry in fs::read_dir("/proc")? {
            let name = entry?.file_name();
            if let Some(pid) = parse::number(name.as_encoded_bytes())
                && let Some(process) = self.read(pid as Pid)
            {
                out.push(process);
            }
        }
        let round = self.round;
        self.known.retain(|_, known| known.seen == round);
        self.open_files = self
            .known
            .values()
            .map(|known| {
                usize::from(known.stat.is_some()) + usize::from(matches!(known.io, Io::Open(_)))
            })
            .sum();
        Ok(())
    }

    /// `None` when the process exited since the directory was listed.
    fn read(&mut self, pid: Pid) -> Option<RawProcess> {
        let mut known = self.known.remove(&pid);
        // The open file belongs to the old process. Once that process exits,
        // reading fails, even if the kernel gave its ID to a new process.
        let kept = known.as_mut().and_then(|known| known.stat.take());
        let (file, length) = match kept {
            Some(file) => match read_short(&file, &mut self.buffer) {
                Ok(text) => {
                    let length = text.len();
                    (file, length)
                }
                Err(_) => self.open_stat(pid)?,
            },
            None => self.open_stat(pid)?,
        };
        let stat = parse::stat(&self.buffer[..length])?;
        let kernel = pid == 2 || stat.parent == 2;

        let mut known = match known {
            Some(known) if known.start == stat.start => known,
            _ => Known {
                start: stat.start,
                short_name: Vec::new(),
                text: Arc::default(),
                stat: None,
                io: if kernel { Io::Denied } else { Io::Reopen },
                seen: 0,
            },
        };
        if known.short_name != stat.name {
            known.short_name = stat.name.to_vec();
            known.text = Arc::new(read_text(pid, stat.name, kernel, &mut self.users));
        }
        let mut process = RawProcess {
            key: ProcessKey {
                pid,
                start: stat.start,
            },
            parent: stat.parent,
            text: Arc::clone(&known.text),
            state: stat.state,
            threads: stat.threads,
            cpu_ns: Some(stat.cpu_ticks * self.ns_per_tick),
            memory: Some(stat.memory_pages * self.page_size),
            io: None,
            priority: Some(stat.priority),
            kernel,
        };
        process.io = self.read_io(pid, &mut known.io);
        if self.open_files < self.max_open_files {
            self.open_files += 1;
            known.stat = Some(file);
        }
        known.seen = self.round;
        self.known.insert(pid, known);
        Some(process)
    }

    fn open_stat(&mut self, pid: Pid) -> Option<(File, usize)> {
        let file = File::open(format!("/proc/{pid}/stat")).ok()?;
        let length = read_short(&file, &mut self.buffer).ok()?.len();
        Some((file, length))
    }

    fn read_io(&mut self, pid: Pid, io: &mut Io) -> Option<(u64, u64)> {
        let opened;
        let file = match io {
            Io::Denied => return None,
            Io::Open(file) => &*file,
            Io::Reopen => {
                opened = match File::open(format!("/proc/{pid}/io")) {
                    Ok(file) => file,
                    Err(error) => {
                        if error.kind() == io::ErrorKind::PermissionDenied {
                            *io = Io::Denied;
                        }
                        return None;
                    }
                };
                &opened
            }
        };
        let result = read_short(file, &mut self.buffer).map(parse::io);
        match (&result, &*io) {
            (Err(error), _) if error.kind() == io::ErrorKind::PermissionDenied => *io = Io::Denied,
            (Ok(_), Io::Reopen) if self.open_files < self.max_open_files => {
                self.open_files += 1;
                if let Ok(file) = File::open(format!("/proc/{pid}/io")) {
                    *io = Io::Open(file);
                }
            }
            _ => {}
        }
        result.ok().flatten()
    }
}

/// How many `/proc` files may stay open. Half of the limit is left for the rest
/// of the program.
fn open_file_budget() -> usize {
    let mut limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: `limit` is a valid place to write the answer.
    unsafe {
        if libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) != 0 {
            return 0;
        }
    }
    (limit.rlim_cur / 2).min(16_384) as usize
}

fn read_text(
    pid: Pid,
    short_name: &[u8],
    kernel: bool,
    users: &mut FxHashMap<u32, String>,
) -> ProcessText {
    let short_name = String::from_utf8_lossy(short_name).into_owned();
    let raw = if kernel {
        Vec::new()
    } else {
        fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default()
    };
    let user = fs::metadata(format!("/proc/{pid}"))
        .map(|metadata| {
            let uid = metadata.uid();
            users.entry(uid).or_insert_with(|| user_name(uid)).clone()
        })
        .unwrap_or_default();
    ProcessText {
        name: full_name(&short_name, &raw),
        description: String::new(),
        path: fs::read_link(format!("/proc/{pid}/exe"))
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default(),
        command: command_line(&raw),
        user,
    }
}

/// The kernel cuts names to 15 bytes. The program path has the rest.
fn full_name(short_name: &str, command_line: &[u8]) -> String {
    if short_name.len() >= 15 {
        let program = command_line.split(|&byte| byte == 0).next().unwrap_or(b"");
        let program = String::from_utf8_lossy(program);
        let file = program.rsplit('/').next().unwrap_or("");
        if file.starts_with(short_name) {
            return file.to_owned();
        }
    }
    short_name.to_owned()
}

fn command_line(raw: &[u8]) -> String {
    let end = raw
        .iter()
        .rposition(|&byte| byte != 0)
        .map_or(0, |last| last + 1);
    let spaced: Vec<u8> = raw[..end]
        .iter()
        .map(|&byte| if byte < b' ' { b' ' } else { byte })
        .collect();
    String::from_utf8_lossy(&spaced).into_owned()
}

fn user_name(uid: u32) -> String {
    let mut buffer = vec![0; 16 * 1024];
    // SAFETY: `passwd` only holds numbers and pointers, for which zero is valid.
    let mut entry: libc::passwd = unsafe { std::mem::zeroed() };
    let mut found = std::ptr::null_mut();
    // SAFETY: every pointer is valid for the call, and the size is the buffer's.
    let code = unsafe {
        libc::getpwuid_r(
            uid,
            &mut entry,
            buffer.as_mut_ptr(),
            buffer.len(),
            &mut found,
        )
    };
    if code != 0 || found.is_null() || entry.pw_name.is_null() {
        return uid.to_string();
    }
    // SAFETY: on success the name is a C string inside `buffer`, still alive.
    unsafe { CStr::from_ptr(entry.pw_name) }
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_names_come_from_the_command_line() {
        let command = b"/usr/lib/systemd/systemd-timesyncd\0--flag\0";
        assert_eq!(full_name("systemd-timesyn", command), "systemd-timesyncd");
        assert_eq!(full_name("bash", b"/bin/other\0"), "bash");
        assert_eq!(
            full_name("fifteen-letters", b"/bin/other\0"),
            "fifteen-letters"
        );
    }

    #[test]
    fn command_lines_are_joined_with_spaces() {
        assert_eq!(command_line(b"a\0b c\0\0"), "a b c");
        assert_eq!(command_line(b""), "");
    }
}
