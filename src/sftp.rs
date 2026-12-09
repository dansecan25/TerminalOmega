//! Browsing and downloading a server's files over SFTP.
//!
//! The system `sftp` runs in batch mode, one short run per listing or
//! download, over the main terminal's shared connection. That way nothing has
//! to log in again, and keys, `~/.ssh/config` and `known_hosts` work as usual.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use egui::Context;

use crate::ssh::{EXIT_SSH_ERROR, SshTarget};

const WORKING_DIRECTORY: &str = "Remote working directory: ";
const ECHOED_COMMAND: &str = "sftp> ";
/// Fields before the name in an `ls -ln` line: mode, links, owner, group,
/// size, and the date as three words.
const FIELDS_BEFORE_NAME: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    Folder,
    File,
    /// A symbolic link. Whether it points to a folder is only known by trying.
    Link,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub kind: EntryKind,
    pub size: u64,
}

impl Entry {
    pub fn is_hidden(&self) -> bool {
        self.name.starts_with('.')
    }

    /// Folders, and links that may be folders, can be opened.
    pub fn can_open(&self) -> bool {
        self.kind != EntryKind::File
    }

    pub fn kind_name(&self) -> &'static str {
        match self.kind {
            EntryKind::Folder => "folder",
            EntryKind::File => "file",
            EntryKind::Link => "link",
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct Listing {
    /// The folder's full path, as the server reports it.
    pub path: String,
    pub entries: Vec<Entry>,
}

/// Splits off `count` space-separated fields. Returns them and what follows
/// the single space after the last one, which keeps spaces inside names.
fn split_fields(line: &str, count: usize) -> Option<(Vec<&str>, &str)> {
    let mut fields = Vec::with_capacity(count);
    let mut rest = line;
    for _ in 0..count {
        rest = rest.trim_start_matches(' ');
        let end = rest.find(' ')?;
        fields.push(&rest[..end]);
        rest = &rest[end..];
    }
    Some((fields, rest.strip_prefix(' ')?))
}

fn parse_entry(line: &str) -> Option<Entry> {
    let (fields, name) = split_fields(line, FIELDS_BEFORE_NAME)?;
    let mode = fields[0];
    if mode.len() < 10 {
        return None;
    }
    let kind = match mode.as_bytes()[0] {
        b'd' => EntryKind::Folder,
        b'l' => EntryKind::Link,
        b'-' | b'c' | b'b' | b'p' | b's' => EntryKind::File,
        _ => return None,
    };
    let size = fields[4].parse().ok()?;
    // Names can't contain '/', so anything before the last one is a path prefix.
    let name = name.rsplit('/').next()?;
    if name.is_empty() || name == "." || name == ".." {
        return None;
    }
    Some(Entry {
        name: name.to_string(),
        kind,
        size,
    })
}

/// Reads the output of `pwd` followed by `ls -lan`. Folders come first.
pub fn parse_listing(output: &str) -> Result<Listing, String> {
    let mut path = None;
    let mut entries = Vec::new();
    for line in output.lines() {
        if line.starts_with(ECHOED_COMMAND) {
            continue;
        }
        if let Some(found) = line.strip_prefix(WORKING_DIRECTORY) {
            path = Some(found.trim().to_string());
        } else if let Some(entry) = parse_entry(line) {
            entries.push(entry);
        }
    }
    entries.sort_by(|a, b| {
        (a.kind != EntryKind::Folder)
            .cmp(&(b.kind != EntryKind::Folder))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    let path = path.ok_or("The server didn't say which folder it listed.")?;
    Ok(Listing { path, entries })
}

/// Quotes a path for an sftp command. Inside double quotes sftp only
/// unescapes `\"` and keeps `*`, `?` and `[` literal, so other backslashes
/// would be read as glob escapes. Names with them, or with line breaks,
/// are refused rather than risk fetching the wrong file.
pub fn quote(path: &str) -> Result<String, String> {
    if path.contains(['\\', '\n', '\r']) {
        return Err(format!(
            "\"{path}\" contains a backslash or line break, which SFTP commands can't name."
        ));
    }
    Ok(format!("\"{}\"", path.replace('"', "\\\"")))
}

/// `name` inside the folder `dir`.
pub fn join(dir: &str, name: &str) -> String {
    if dir.ends_with('/') {
        format!("{dir}{name}")
    } else {
        format!("{dir}/{name}")
    }
}

/// The folder containing `path`. The root is its own parent.
pub fn parent(path: &str) -> String {
    let trimmed = path.trim_end_matches('/');
    match trimmed.rfind('/') {
        Some(0) | None => "/".to_string(),
        Some(index) => trimmed[..index].to_string(),
    }
}

/// Each folder from the root down to `path`, as (name, full path).
pub fn breadcrumbs(path: &str) -> Vec<(String, String)> {
    let mut crumbs = vec![("/".to_string(), "/".to_string())];
    let mut current = String::new();
    for part in path.split('/').filter(|part| !part.is_empty()) {
        current = format!("{current}/{part}");
        crumbs.push((part.to_string(), current.clone()));
    }
    crumbs
}

/// A path in `dir` for `name` that doesn't exist yet, such as
/// `notes (1).txt` when `notes.txt` is already there.
pub fn unique_destination(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() && first.symlink_metadata().is_err() {
        return first;
    }
    let (stem, extension) = match name.rfind('.') {
        Some(index) if index > 0 => name.split_at(index),
        _ => (name, ""),
    };
    (1..)
        .map(|n| dir.join(format!("{stem} ({n}){extension}")))
        .find(|candidate| !candidate.exists() && candidate.symlink_metadata().is_err())
        .unwrap_or(first)
}

/// Turns sftp's error output into a message for the user.
fn error_message(stderr: &str, code: Option<i32>) -> String {
    let last = stderr
        .lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty())
        .unwrap_or_default();
    if stderr.contains("Control socket connect") {
        return "Lost the connection to the server. Reconnect in the main terminal.".into();
    }
    if !last.is_empty() {
        return last.to_string();
    }
    match code {
        Some(EXIT_SSH_ERROR) => "Lost the connection to the server.".into(),
        Some(code) => format!("sftp exited with code {code}."),
        None => "sftp was stopped.".into(),
    }
}

/// Runs one batch of sftp commands and returns what it printed.
fn run(args: &[String], commands: &str) -> Result<String, String> {
    let mut child = Command::new("sftp")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| format!("Could not start sftp: {err}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        // Dropping stdin afterwards ends the batch.
        stdin
            .write_all(commands.as_bytes())
            .map_err(|err| format!("Could not talk to sftp: {err}"))?;
    }
    let output = child
        .wait_with_output()
        .map_err(|err| format!("sftp failed: {err}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(error_message(&stderr, output.status.code()))
    }
}

/// Lists `path`, or the login folder when it's `None`.
fn list(args: &[String], path: Option<&str>) -> Result<Listing, String> {
    let mut commands = String::new();
    if let Some(path) = path {
        commands.push_str(&format!("cd {}\n", quote(path)?));
    }
    // `ls` without a path prints bare names, whatever the folder is.
    commands.push_str("pwd\nls -lan\n");
    parse_listing(&run(args, &commands)?)
}

fn download(args: &[String], remote: &str, local: &Path, recursive: bool) -> Result<(), String> {
    let local = local
        .to_str()
        .ok_or("The download folder's path isn't valid text.")?;
    let flag = if recursive { "-r " } else { "" };
    let command = format!("get {flag}{} {}\n", quote(remote)?, quote(local)?);
    run(args, &command).map(|_| ())
}

/// Runs `work` on a background thread and wakes the interface when it's done.
fn in_background<T: Send + 'static>(
    ctx: &Context,
    work: impl FnOnce() -> T + Send + 'static,
) -> Receiver<T> {
    let (tx, rx) = channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let _ = tx.send(work());
        ctx.request_repaint();
    });
    rx
}

struct Download {
    name: String,
    destination: PathBuf,
    done: Receiver<Result<(), String>>,
}

/// The outcome of the last finished download or failed action.
pub enum Notice {
    Done(String),
    Failed(String),
}

/// The SFTP view of one main tab: the folder shown and its downloads.
pub struct SftpBrowser {
    args: Vec<String>,
    /// The folder shown, once the first listing has arrived.
    pub path: Option<String>,
    pub entries: Vec<Entry>,
    listing: Option<Receiver<Result<Listing, String>>>,
    /// Why the last listing failed. The previous folder stays on screen.
    pub error: Option<String>,
    pub selected: Option<String>,
    pub show_hidden: bool,
    downloads: Vec<Download>,
    pub notice: Option<Notice>,
}

impl SftpBrowser {
    /// Starts in `start`, or the login folder when it's `None`.
    pub fn new(ctx: &Context, target: &SshTarget, start: Option<String>) -> Self {
        let mut browser = Self {
            args: target.sftp_args(),
            path: None,
            entries: Vec::new(),
            listing: None,
            error: None,
            selected: None,
            show_hidden: false,
            downloads: Vec::new(),
            notice: None,
        };
        browser.go_to(ctx, start);
        browser
    }

