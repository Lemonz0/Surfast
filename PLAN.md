# Surfast: plan (draft)

Nothing here is final. It was called `rust-browser` before, which is still the name of the folder with the profile of a copy that was not installed, and of the addresses of the browser's own pages, as saved tabs and extensions depend on them.

## Goal

A very fast, minimal Windows browser: opens instantly, tiny UI, everything on the keyboard.

## Approach

Write the browser in Rust and use an existing engine for the pages.

| Part | Choice | Why |
|---|---|---|
| Page engine | WebView2 (Edge's engine) | Page speed close to Edge; Microsoft ships the security updates |
| Engine bindings | `wry` | Rust library for embedding a webview |
| Window and input | `rust-glass` (on `winit`) | Draws the glass UI; `wry` places the pages inside its window |
| Toolbar and tabs | `rust-glass` | Safari-like glass, drawn on the GPU |
| History, bookmarks | SQLite (`rusqlite`) | Fast search as you type |

**What this can win on:** startup, UI delay, clutter, shortcuts.
**What it can't win on:** page rendering and JavaScript, which will be about the same as Edge.

Servo stays an option for later. Keeping engine code in its own module makes a swap easier.

## Milestones

### 1. It opens a page
- [x] Window with one webview showing a site
- [x] Release build runs
- [x] Startup time measured (`cargo bench --bench startup`)

### 2. It's usable
- [x] Address bar: URL or search
- [x] Back, forward, reload
- [x] Tabs: open, close, switch
- [x] Ctrl+T, Ctrl+W, Ctrl+L, Ctrl+Tab

### 3. It's fast
- [x] Suspend background tabs (after a minute, unless they play sound or are in a call)
- [x] History search while typing, with a clear button
- [x] Names of sites are completed while typing ("you" opens youtube.com)
- [x] Window appears before the engine has finished loading

### 4. It's nice to use every day
The target look and behavior is in [DESIGN.md](DESIGN.md). In build order, each step usable on its own:

- [x] Bar: tab sizes, scrolling on each side, instant switching, new tab button
- [x] Browser menu (the ••• button), with find, zoom, print, save, full screen and reopen closed tab
- [x] Tab context menu: pin, mute, duplicate, close
- [x] Dragging tabs to reorder them
- [x] Tab previews
- [x] Bookmarks, then Home with favorites and recent pages
- [x] Library pages: open tabs, history, downloads
- [x] Settings, with session restore
- [x] Setup on the first start
- [x] Private windows, site information and permissions, error pages
- [x] Reader view
- [x] Passwords
- [x] Extensions
- [x] Ad and tracker blocking (not part of the design)
- [x] Tab groups: named, colored, collapsible, moved and closed as a whole, with undo
- [x] Import of bookmarks from other browsers, history from Firefox, and passwords from a CSV file
- [x] Home with a clock and weather, favorites, a privacy report and recent pages

## How speed gets measured

Compare release builds with Brave and Edge on the same PC, five runs each, using the median:

- Cold start: launch to window visible, and launch to page loaded
- New tab: keypress to ready to type
- Memory with the same 10 tabs open
- Speedometer 3.1, to confirm the wrapper isn't slowing the engine down

## Known hard parts

- **Ad blocking:** WebView2 asks the browser about every request, and Brave's `adblock` crate decides by the rules of EasyList and EasyPrivacy. They are fetched on the first start and every 4 days, and kept as `ads.dat` in the profile. The rules of EasyPrivacy are also kept alone, as `trackers.dat`: they only tell trackers from ads for the report on Home.
- **Ads on YouTube:** they come from the same servers as the videos, so blocking requests does not help. `src/youtube.js` runs before the page and takes the ads out of what the player is told to play, and skips one that starts anyway. Where an ad was due, the server holds the video back for 5 to 21 seconds. If the player asks for the same video again, it mostly comes without an ad, so the script lets it ask up to three times: 18 such videos began after 0.8 to 1.3 seconds, others after 0.4 to 0.8. Tried without success: asking as if for a channel page, as uBlock Origin does, which YouTube refuses. YouTube changes often, so look there first when ads come back.
- **Updates:** a program that runs can't be replaced, and every window is a program of its own. So the new installer is only fetched, checked against its hash and kept in the profile. The last window that closes starts it without a window, and the mutex `Surfast` tells whether there are others. The button in the settings closes the window for that, and the installer opens it again with its tabs. It never closes other windows, as private tabs would be lost. Releases are not signed: whoever controls the repository on GitHub controls the updates.
- **Shortcuts:** the page has keyboard focus most of the time, so shortcuts must be caught before the page gets them.
- **Memory:** every tab is a full Chromium page, so it won't be much lighter than Edge.
- **Frames inside the engine:** while the engine waits for Windows, a frame that is due is drawn inside its call. Opening a page there froze the browser for good, as that waits for the engine. So such a frame only draws, and what was clicked runs in the next one (`engine::is_running`).
- **Two GPUs:** drawn with the integrated GPU (Intel UHD 770 next to an RTX 2060), the window stood still for up to half a second when tabs were switched, inside the call that hands a frame to the driver. With the fast one it never waits longer than 9 ms, but shows after 360 ms instead of 210 and needs 60 MB more. DirectX instead of Vulkan takes 1.2 s to show it.
- **Startup:** setting up Vulkan takes about 300 ms, and the engine is ready after half of that. So the first page opens while a thread sets up the graphics, and is usually loaded before the window shows. rust-glass has no way to do this, so `vendor/rust-glass` is a copy with that added (`App::opening`), see its `CHANGES.md`. The Vulkan driver of NVIDIA shows its pictures through DirectX, and loading that took 130 ms at the very end, so a thread does it from the start (`system::warm_up_graphics`). On the PC with the RTX 2060 the window shows after 263 ms instead of 394, and Home is loaded after 276 ms instead of 382 (medians of six). What is left is mostly the engine starting its processes. Tried without a gain: disabling Vulkan layers, starting Vulkan before the window, switches of the engine, link-time optimization.
- **New tabs:** the engine blocks the window for about 40 ms to make a page, and Home then takes 60 ms to load. So one Home is kept ready out of view (`Browser::keep_spare`), and a new tab shows after 18 ms instead of 114. That needs about 15 MB. A second new tab within about a second of the last one still takes as long as before.
- **Listening to the engine:** each response that the browser is told about delays the page by about 0.06 ms, no matter what is done with it. So only the first 100 files of a page are measured for the privacy report. A page of 600 files loads in 276 ms instead of 295 (medians of six launches), and would in 253 without measuring anything. Asking the browser about each request, for blocking ads, costs nothing that can be measured.
- **Unsaved work:** closing a tab, a group or the window first asks every page in it, and a page that was asked must stay as it is if the user cancels at a later one. So each is sent to an address that never loads: the engine asks about unsaved work before that, and only that.
- **Extensions:** WebView2 runs them and keeps them, but shows nothing of them, so the button, their pop-ups, the stores and updates are our own. Files from a store are only used if their signature is right. For the engine every page is a window of its own, so `src/popup.js` tells extensions which tab is in view. They can use every https address, so the browser's own pages are at `rust-browser://browser/`, where extensions and sites can't read or change them. Sync is out of scope for now.

## Setup

- Rust through `rustup`, using the MSVC toolchain
- Visual Studio Build Tools with "Desktop development with C++"
- WebView2 Runtime (comes with Windows 11)

Build in **Windows, not WSL**. A normal build in WSL makes a Linux app that uses a different engine.

## Decided

- One 44 px bar in the title bar: the selected tab in the center is the address field, the others sit left and right of it
- Look: follows the Windows theme, accent and accessibility settings, with solid colors (the page can't be blurred behind the bar). Menus and suggestions are glass over a picture of the page, taken when they open. How tinted it is can be set under Appearance, as can the theme: that of Windows, Light, Dark, or one with a tint: Dusk, Evergreen, Atlantic, Burgundy, Sandstone and Sage. Sites only learn whether it is light or dark

## To decide

1. Name
2. The one feature that would make this worth using over Brave
