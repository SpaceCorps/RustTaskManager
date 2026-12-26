//! Starts a program that the person typed in.

use std::io;

/// Starts a command without waiting for it. `elevated` asks for the rights of
/// an administrator first, and only Windows has that.
#[cfg(unix)]
pub fn start(command: &str, _elevated: bool) -> io::Result<()> {
    use std::{
        os::unix::process::CommandExt,
        process::{Command, Stdio},
        thread,
        time::Duration,
    };
    let mut shell = Command::new("/bin/sh");
    shell.arg("-c").arg(command);
    shell
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // Its own group, so that it outlives this app.
    let mut child = shell.process_group(0).spawn()?;
    // A wrong name fails within a moment. After that the program is on its own.
    for _ in 0..10 {
        thread::sleep(Duration::from_millis(10));
        match child.try_wait()? {
            Some(status) if status.code() == Some(127) => {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    "There is no such program.",
                ));
            }
            Some(_) => return Ok(()),
            None => {}
        }
    }
    // Someone has to collect the exit code, or a dead entry stays in the list.
    thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(windows)]
pub fn start(command: &str, elevated: bool) -> io::Result<()> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};

    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
    let (file, arguments) = split(command);
    let verb = wide(if elevated { "runas" } else { "open" });
    let (file, arguments) = (wide(file), wide(arguments));
    // SAFETY: every text ends with a zero, and null stands for "no window" and
    // "the current folder".
    let code = unsafe {
        ShellExecuteW(
            null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            arguments.as_ptr(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    // This call says "success" with any number above 32.
    if code as usize > 32 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// Splits a command into the program and its arguments. The program can be a
/// path with spaces, with or without quotes.
#[cfg(any(windows, test))]
fn split(command: &str) -> (&str, &str) {
    let command = command.trim();
    if let Some(quoted) = command.strip_prefix('"')
        && let Some((file, arguments)) = quoted.split_once('"')
    {
        return (file, arguments.trim_start());
    }
    if std::path::Path::new(command).exists() {
        return (command, "");
    }
    command
        .split_once(' ')
        .map_or((command, ""), |(file, arguments)| {
            (file, arguments.trim_start())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_are_split() {
        assert_eq!(split(" notepad "), ("notepad", ""));
        assert_eq!(split("ping -n 1  host"), ("ping", "-n 1  host"));
        let path = r#""C:\Program Files\a.exe"  -x "y z""#;
        assert_eq!(split(path), (r"C:\Program Files\a.exe", r#"-x "y z""#));
    }

    #[cfg(unix)]
    #[test]
    fn a_wrong_name_is_reported() {
        assert!(start("true", false).is_ok());
        let error = start("no-such-program-here", false).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
    }
}