    pub fn is_loading(&self) -> bool {
        self.listing.is_some()
    }

    /// Lists `path`, or the login folder. A newer request replaces an older one.
    pub fn go_to(&mut self, ctx: &Context, path: Option<String>) {
        let args = self.args.clone();
        self.listing = Some(in_background(ctx, move || list(&args, path.as_deref())));
    }

    pub fn open(&mut self, ctx: &Context, name: &str) {
        if let Some(path) = &self.path {
            let path = join(path, name);
            self.go_to(ctx, Some(path));
        }
    }

    pub fn up(&mut self, ctx: &Context) {
        if let Some(path) = &self.path {
            let path = parent(path);
            self.go_to(ctx, Some(path));
        }
    }

    pub fn refresh(&mut self, ctx: &Context) {
        let path = self.path.clone();
        self.go_to(ctx, path);
    }

    /// Downloads `entry` from the folder shown into `folder`, without
    /// overwriting anything already there.
    pub fn download(&mut self, ctx: &Context, entry: &Entry, folder: &Path) {
        let Some(path) = &self.path else {
            return;
        };
        if let Err(err) = std::fs::create_dir_all(folder) {
            self.notice = Some(Notice::Failed(format!(
                "Could not create {}: {err}",
                folder.display()
            )));
            return;
        }
        let remote = join(path, &entry.name);
        let destination = unique_destination(folder, &entry.name);
        let local = destination.clone();
        let args = self.args.clone();
        let recursive = entry.kind != EntryKind::File;
        let done = in_background(ctx, move || download(&args, &remote, &local, recursive));
        self.downloads.push(Download {
            name: entry.name.clone(),
            destination,
            done,
        });
    }

