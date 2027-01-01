//! Turns a snapshot into the rows of the process list.

use rtm_model::{Pid, Process, ProcessKey, Snapshot};
use rtm_simd::Needle;
use rustc_hash::{FxHashMap, FxHashSet};
use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SortKey {
    Name,
    Pid,
    User,
    #[default]
    Cpu,
    Memory,
    Io,
    Threads,
}

impl SortKey {
    /// Text goes up from A, and numbers go down from the largest.
    pub fn starts_descending(self) -> bool {
        !matches!(self, Self::Name | Self::Pid | Self::User)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Layout {
    /// One row for all processes with the same name.
    #[default]
    Apps,
    List,
    /// Each process below the one that started it.
    Tree,
    /// One row for each user, with the processes of the user below it.
    Users,
}

#[derive(Clone, Debug)]
pub struct Query {
    pub needle: Needle,
    pub sort: SortKey,
    pub descending: bool,
    pub layout: Layout,
    pub show_kernel: bool,
}

impl Query {
    pub fn new(layout: Layout, sort: SortKey) -> Self {
        Self {
            needle: Needle::new(""),
            sort,
            descending: sort.starts_descending(),
            layout,
            show_kernel: true,
        }
    }

    /// Whether a process matches the search, by name, command, user or ID.
    fn matches(&self, process: &Process) -> bool {
        self.needle.is_in(&process.text.name)
            || self.needle.is_in(&process.text.description)
            || self.needle.is_in(&process.text.command)
            || self.needle.is_in(&process.text.user)
            || self.needle.is_in(itoa(process.key.pid, &mut [0; 10]))
    }
}

/// The digits of a process ID without an allocation, because the search tries
/// this for every process.
fn itoa(mut value: Pid, buffer: &mut [u8; 10]) -> &str {
    let mut start = buffer.len();
    loop {
        start -= 1;
        buffer[start] = b'0' + (value % 10) as u8;
        value /= 10;
        if value == 0 {
            return str::from_utf8(&buffer[start..]).unwrap_or("");
        }
    }
}

/// The sum over the processes that one row stands for. A value is `None` when
/// it is unknown for all of them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Totals {
    pub cpu: Option<f32>,
    pub memory: Option<u64>,
    pub io: Option<(u64, u64)>,
    pub threads: u32,
}

impl Totals {
    fn of(process: &Process) -> Self {
        Self {
            cpu: process.cpu,
            memory: process.memory,
            io: process.io,
            threads: process.threads,
        }
    }

    fn add(&mut self, other: &Self) {
        fn sum<T: Copy>(a: Option<T>, b: Option<T>, add: impl Fn(T, T) -> T) -> Option<T> {
            match (a, b) {
                (Some(a), Some(b)) => Some(add(a, b)),
                (a, b) => a.or(b),
            }
        }
        self.cpu = sum(self.cpu, other.cpu, |a, b| a + b);
        self.memory = sum(self.memory, other.memory, |a, b| a + b);
        self.io = sum(self.io, other.io, |a, b| (a.0 + b.0, a.1 + b.1));
        self.threads += other.threads;
    }

