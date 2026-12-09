<p align="center">
  <img src="packaging/icon.png" alt="TerminalOmega icon" width="128">
</p>

<h1 align="center">TerminalOmega</h1>

<p align="center">
  Your server, its resource usage, and your local work, together in one window.
</p>

TerminalOmega is a terminal app written in Rust for people who manage servers
while working locally. Connect to a saved SSH session and btop opens for that
server automatically, next to a normal local terminal where you can edit code or
run tools like Claude Code.

![TerminalOmega with an SSH session on the left, live btop for that server on the top right, and a local terminal below](imagesDocumentation/MainTerminal.png)

The layout:

```text
┌───────────────────────────┬───────────────────────────┐
│ server-1 │ server-2 │ +   │ btop: server-1    Refresh │
├───────────────────────────┼───────────────────────────┤
│                           │                           │
│ root@server-1:~#          │   live btop for the       │
│                           │   selected server tab     │
│                           ├───────────────────────────┤
│                           │ shell 1 │ claude │ +      │
│                           ├───────────────────────────┤
│                           │                           │
│                           │ you@laptop:~/project$     │
│                           │                           │
└───────────────────────────┴───────────────────────────┘
```

Press **SFTP** in the top bar and the right side shows the selected server's
files instead. Press **SSH** to go back.

```text
┌───────────────────────────┬───────────────────────────┐
│ server-1 │ server-2 │ +   │ SFTP: server-1    Refresh │
├───────────────────────────┼───────────────────────────┤
│                           │ ⬆ Up │ / home / me        │
│ root@server-1:~#          ├───────────────────────────┤
│                           │  ▆▆     ▆▆     ▯     ▯    │
│                           │ logs   www   a.txt  b.sh  │
│                           │                           │
│                           ├───────────────────────────┤
│                           │ Saved to ~/Downloads      │
└───────────────────────────┴───────────────────────────┘
```

## Features

- **Saved SSH sessions:** connect in one click. Hosts can also be aliases from
  `~/.ssh/config`, which is the place for options such as `ProxyJump`.
- **btop follows your tab:** the monitor always shows the server selected on the
  left, and shows this machine for a local tab.
- **One login:** btop reuses the main terminal's SSH connection through OpenSSH
  multiplexing, so it never asks for a password.
- **Saved passwords:** for servers that need a password login, the password can
  be saved encrypted in the system keychain and is typed in for you.
- **Missing btop handled:** if btop isn't on the server, the pane tells you.
  Install it in the main terminal and press **Refresh**.
- **SFTP file browser:** see the selected server's folders and files as icons.
  Double-click a folder to open it, and right-click a file or folder to
  download it. It uses the same connection as the main terminal, so it never
  asks for a password either.
- **Tabs** in the main and local panes. Drag a tab to change the order. The
  dividers between panes can be dragged too, and the window can go fullscreen.
- **Picks up where you left off:** the tabs open when you close the app come
  back next time, in the same order, with local shells in the same folders and
  SSH sessions connecting again. Turn it off under **Settings**.
- **Color emoji** in terminals, from Apple Color Emoji on macOS and Noto Color
  Emoji on Linux.
- **Terminal support:** 256-color and true color, mouse reporting, scrollback,
  text selection that scrolls when you drag past the edge, clickable links and
  bracketed paste.
- **Customizable:** color themes (Omega, Solarized Dark, Nord, Gruvbox Dark,
  Dracula), font and background colors, font file and size, background image,
  and the folder downloads go to.

## Install

Requires the OpenSSH client (`ssh` and `sftp`). btop is optional and only needed
on the machines you want to monitor.

Color emoji need an emoji font. macOS always has one. On Linux, install Noto
Color Emoji if emoji look like plain outlines, for example with
`sudo apt install fonts-noto-color-emoji` on Ubuntu.

