# G13 Studio

A lightweight, open-source alternative to the aging Logitech Gaming Software for the
Logitech G13 gamepad. Remap every key, build macros, write scripts and switch profiles
automatically with the game you're playing, from one small app.

![G13 Studio with an example profile: every key on the G13 shows what it does](docs/screenshot.png)

For Windows and macOS (11 or newer), written in Rust. The device and mapping code is
kept apart from the system-specific code, so other platforms can be added.

## Download

**Windows:** get [g13-studio.exe](https://github.com/rauven/g13-studio/releases/latest/download/g13-studio.exe)
and run it; there's nothing to install. The exe isn't signed, so Windows may warn you
the first time: choose **More info**, then **Run anyway**.

**Mac:** get [G13-Studio-mac.zip](https://github.com/rauven/g13-studio/releases/latest/download/G13-Studio-mac.zip)
(Apple silicon and Intel), unzip it and move G13 Studio to Applications. The app isn't
notarized by Apple, so macOS blocks it the first time: try to open it once, then choose
**Open Anyway** under **System Settings > Privacy & Security**. It also needs a
[permission](#on-a-mac) to send keys.

## Build it yourself

You need [Rust](https://rustup.rs) 1.89 or newer.

```powershell
cd g13studio
cargo run --release -p g13-studio
```

The exe ends up in `g13studio\target\release\g13-studio.exe`.

On a Mac you also need Apple's command line tools (`xcode-select --install`). This
builds `g13studio/target/G13 Studio.app`, which you can move to Applications:

```sh
cd g13studio
macos/build-app.sh
```

`macos/build-app.sh --universal` builds for both Apple silicon and Intel, and makes a
zip to share. The app isn't notarized by Apple, so other people have to allow it under
**System Settings > Privacy & Security** the first time.

## Using it

Profiles are saved as JSON in
`Documents\G13 Studio`, or on a Mac in `~/Library/Application Support/G13 Studio`
(set `G13_STUDIO_DATA` to use another folder).

Only one copy runs at a time. Closing the window hides it to the notification area
(system tray), where it keeps running; click the icon to show it, or right-click it
and choose Exit to quit. On a Mac, closing the window hides the app: click its Dock or
menu bar icon to show it, and press Cmd+Q to quit.

Quit Logitech Gaming Software (`LCore.exe`) while using G13 Studio, otherwise both
may react to G-keys. The app shows a warning when it's running.

### On a Mac

- **Permission.** macOS only lets G13 Studio send keys and clicks once you turn it on
  under **System Settings > Privacy & Security > Accessibility**. It asks the first
  time, and the status bar says so while it's blocked. To get back to that page, use
  **Settings > Open Accessibility settings…** in the app. If macOS also refuses access
  to the G13 itself, allow the app under **Input Monitoring** and reopen it.
- **After rebuilding**, macOS treats the app as a new one: remove G13 Studio from the
  Accessibility list with the minus button, then add it again. (Signing with your own
  certificate, by setting `CODESIGN_IDENTITY`, avoids this.)
- **Profiles from Windows** work, but keys are sent as they are: Ctrl+C stays Ctrl+C,
  not Cmd+C. Programs have to be chosen again.
- **Keys.** Win is Cmd and Alt is Option. Caps Lock, F21-F24 and the Stop media key
  can't be sent. Shortcuts that macOS takes first, such as Cmd+Tab or Cmd+Q, can't be
  recorded; add their keys from the list instead.

## Examples

The profile in the screenshots shows a few things you can put on a key:

| Key | What it does |
|---|---|
| Stick | Moves with W, A, S and D; press it to sprint |
| G15 **Combo** | A macro: taps 1, 2 and Shift+3 with a delay between each |
| G16 **Auto click** | Clicks the left mouse button for as long as you hold the key, with slightly random timing |
| G17 **Say hello** | Types "Hello everyone!" |
| G19 **Push to talk** | Holds Ctrl+F13 while you hold the key. It's a linked preset: change the hotkey once and it changes in every profile that uses it |
| G20 **Music** | Plays or pauses your music |
| G22 **Open notes** | Starts Notepad |

| Macro editor | Backlight and stick |
|---|---|
| ![Editing a macro step by step](docs/macro.png) | ![Choosing the backlight colour](docs/backlight.png) |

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
  Settings (theme: Match Windows or macOS / Light / Dark).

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
- Starting with the computer, custom LCD screens, and other platforms.

## Code layout

Everything is in `g13studio`:

- `crates/g13-core`: platform-independent: keys and report decoding, profile model,
  timing engine, scripts, runtime thread, memory format and Logitech import (unit tested).
- `crates/g13-platform`: OS parts: HID device (hidapi), key and mouse output
  (`SendInput` on Windows, Quartz events on macOS), app detection.
- `crates/g13-studio`: the egui desktop app.
- `macos`: the script and `Info.plist` that make the Mac app.

The app icon (`g13studio.ico`, `g13studio.icns` and `icon.png` in `crates/g13-studio/assets`) is drawn by
`make_icon.py` in the same folder; the builds put it in the exe
and the Mac app.

`cargo test` runs the tests. Set `G13_MEMORY_DUMP` to a memory dump from a real G13
(256 pages of 257 bytes) to test reading it too.

Developer aid: `G13_STUDIO_SCREENSHOT=out.png` saves a screenshot of the window and
exits. Optional: `G13_STUDIO_PROFILE=<name>`, `G13_STUDIO_KEY=G5` (select a key),
`G13_STUDIO_EDIT=1` (open its editor), `G13_STUDIO_PRESS=G5,G6` (show keys pressed), `G13_STUDIO_HOVER=G5` (show a key hovered),
`G13_STUDIO_TAB=apps|script|device` (panel tab), `G13_STUDIO_DIALOG=settings|export|import:<file>`,
`G13_STUDIO_THEME=light|dark`, `G13_STUDIO_SIZE=1000x680`, `G13_STUDIO_LOG=1`.
Screenshot runs, and runs with `G13_STUDIO_DATA` set, can run beside the real app.

## License

[MIT](LICENSE). Not affiliated with or endorsed by Logitech.
