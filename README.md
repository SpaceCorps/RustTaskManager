# Rust Task Manager: a cross-platform task manager in Rust

<img src="assets/icon.svg" width="96" height="96" align="right" alt="">

A native task manager for Windows, macOS and Linux. It shows what your computer does now, and what was running at any moment in the last hour. One desktop app, one command line tool, no web view, no telemetry.

![The process list, with columns shaded by use](docs/processes.png)

![The performance page, with a chart for each logical processor](docs/performance.png)

## Features

- **Processes** grouped by app or as a tree, with icons, status, CPU, memory, disk use and command line. Drag a column edge to resize it, or double-click it to fit the text. The shade of a cell shows what is busy.
- **Performance** pages with a chart for the CPU, every logical processor, memory, each disk and each network adapter.
- **GPUs, on Windows and Linux.** A page for each GPU with use, dedicated and shared memory, temperature and driver. On Linux also power, clock, PCIe link and VBIOS, where the values are those of the AMD driver; other cards are listed with what their driver tells.
- **History.** Click a moment in the last hour to see the busiest and largest processes at that moment.
- **Ports.** See which process has a port open, and jump to it.
- **Users and Details.** What each user runs, and a flat list with PID, status, reads, writes and threads.
- **Control.** End, suspend, resume or reprioritize a process, an app or a whole branch of the tree. Processes that the system needs are protected.
- **Run new task**, on Windows also as administrator.
- **Appearance.** In Settings, choose a theme, follow the system or use light or dark mode, and customize the accent color, row density and corners. Changes apply immediately and are saved locally.
- **Command line.** `rtm` has the same data as a live view, as tables and as JSON.

Not there yet: GPUs on macOS, GPU power and clock on Windows, NVIDIA and Intel GPU values on Linux, network use of each process, startup programs, services and CPU temperatures.

## Download

