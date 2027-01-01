//! The live process list in a terminal.

use crate::{process_table, table::clean};
use crossterm::{
    cursor,
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute, queue,
    style::{Attribute, Print, SetAttribute},
    terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen},
};
use rtm_engine::Sampler;
use rtm_model::{Snapshot, total};
use rtm_view::{Layout, Query, SortKey, format};
use std::{
    io::{self, IsTerminal, Write},
    time::{Duration, Instant},
};

const INTERVAL: Duration = Duration::from_secs(1);

/// Puts the terminal back, also when an error ends the program.
struct Screen;

impl Screen {
    fn open() -> io::Result<Self> {
        terminal::enable_raw_mode()?;
        let screen = Self;
        execute!(io::stdout(), EnterAlternateScreen, cursor::Hide)?;
        Ok(screen)
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), cursor::Show, LeaveAlternateScreen);
        let _ = terminal::disable_raw_mode();
    }
}

pub fn run(mut query: Query, limit: Option<usize>) -> io::Result<()> {
    if !io::stdout().is_terminal() {
        return Err(io::Error::other(
            "`top` needs a terminal. Use `rtm list` instead.",
        ));
    }
    let mut sampler = Sampler::new(rtm_platform::backend()?);
    sampler.sample()?;
    let _screen = Screen::open()?;
    let mut next = Instant::now() + Duration::from_millis(250);
    let mut snapshot: Option<Snapshot> = None;
    loop {
        if let Some(snapshot) = &snapshot {
            draw(snapshot, &query, limit)?;
        }
        if event::poll(next.saturating_duration_since(Instant::now()))? {
            if let Event::Key(key) = event::read()?
                && key.kind == KeyEventKind::Press
            {
                let control = key.modifiers.contains(KeyModifiers::CONTROL);
                let sort = match key.code {
                    KeyCode::Char('c') if control => return Ok(()),
                    KeyCode::Char('q') | KeyCode::Esc => return Ok(()),
                    KeyCode::Char('c') => Some(SortKey::Cpu),
                    KeyCode::Char('m') => Some(SortKey::Memory),
                    KeyCode::Char('i') => Some(SortKey::Io),
                    KeyCode::Char('n') => Some(SortKey::Name),
                    KeyCode::Char('p') => Some(SortKey::Pid),
                    KeyCode::Char('l') => {
                        query.layout = match query.layout {
                            Layout::List => Layout::Apps,
                            Layout::Apps => Layout::Tree,
                            Layout::Tree | Layout::Users => Layout::List,
                        };
                        None
                    }
                    _ => None,
                };
                if let Some(sort) = sort {
                    (query.sort, query.descending) = (sort, sort.starts_descending());
                }
            }
        } else {
            snapshot = Some(sampler.sample()?);
            next = Instant::now() + INTERVAL;
        }
    }
}

fn draw(snapshot: &Snapshot, query: &Query, limit: Option<usize>) -> io::Result<()> {
    let (width, height) = terminal::size()?;
    let (read, write) = total(&snapshot.disks);
    let (received, sent) = total(&snapshot.networks);
    let mut summary = format!(
        "CPU {}   Memory {} of {}   Disk {} read, {} write   Network {} in, {} out",
        format::percent(snapshot.cpu),
        format::bytes(snapshot.memory.used),
        format::bytes(snapshot.memory.total),
        format::rate(read),
        format::rate(write),
        format::rate(received),
        format::rate(sent),
    );
    for (index, gpu) in snapshot.gpus.iter().enumerate() {
        if let Some(busy) = gpu.busy {
            summary += &format!("   GPU {index} {}", format::percent(busy));
        }
    }
    // The summary, the header and the help take three lines and an empty one.
    let visible = usize::from(height.saturating_sub(4));
    let table = process_table(snapshot, query, Some(limit.unwrap_or(visible).min(visible)));

    let mut out = io::BufWriter::new(io::stdout().lock());
    let cut = |text: &str| -> String { clean(text).chars().take(width.into()).collect() };
    queue!(
        out,
        cursor::MoveTo(0, 0),
        Print(cut(&summary)),
        Clear(ClearType::UntilNewLine)
    )?;
    let mut line = 2;
    queue!(out, cursor::MoveTo(0, 1), Clear(ClearType::UntilNewLine))?;
    for text in table.to_string().lines() {
        let attribute = if line == 2 {
            Attribute::Bold
        } else {
            Attribute::Reset
        };
        queue!(
            out,
            cursor::MoveTo(0, line),
            SetAttribute(attribute),
            Print(cut(text)),
            SetAttribute(Attribute::Reset),
            Clear(ClearType::UntilNewLine)
        )?;
        line += 1;
    }
    queue!(
        out,
        cursor::MoveTo(0, line),
        Clear(ClearType::FromCursorDown),
        cursor::MoveTo(0, height.saturating_sub(1)),
        SetAttribute(Attribute::Dim),
        Print(cut(
            "q quit   sort: c CPU, m memory, i I/O, n name, p PID   l layout"
        )),
        SetAttribute(Attribute::Reset)
    )?;
    out.flush()
}