    fn io_sum(&self) -> Option<u64> {
        self.io.map(|(read, write)| read + write)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    /// Position in `Snapshot::processes`. For a group, its first process.
    pub index: usize,
    pub depth: u16,
    /// How many processes the row stands for. More than one for a group, and
    /// for a closed branch of the tree.
    pub count: u32,
    /// `None` when there is nothing to open.
    pub open: Option<bool>,
    /// The row is an app, and not one process.
    pub group: bool,
    pub totals: Totals,
}

/// `toggled` holds the rows whose open state differs from the default. Groups
/// start closed, and the tree starts open.
pub fn rows(snapshot: &Snapshot, query: &Query, toggled: &FxHashSet<ProcessKey>) -> Vec<Row> {
    let processes = &snapshot.processes;
    let mut shown: Vec<usize> = (0..processes.len())
        .filter(|&index| query.show_kernel || !processes[index].kernel)
        .collect();
    if query.layout == Layout::Tree {
        return tree(processes, query, toggled, &shown);
    }
    if !query.needle.is_empty() {
        shown.retain(|&index| query.matches(&processes[index]));
    }
    match query.layout {
        Layout::Apps => {
            return groups(processes, query, toggled, &shown, 2, |process| {
                &process.text.name
            });
        }
        Layout::Users => {
            return groups(processes, query, toggled, &shown, 1, |process| {
                &process.text.user
            });
        }
        Layout::List | Layout::Tree => {}
    }
    let mut rows: Vec<Row> = shown
        .iter()
        .map(|&index| single(processes, index, 0))
        .collect();
    sort(&mut rows, processes, query);
    rows
}

fn single(processes: &[Process], index: usize, depth: u16) -> Row {
    Row {
        index,
        depth,
        count: 1,
        open: None,
        group: false,
        totals: Totals::of(&processes[index]),
    }
}

fn sort(rows: &mut [Row], processes: &[Process], query: &Query) {
    rows.sort_unstable_by(|a, b| {
        let (left, right) = (&processes[a.index], &processes[b.index]);
        let order = match query.sort {
            SortKey::Name => names(left.text.title(), right.text.title()),
            SortKey::Pid => left.key.pid.cmp(&right.key.pid),
            SortKey::User => names(&left.text.user, &right.text.user),
            SortKey::Cpu => a
                .totals
                .cpu
                .unwrap_or(-1.0)
                .total_cmp(&b.totals.cpu.unwrap_or(-1.0)),
            SortKey::Memory => a.totals.memory.cmp(&b.totals.memory),
            SortKey::Io => a.totals.io_sum().cmp(&b.totals.io_sum()),
            SortKey::Threads => a.totals.threads.cmp(&b.totals.threads),
        };
        let order = if query.descending {
            order.reverse()
        } else {
            order
        };
        // Equal rows keep their place between samples. Among idle processes the
        // larger one is more interesting.
        order
            .then_with(|| b.totals.memory.cmp(&a.totals.memory))
            .then_with(|| left.key.pid.cmp(&right.key.pid))
    });
}

/// Compares without case and without an allocation.
fn names(a: &str, b: &str) -> Ordering {
    a.bytes()
        .map(|byte| byte.to_ascii_lowercase())
        .cmp(b.bytes().map(|byte| byte.to_ascii_lowercase()))
}

/// Joins processes with the same `name`, when there are at least `smallest`.
fn groups<'a>(
    processes: &'a [Process],
    query: &Query,
    toggled: &FxHashSet<ProcessKey>,
    shown: &[usize],
    smallest: usize,
    name: impl Fn(&'a Process) -> &'a str,
) -> Vec<Row> {
    let mut members: FxHashMap<&str, Vec<usize>> = FxHashMap::default();
    for &index in shown {
        members
            .entry(name(&processes[index]))
            .or_default()
            .push(index);
    }
    let mut groups: Vec<Row> = members
        .values_mut()
        .map(|members| {
            // The oldest process stands for the group, so it stays the same.
            members.sort_unstable_by_key(|&index| {
                let key = processes[index].key;
                (key.start, key.pid)
            });
            let mut row = single(processes, members[0], 0);
            for &index in &members[1..] {
                row.totals.add(&Totals::of(&processes[index]));
            }
            if members.len() >= smallest {
                row.group = true;
                row.count = members.len() as u32;
                row.open = Some(toggled.contains(&processes[members[0]].key));
            }
            row
        })
        .collect();
    sort(&mut groups, processes, query);
    let mut rows = Vec::with_capacity(groups.len());
    for group in groups {
        rows.push(group);
        if group.open == Some(true) {
            let mut children: Vec<Row> = members[name(&processes[group.index])]
                .iter()
                .map(|&index| single(processes, index, 1))
                .collect();
            sort(&mut children, processes, query);
            rows.append(&mut children);
        }
    }
    rows
}

/// The direct children of every process, by position.
struct Family {
    children: FxHashMap<usize, Vec<usize>>,
    roots: Vec<usize>,
}

impl Family {
    fn new(processes: &[Process], shown: &[usize]) -> Self {
        let positions: FxHashMap<Pid, usize> = shown
            .iter()
            .map(|&index| (processes[index].key.pid, index))
            .collect();
        let mut family = Self {
            children: FxHashMap::default(),
            roots: Vec::new(),
        };
        for &index in shown {
            let child = &processes[index];
            // The parent may have exited, and its ID may belong to a newer
            // process. A real parent is always older, which also rules out loops.
            let parent = positions.get(&child.parent).copied().filter(|&parent| {
                let parent = processes[parent].key;
                (parent.start, parent.pid) < (child.key.start, child.key.pid)
            });
            match parent {
                Some(parent) => family.children.entry(parent).or_default().push(index),
                None => family.roots.push(index),
            }
        }
        family
    }