| System | One click |
|---|---|
| Windows | [Setup for Intel and AMD](https://github.com/SpaceCorps/rust-task-manager/releases/latest/download/RustTaskManager-windows-x64-setup.exe) · [Setup for Arm](https://github.com/SpaceCorps/rust-task-manager/releases/latest/download/RustTaskManager-windows-arm64-setup.exe) |
| macOS | [Disk image](https://github.com/SpaceCorps/rust-task-manager/releases/latest/download/RustTaskManager-macos.dmg) · [Installer](https://github.com/SpaceCorps/rust-task-manager/releases/latest/download/RustTaskManager-macos.pkg), both for Apple silicon and Intel |
| Linux | [DEB for x64](https://github.com/SpaceCorps/rust-task-manager/releases/latest/download/RustTaskManager-linux-amd64.deb) · [DEB for Arm](https://github.com/SpaceCorps/rust-task-manager/releases/latest/download/RustTaskManager-linux-arm64.deb) · [TAR x64](https://github.com/SpaceCorps/rust-task-manager/releases/latest/download/RustTaskManager-linux-amd64.tar.gz) · [TAR Arm](https://github.com/SpaceCorps/rust-task-manager/releases/latest/download/RustTaskManager-linux-arm64.tar.gz) |

Or with Homebrew:

```console
$ brew tap spacecorps/rusttaskmanager https://github.com/SpaceCorps/rust-task-manager
$ brew install --cask spacecorps/rusttaskmanager/rust-task-manager
```

winget and the Microsoft Store will follow. Every file is built by [GitHub Actions](.github/workflows/release.yml) from this source, and `SHA256SUMS` in each [release](https://github.com/SpaceCorps/rust-task-manager/releases) has the checksums.

### Updates

Windows website installations check GitHub for a stable release once a day.
Open **Settings → About** to check manually or turn daily checks off. GitHub
receives a standard HTTPS request with no process list or usage data.
If you have 0.1.1 or older, close it and run the newest installer once to get this feature.
Store editions receive updates through their respective stores.

## Command line

```console
$ rtm                          # live view
$ rtm list firefox -s memory   # search and sort
$ rtm ports 3000               # who uses port 3000?
$ rtm kill 4242 --tree         # end a process and all of its children
$ rtm kill 4242:881200 --json  # only if it is still the process that started then
$ rtm status --json
$ rtm bench                    # how fast is all this on my computer?
```

## Performance

- One system call reads all processes on Windows. On Linux the `/proc` files stay open between samples. Names, command lines and users are read once per process.
- Sampling has its own thread. The window draws only when there is new data or input, and not at all while it is minimized.
- Only visible rows are laid out, and a chart is one draw call for its area.
- Text search and chart scaling have AVX-512, AVX2, SSE2 and NEON versions. The program picks the best one when it starts, so the same download is fast on a new CPU and still runs on an old one.

`rtm bench` on a 4-core cloud server with AVX-512:

| Measurement | Time |
|---|---|
| Sample the whole system, 87 processes | 176 µs |
| Search 1000 long command lines, scalar | 163 µs |
| Same with SSE2 | 32 µs |
| Same with AVX2 | 31 µs |
| Same with AVX-512 | 11 µs |

`cargo native` builds for exactly the CPU of your computer.

## Build

You need a current stable [Rust](https://rustup.rs).

```console
$ cargo run --release -p rtm-gui
$ cargo run --release -p rtm-cli
$ cargo test --workspace
```

[docs/releasing.md](docs/releasing.md) covers releases, and how they get to winget, Homebrew and the Microsoft Store.

## Crates

| Crate | What it does |
|---|---|
| `rtm-model` | Plain data types shared by every crate |
| `rtm-simd` | Search and chart loops for each instruction set |
| `rtm-linux`, `rtm-windows`, `rtm-macos` | Read and control processes on one system |
| `rtm-platform` | Picks one of those three, and protects vital processes |
| `rtm-vital` | Names the processes that must not be ended |
| `rtm-end`, `rtm-end-wire` | Ends processes by ID and start time, and the JSON to ask for that from elsewhere |
| `rtm-rates`, `rtm-history` | Turn counters into rates, and keep the last hour |
| `rtm-engine` | Reads this computer in the background |
| `rtm-icons` | Finds the icon of a program |
| `rtm-view` | Sorting, filtering, trees and number formats, without a UI toolkit |
| `rtm-source` | What the interface asks of the computer it shows |
| `rtm-ui` | The pages of the app, for any computer and any window |
| `rtm-gui` | The desktop app, `rust-task-manager`: those pages for this computer |
| `rtm-wire` | One reading of a computer as JSON, as `rtm reading` prints it |
| `rtm-feed` | A computer that is read somewhere else, from those readings |
| `rtm-web` | The pages as WebAssembly, for a web page |
| `rtm-cli` | The command line tool, `rtm` |

Tests of the newer crates are in `tests/`, in crates of their own.

## In a web page

`rtm-web` is the same interface compiled to WebAssembly. The page around it fetches the output of `rtm reading` from the
computer to show, however it can, and hands it over; [Open Runner](https://github.com/SpaceCorps/open-runner) does this.
Nothing can be reprioritized or started there. Ending processes works when the page offers to carry it out: it calls
`allowEnding()`, takes requests with `ending()`, runs `rtm kill --json` with the `PID:START` of each process (with
`--force` for a `kill`), and hands the output to `ended(id, text)`, or the reason to `endFailed(id, why)`. Otherwise those
commands are grey. `packaging/web/build.sh` builds it.
It carries Noto Sans ([OFL 1.1](crates/rtm-web/fonts/OFL.txt)), as a browser lets no page read its fonts.

To support another system, implement `Backend` from `rtm-model` in a new crate and add it to `rtm-platform`.

## What needs more rights

- **Linux:** disk use and ports of other users' processes need root.
- **macOS:** CPU, memory and disk use of other users' processes need root.
- **Windows:** the user and command line of other users' processes need an administrator.

The app shows a dash or an empty field for these. It never asks for more rights by itself.

## License

[MIT](LICENSE).
