# RustyFiles for Linux (Arch)

A working Linux build of [RustyFiles](https://github.com/gelenmedya/rustyfiles), the fast GPUI
file manager, packaged for Arch Linux and tested on Hyprland (Wayland).

Upstream supports Windows and macOS; Linux is planned there and grows on `main` in small steps
(issue [#2](https://github.com/gelenmedya/rustyfiles/issues/2)). This branch (`arch-linux`) takes
the open Linux pull requests and fills in what was still a stub, so it can be used as an everyday
file manager today.

## What this branch adds

On top of upstream `main`:

- [#2230](https://github.com/gelenmedya/rustyfiles/pull/2230): `cfg(windows)` guards and the
  `rf-linux` platform layer wired into the app (by Filliall)
- [#2096](https://github.com/gelenmedya/rustyfiles/pull/2096): Linux paths keep their forward slashes
- [#1892](https://github.com/gelenmedya/rustyfiles/pull/1892): freedesktop.org trash in `rf-core`

And in this branch (`crates/rf-linux/src/ops.rs` and the stubs it replaces):

- **Copy / move** with progress, pause, cancel, speed limit, the conflict list (replace, skip, keep
  both, rename), folder merge, symlinks kept as symlinks, permissions and times kept, rename on the
  same file system and copy + delete across file systems, undo
- **Delete** permanently, or to the **Trash** (freedesktop spec, `~/.local/share/Trash`): the
  Recycle Bin page lists, restores, deletes and empties it; Ctrl+Z brings trashed items back
- **Open** with the default program (`xdg-open`, `gio open`), **open terminal here** (`$TERMINAL`,
  `xdg-terminal-exec`, kitty, foot, alacritty, wezterm, ghostty, konsole, gnome-terminal…), run programs
- **Clipboard**: cut / copy / paste of files inside the app, `text/uri-list` out to other programs and
  in from them through `wl-clipboard`
- **One instance**: a second launch hands its folder to the running window over a Unix socket in
  `$XDG_RUNTIME_DIR` (a new tab) and Hyprland brings that window forward
- **Default file manager**: Quick setup's "Folders open in rustyfiles" switch sets `inode/directory`
  with `xdg-mime`; `file://` URIs are accepted on the command line (`Exec=rustyfiles %U`)
- A folder that is not there no longer ends the program silently (it was handed to `explorer.exe`)
- **Folders refresh by themselves** (inotify): a file made, deleted or renamed by any program shows at once
- **Drives**: the real disks and partitions from `/sys/class/block`, udev and `/proc/self/mountinfo`
  (USB sticks come and go, unmounted ones are mounted with `udisksctl` on click, eject powers them off),
  with their used space as a bar and as numbers; a drive's Properties show its space
- **Folder sizes** in Properties, the Size column and "Calculate size" (stays on one file system, like `du -x`)
- **Thumbnails and previews** of pictures (PNG, JPEG, GIF, WebP, BMP, ICO, TIFF, QOI), shared with
  other programs through the freedesktop thumbnail cache, and the system's thumbnailers for the rest;
  rotating pictures; file hashes
- **Looks like the desktop**: a see-through window with the compositor's blur, and the accent colour
  (folders too) from KDE, pywal or GNOME, followed live when the theme changes
- **Menus open inside the window**: a Wayland program cannot place a window of its own, and the
  compositor tiled every menu as a window
- **Super+E** brings the open window forward (one process, no extra tab)
- Linux words in the interface (Trash, Super+E, "start when you log in"), and the Windows-only
  settings pages and Quick setup rows (Explorer, Dock, HyperGlass, admin, start with Windows) are hidden

Not there yet on Linux: the "Open with" list of programs, Space preview (DirectLook), network
places, the Open/Save dialog replacement, the Dock and HyperGlass (Windows features).

## Install (Arch)

```sh
git clone -b arch-linux https://github.com/EgeKayseri/rustyfiles-linux.git
cd rustyfiles-linux/packaging/linux
makepkg -si
```

Then make it the default file manager:

```sh
xdg-mime default com.rustyfiles.linux.desktop inode/directory
```

(or turn on "Klasörler rustyfiles'ta açılsın" / "Folders open in rustyfiles" in Quick setup).

Build by hand: `cargo build --release -p rf-app --bin rustyfiles` (Rust 1.95+, about 30 minutes on a
laptop), then run `target/release/rustyfiles [folder]`.

## License

MIT, like upstream. All credit for RustyFiles goes to its authors; this is a community port.