    fn children(&self, index: usize) -> &[usize] {
        self.children.get(&index).map_or(&[], Vec::as_slice)
    }

    /// Every process with its ancestors before it.
    fn top_down(&self) -> Vec<usize> {
        let mut order = self.roots.clone();
        let mut next = 0;
        while next < order.len() {
            order.extend_from_slice(self.children(order[next]));
            next += 1;
        }
        order
    }
}

fn tree(
    processes: &[Process],
    query: &Query,
    toggled: &FxHashSet<ProcessKey>,
    shown: &[usize],
) -> Vec<Row> {
    let family = Family::new(processes, shown);
    // The whole branch below each process, summed up from the leaves.
    let mut branches: FxHashMap<usize, (Totals, u32, bool)> = FxHashMap::default();
    for &index in family.top_down().iter().rev() {
        let mut totals = Totals::of(&processes[index]);
        let mut count = 1;
        let mut found = query.needle.is_empty() || query.matches(&processes[index]);
        for child in family.children(index) {
            let (child_totals, child_count, child_found) = branches[child];
            totals.add(&child_totals);
            count += child_count;
            found |= child_found;
        }
        branches.insert(index, (totals, count, found));
    }

    // Sorted by the whole branch, so a busy child brings its parents up.
    let sorted = |members: &[usize], depth: u16| -> Vec<Row> {
        let mut rows: Vec<Row> = members
            .iter()
            .filter(|index| branches[*index].2)
            .map(|&index| Row {
                totals: branches[&index].0,
                count: branches[&index].1,
                ..single(processes, index, depth)
            })
            .collect();
        sort(&mut rows, processes, query);
        rows
    };
    let mut rows = Vec::with_capacity(shown.len());
    let mut waiting = sorted(&family.roots, 0);
    waiting.reverse();
    while let Some(mut row) = waiting.pop() {
        let mut children = sorted(family.children(row.index), row.depth.saturating_add(1));
        if !children.is_empty() {
            let open = !toggled.contains(&processes[row.index].key);
            row.open = Some(open);
            if open {
                children.reverse();
                waiting.append(&mut children);
            }
        }
        if row.open != Some(false) {
            row.totals = Totals::of(&processes[row.index]);
            row.count = 1;
        }
        rows.push(row);
    }
    rows
}

/// Every process that `key` started, directly or not. Children come before
/// their parents, and `key` itself is last.
pub fn descendants(snapshot: &Snapshot, key: ProcessKey) -> Vec<ProcessKey> {
    let processes = &snapshot.processes;
    let all: Vec<usize> = (0..processes.len()).collect();
    let family = Family::new(processes, &all);
    let Some(start) = processes.iter().position(|process| process.key == key) else {
        return Vec::new();
    };
    let mut found = vec![start];
    let mut next = 0;
    while next < found.len() {
        found.extend_from_slice(family.children(found[next]));
        next += 1;
    }
    found
        .iter()
        .rev()
        .map(|&index| processes[index].key)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rtm_model::{Memory, ProcessState, ProcessText};
    use std::{sync::Arc, time::SystemTime};

    fn process(pid: Pid, parent: Pid, start: u64, name: &str, cpu: f32) -> Process {
        Process {
            key: ProcessKey { pid, start },
            parent,
            text: Arc::new(ProcessText {
                name: name.into(),
                command: format!("/bin/{name} --flag"),
                user: if pid == 1 { "root" } else { "mika" }.into(),
                ..ProcessText::default()
            }),
            state: ProcessState::Sleeping,
            threads: 1,
            cpu: Some(cpu),
            memory: Some(u64::from(pid)),
            io: None,
            priority: None,
            kernel: false,
        }
    }

    fn snapshot() -> Snapshot {
        Snapshot {
            at: SystemTime::now(),
            number: 1,
            processes: vec![
                process(1, 0, 1, "init", 0.0),
                process(10, 1, 5, "shell", 1.0),
                process(20, 10, 6, "Browser", 2.0),
                process(21, 20, 7, "Browser", 30.0),
                // Its parent's ID now belongs to a process that is younger.
                process(30, 40, 8, "orphan", 5.0),
                process(40, 1, 9, "editor", 4.0),
            ],
            cpu: 0.0,
            cores: Vec::new(),
            memory: Memory::default(),
            disks: Vec::new(),
            networks: Vec::new(),
            gpus: Vec::new(),
        }
    }

    fn shown(query: &Query, toggled: &[ProcessKey]) -> Vec<(Pid, u16, u32)> {
        let snapshot = snapshot();
        rows(&snapshot, query, &toggled.iter().copied().collect())
            .iter()
            .map(|row| (snapshot.processes[row.index].key.pid, row.depth, row.count))
            .collect()
    }

    #[test]
    fn list_is_sorted_and_filtered() {
        let mut query = Query::new(Layout::List, SortKey::Cpu);
        let pids: Vec<Pid> = shown(&query, &[]).iter().map(|row| row.0).collect();
        assert_eq!(pids, [21, 30, 40, 20, 10, 1]);
        query.needle = Needle::new("BROW");
        assert_eq!(shown(&query, &[]).len(), 2);
        query.needle = Needle::new("40");
        assert_eq!(shown(&query, &[]), [(40, 0, 1)]);
        query.needle = Needle::new("");
        (query.sort, query.descending) = (SortKey::Name, false);
        // The two browsers have the same name, so the larger one is first.
        assert_eq!(shown(&query, &[])[0].0, 21);
    }

    #[test]
    fn apps_add_up_their_processes() {
        let query = Query::new(Layout::Apps, SortKey::Cpu);
        let rows = shown(&query, &[]);
        assert_eq!(rows[0], (20, 0, 2));
        assert_eq!(rows.len(), 5);
        let snapshot = snapshot();
        let first = super::rows(&snapshot, &query, &FxHashSet::default())[0];
        assert_eq!(first.totals.cpu, Some(32.0));
        assert_eq!(first.open, Some(false));
        let open = shown(&query, &[ProcessKey { pid: 20, start: 6 }]);
        assert_eq!(open[..3], [(20, 0, 2), (21, 1, 1), (20, 1, 1)]);
    }

    #[test]
    fn users_are_always_groups() {
        let mut query = Query::new(Layout::Users, SortKey::Cpu);
        assert_eq!(shown(&query, &[]), [(10, 0, 5), (1, 0, 1)]);
        query.sort = SortKey::Memory;
        let open = shown(&query, &[ProcessKey { pid: 1, start: 1 }]);
        assert_eq!(open[1..], [(1, 0, 1), (1, 1, 1)]);
    }

    #[test]
    fn tree_follows_real_parents_only() {
        let mut query = Query::new(Layout::Tree, SortKey::Cpu);
        assert_eq!(
            shown(&query, &[]),
            [
                (1, 0, 1),
                (10, 1, 1),
                (20, 2, 1),
                (21, 3, 1),
                (40, 1, 1),
                (30, 0, 1)
            ]
        );
        // A closed branch stands for everything below it.
        let closed = shown(&query, &[ProcessKey { pid: 10, start: 5 }]);
        assert_eq!(closed[1], (10, 1, 3));
        // A match keeps its ancestors.
        query.needle = Needle::new("editor");
        assert_eq!(shown(&query, &[]), [(1, 0, 1), (40, 1, 1)]);
    }

    #[test]
    fn descendants_end_with_the_process_itself() {
        let pids: Vec<Pid> = descendants(&snapshot(), ProcessKey { pid: 10, start: 5 })
            .iter()
            .map(|key| key.pid)
            .collect();
        assert_eq!(pids, [21, 20, 10]);
        assert_eq!(
            descendants(&snapshot(), ProcessKey { pid: 10, start: 6 }),
            []
        );
    }

    #[test]
    fn digits() {
        for value in [0, 7, 10, 4_294_967_295] {
            assert_eq!(itoa(value, &mut [0; 10]), value.to_string());
        }
    }
}