Download the package for your system from
[Releases](https://github.com/dansecan25/TerminalOmega/releases), then run:

```sh
tar xzf terminal-omega-*.tar.gz
./terminal-omega-*/install.sh
```

The installer works per user and doesn't need sudo.

| System | Where to find the app |
| --- | --- |
| Ubuntu or another Linux desktop | Show Apps, as **TerminalOmega** |
| macOS | `~/Applications` or Spotlight |

> [!NOTE]
> Linux packages only run on systems with the same or a newer glibc than the
> machine that built them. If the installer says a build can't run on your
> system, [build your own package](#build-from-source).

> [!NOTE]
> The macOS build is tested and in daily use on a MacBook Pro. It isn't
> notarized by Apple, so a Mac whose organization restricts unnotarized apps may
> block it.

### Update

The app checks [Releases](https://github.com/dansecan25/TerminalOmega/releases)
when it starts and every 12 hours, and downloads the package for your system in
the background. When it's ready, the top bar offers **Install**, then **Restart
now**. Restarting closes all terminals, so you can also choose **Later** and keep
working: the new version starts next time.

Turn this off, or check right away, under **Settings**. Only a copy installed
with `install.sh` updates itself, not one run from a source checkout.

To update by hand, download a newer package and run its `install.sh` the same
way, then restart the app. Your sessions and settings are kept either way.

### Uninstall

```sh
./terminal-omega-*/install.sh --uninstall
```

Your sessions and settings are kept. To remove them too, delete the config folder
listed under [Sessions and settings](#sessions-and-settings).

## Build from source

You need [Rust](https://rustup.rs) and a C compiler. On macOS, install the Xcode
command line tools with `xcode-select --install`.

```sh
git clone https://github.com/dansecan25/TerminalOmega.git
cd TerminalOmega
cargo run --release
```

To create an installable package for the system you're on:

```sh
./release.sh          # package the version in Cargo.toml
./release.sh 0.2.0    # set a new version in Cargo.toml, then package it
```

The package is written to `dist/terminal-omega-<version>-<os>-<arch>.tar.gz`.
`release.sh` doesn't commit, tag or upload anything. macOS packages have to be
built on a Mac.

## Sessions and settings

Open **SSH Sessions** or **Settings** from the top bar.

<p align="center">
  <img src="imagesDocumentation/SshSessions.png" alt="The SSH Sessions dialog with a saved session and the form to add a new one" width="470">
  <img src="imagesDocumentation/SettingsSS.png" alt="The Settings dialog with theme, colors, font, background image and update options" width="502">
</p>

Everything is stored in:

| System | Location |
| --- | --- |
| Linux | `~/.config/terminal-omega/config.json` |
| macOS | `~/Library/Application Support/terminal-omega/config.json` |

SFTP downloads go to your Downloads folder. To use another folder, enter it
under **Settings** → **Download folder**. A download never replaces a file: if
the name is taken, it's saved as `name (1)`.

SSH keys give you true one-click connections. For servers that need a password,
enter it in the session's **Password** field:

- It's encrypted in the system keychain (Keychain on macOS, GNOME Keyring or
  KWallet on Linux), never in `config.json`.
- It's typed in once, at ssh's password prompt, before login finishes. If the
  server rejects it, you type it yourself and the app tells you.
- It can't be viewed or copied once saved. If it changes, edit the session,
  click **Clear password**, enter the new one and save.

After an update, macOS may ask whether TerminalOmega can use the saved
password. Choose **Always Allow**.

## Keyboard shortcuts

| Linux | macOS | Action |
| --- | --- | --- |
| Ctrl+Shift+C | Cmd+C | Copy selection |
| Ctrl+Shift+V | Cmd+V | Paste |
| Ctrl+Shift+T | Cmd+T | New tab in the focused pane |
| Ctrl+Shift+W | Cmd+W | Close tab in the focused pane |
| Ctrl+Tab | Ctrl+Tab | Next tab |
| Ctrl+Shift+Tab | Ctrl+Shift+Tab | Previous tab |
| Ctrl+Shift+1, 2, 3 | Cmd+1, 2, 3 | Focus the main, btop (or SFTP) or local pane |
| Ctrl+Shift+R | Cmd+R | Run btop again, or list the SFTP folder again |
| Ctrl+Shift+S | Cmd+S | Switch between the SSH and SFTP views |
| F11 | F11 | Fullscreen |
| Ctrl+click a link | Cmd+click a link | Open it in the default browser |

Hold Shift while dragging to select text in programs that capture the mouse.
To select more than fits on screen, drag past the top or bottom edge and the
terminal scrolls. Only `http` and `https` links are opened.

## Built with

[egui](https://github.com/emilk/egui) for the interface,
[alacritty_terminal](https://github.com/alacritty/alacritty) for terminal
emulation, and your system's OpenSSH client for connections and SFTP, so your
existing keys, agent and `known_hosts` keep working. Color emoji are read from
the system's emoji font with [ttf-parser](https://github.com/harfbuzz/ttf-parser). Symbols are drawn with the bundled
[Noto Sans Symbols](https://fonts.google.com/noto) fonts, under the
[SIL Open Font License](assets/fonts/OFL.txt).