    /// Names of the downloads still running.
    pub fn downloading(&self) -> impl Iterator<Item = &str> {
        self.downloads.iter().map(|d| d.name.as_str())
    }

    /// Collects finished background work.
    pub fn poll(&mut self) {
        if let Some(rx) = &self.listing {
            match rx.try_recv() {
                Ok(Ok(listing)) => {
                    if self.path.as_ref() != Some(&listing.path) {
                        self.selected = None;
                    }
                    self.path = Some(listing.path);
                    self.entries = listing.entries;
                    self.error = None;
                    self.listing = None;
                }
                Ok(Err(err)) => {
                    self.error = Some(err);
                    self.listing = None;
                }
                Err(TryRecvError::Disconnected) => self.listing = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        let mut finished = Vec::new();
        self.downloads
            .retain(|download| match download.done.try_recv() {
                Ok(result) => {
                    finished.push((download.name.clone(), download.destination.clone(), result));
                    false
                }
                Err(TryRecvError::Empty) => true,
                Err(TryRecvError::Disconnected) => false,
            });
        for (name, destination, result) in finished {
            self.notice = Some(match result {
                Ok(()) => Notice::Done(format!("Downloaded {name} to {}", destination.display())),
                Err(err) => Notice::Failed(format!("Could not download {name}: {err}")),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OUTPUT: &str = "sftp> pwd
Remote working directory: /home/me
sftp> ls -lan
drwxr-xr-x    5 1000     1000         4096 Dec  9 10:00 .
drwxr-xr-x    3 0        0            4096 Jan  2  2024 ..
-rw-r--r--    1 1000     1000          220 Jan  2  2024 .bashrc
drwxr-xr-x    2 1000     1000         4096 Dec  9 10:00 my folder
-rw-r--r--    1 1000     1000      1048576 Dec  9 10:00  leading space.txt
lrwxrwxrwx    1 1000     1000            4 Dec  9 10:00 etc-link
-rw-r--r--    1 1000     1000            0 Dec  9 10:00 /home/me/Zed.txt
";

    #[test]
    fn reads_folder_and_entries() {
        let listing = parse_listing(OUTPUT).unwrap();
        assert_eq!(listing.path, "/home/me");
        let names: Vec<&str> = listing.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "my folder",
                " leading space.txt",
                ".bashrc",
                "etc-link",
                "Zed.txt"
            ]
        );
        let folder = &listing.entries[0];
        assert_eq!(folder.kind, EntryKind::Folder);
        assert_eq!(listing.entries[1].size, 1_048_576);
        assert_eq!(listing.entries[3].kind, EntryKind::Link);
        assert!(listing.entries[2].is_hidden());
    }

    #[test]
    fn listing_without_a_folder_is_an_error() {
        assert!(parse_listing("sftp> ls -lan\n").is_err());
    }

    #[test]
    fn quotes_names_for_sftp() {
        assert_eq!(quote("/a b/c\"d*").unwrap(), "\"/a b/c\\\"d*\"");
        assert!(quote("bad\\name").is_err());
        assert!(quote("two\nlines").is_err());
    }

    #[test]
    fn navigates_paths() {
        assert_eq!(join("/", "etc"), "/etc");
        assert_eq!(join("/home/me", "x"), "/home/me/x");
        assert_eq!(parent("/home/me"), "/home");
        assert_eq!(parent("/home"), "/");
        assert_eq!(parent("/"), "/");
        let crumbs = breadcrumbs("/home/me");
        assert_eq!(crumbs.len(), 3);
        assert_eq!(crumbs[2], ("me".to_string(), "/home/me".to_string()));
    }

    #[test]
    fn downloads_never_overwrite() {
        let dir = std::env::temp_dir().join(format!("tomega-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(unique_destination(&dir, "a.txt"), dir.join("a.txt"));
        std::fs::write(dir.join("a.txt"), "").unwrap();
        std::fs::write(dir.join("a (1).txt"), "").unwrap();
        assert_eq!(unique_destination(&dir, "a.txt"), dir.join("a (2).txt"));
        std::fs::create_dir(dir.join("logs")).unwrap();
        assert_eq!(unique_destination(&dir, "logs"), dir.join("logs (1)"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn explains_lost_connections() {
        let message = error_message(
            "Control socket connect(/run/x): No such file or directory\nConnection closed\n",
            Some(255),
        );
        assert!(message.starts_with("Lost the connection"));
        assert_eq!(
            error_message("", Some(255)),
            "Lost the connection to the server."
        );
        assert_eq!(
            error_message("remote open(\"/x\"): Permission denied\n", Some(1)),
            "remote open(\"/x\"): Permission denied"
        );
    }
}
