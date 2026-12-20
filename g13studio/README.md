# G13 Studio

Remapping, macros, scripts and per-app profiles for the Logitech G13, in Rust.
Windows today; the code is split so macOS, Linux and Android can be added.

## Run

```powershell
cargo run --release -p g13-studio
```

The exe ends up in `target\release\g13-studio.exe`. Profiles are saved as JSON in
`Documents\G13 Studio` (set `G13_STUDIO_DATA` to use another folder).

Only one copy runs at a time. Closing the window hides it to the notification area
(system tray), where it keeps running; click the icon to show it, or right-click it
and choose Exit to quit.

Quit Logitech Gaming Software (`LCore.exe`) while using G13 Studio, otherwise both
may react to G-keys. The app shows a warning when it's running.

## What it does

- **Layout**: the G13 fills the window, with each key showing what it does (or the
  name you gave it) and its LCD showing exactly what the device's screen shows, in
  the bank's backlight colour. Beside it is a panel with four tabs: **Keys** (every
  key and what it does; click one to edit it), **Programs** (name, default profile,
  the programs that switch to it), **Script** and **Device** (backlight colours, stick deadzone and button mode). Clicking a key on the
  G13 edits it; double-click or right-click a blank key to start recording straight
  away; Esc goes back to the key list. The panel docks on the right in a wide window
  and at the bottom in a tall one, whichever leaves the G13 bigger. The top bar holds
  the profile menu, the M1–M3 bank switch, the connection state, Output on/off and
  Settings (theme: Match Windows / Light / Dark).

- **Profiles**: new, duplicate, delete; export one, several or all profiles to a
  `.json` file; import from one or more files (pick which profiles, and optionally
  replace ones with the same name); import the profiles stored in the G13's onboard
  memory (including old Logitech profiles).
- **Auto-switching**: attach programs to a profile (browse for the .exe, pick the
  active window with a 3 s countdown, or choose from open windows), "while in front"
  or "while running". Otherwise the default profile is used.
- **Banks**: M1–M3 switch between three sets of mappings, each with its own backlight colour.
- **Actions**: key or combination; typed text (press/gap ms, Unicode so any layout
  works); mouse move (px or %) and/or click / press / release of any button;
  media keys; launch a program; macros (step list with delays, or recorded from the
  keyboard); script functions.
- **Triggers**: once (keys/buttons held while the G13 key is held); repeat N times
  with press/gap timing, optionally stopping on release; repeat while held.
- **Jitter**: a random ±range added to every delay.
- **Presets**: save a key's setup (name, action, trigger, timing) with "Save as preset",
  then put it on any key in any profile from "Presets", either as a copy or linked.
  Editing a linked key changes the preset and every key linked to it, whatever G13 key
  or profile they're on; switch "Linked" off to make a key independent again. Presets
  are kept in `presets.json`; "Delete" next to a preset in the menu removes it, and the
  keys that were linked to it become regular keys with the same setup.
- **Scripts**: per-profile [Rhai](https://rhai.rs) scripts with `on_key_down` /
  `on_key_up` hooks and functions mappings can call (see the Script tab reference).
- **Tester**: keys light up live on the picture, the stick dot moves, and the
  activity log shows what each press sent.

## Not done yet

- **Saving to the G13's memory.** Reading works, but the write protocol is
  undocumented. It needs a USB capture of Logitech Gaming Software saving profiles.
- Tray icon / start with Windows, the LCD display, and other platforms.

## Layout

- `crates/g13-core`: platform-independent: keys and report decoding, profile model,
  timing engine, scripts, runtime thread, memory format and Logitech import (unit tested).
- `crates/g13-platform`: OS parts: HID device (hidapi), `SendInput` output, app detection.
- `crates/g13-studio`: the egui desktop app.

The app icon (`assets/g13studio.ico`, `assets/icon.png`) is drawn from the traced G13
by `assets/make_icon.py`; the build embeds it in the exe.

`cargo test` runs the tests. One test reads `..\g13_memory.bin` (a dump of a real G13)
when it's present.

Developer aid: `G13_STUDIO_SCREENSHOT=out.png` saves a screenshot of the window and
exits. Optional: `G13_STUDIO_PROFILE=<name>`, `G13_STUDIO_KEY=G5` (select a key),
`G13_STUDIO_EDIT=1` (open its editor), `G13_STUDIO_PRESS=G5,G6` (show keys pressed), `G13_STUDIO_HOVER=G5` (show a key hovered),
`G13_STUDIO_TAB=apps|script|device` (panel tab), `G13_STUDIO_DIALOG=settings|export|import:<file>`,
`G13_STUDIO_THEME=light|dark`, `G13_STUDIO_SIZE=1000x680`, `G13_STUDIO_LOG=1`.
Screenshot runs, and runs with `G13_STUDIO_DATA` set, can run beside the real app.
