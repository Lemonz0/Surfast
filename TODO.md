# What is left

How it should look and behave is in [DESIGN.md](DESIGN.md). What is done, and why it is built this way, is in [PLAN.md](PLAN.md).

## Main steps, in build order

### 1. Settings: what is left
Design: [Settings sections](DESIGN.md#settings-sections)

The page is done, with session restore. These parts need something else first:

- [ ] Licenses in About: the installer puts them next to the program, but nothing links to them
- [ ] Suggestions from the search engine, only if turned on
- [ ] Reduced transparency: menus follow the transparency effects of Windows, the browser has a setting for the tint but none to turn glass off

## Smaller gaps in what is built

- [ ] Unsaved work: after the first Stay since the browser started, the page gets the keyboard only once it is clicked
- [ ] The keyboard can create, change, collapse and close groups, but not move them, and tabs only into and out of them
- [ ] The weather is in °C only, and the place must be chosen by hand: the location of the PC is not offered ([design](DESIGN.md#home-and-new-tabs))
- [ ] The quick tab list (Ctrl+Shift+A) has no search or close button. The Open tabs page has both. ([design](DESIGN.md#navigation-and-overlays))
- [ ] Zoom is per tab, not per site ([design](DESIGN.md#navigation-and-overlays))
- [ ] Glass menus show the page as it was when they opened, so a video behind them stands still
- [ ] Panels without glass still have rough corners: tab previews, find, zoom, questions, notices and pop-ups of extensions
- [ ] The right-click menu in pop-ups of extensions is the one of the engine, without glass
- [ ] The right-click menu of pages has no entries of the browser yet ([design](DESIGN.md#context-menus-and-page-actions))
- [ ] In very narrow windows the address is cut off ([design](DESIGN.md#fitting-the-row))
- [ ] A site without `/favicon.ico` shows a letter as its bookmark icon until the first visit
- [ ] Favorites on Home are often larger than the icon that a site gives, which then looks soft
- [ ] Tabs of several windows from last time open in one window
- [ ] Saved addresses can only be turned off and cleared, not listed or changed: the engine keeps them and does not show them ([design](DESIGN.md#library-and-settings))
- [ ] Passwords are not offered in login forms inside frames and shadow roots
- [ ] Importing passwords takes a CSV file that the other browser exported, not its own files
- [ ] The reader view leaves out videos, and guesses what belongs to the article
- [ ] Video ads on sites other than YouTube come through: each needs a script of its own that runs in the page, which EasyList does not have
- [ ] Ads are not blocked in pop-up windows with a size of their own, and not hidden in frames and shadow roots
- [ ] A window that stays open for days fetches new block lists itself, but does not use those another window fetched
- [ ] Extensions: an extension whose button has no window can't be started from the bar, and side panels, badges and keyboard shortcuts of extensions don't work
- [ ] Extensions: "Add to Chrome" on the store pages does nothing, the button in the bar does it. They can't be taken over from other browsers.
- [ ] Extensions: only those that are on and come from a store are updated
- [ ] In a small window, the menu can show wrong rows for about a second when it is first opened after resizing
- [ ] Nothing in the bar tells that a pop-up was blocked. It is only listed in the site information (click the shield).
- [ ] A certificate problem can't be skipped, also not for a device in your own network
- [ ] Importing bookmarks reads only the first profile of Brave, Edge and Chrome, and of Firefox the one used last
- [ ] History is only imported from Firefox
- [ ] Two windows: a download can only be paused or canceled in the window that started it

Cannot be done with this engine, as far as known:

- A duplicated tab starts without its Back history
- The bar has solid colors instead of blurring the page behind it ([design](DESIGN.md#surfaces))

`grep -rn "shortcut:" src` lists the known limits in the code.

## Still to check
Design: [Preview coverage and review checks](DESIGN.md#preview-coverage-and-review-checks)

- [ ] By hand: drag tabs and bookmarks, mute a tab with sound, Show in folder, move the pointer to the top edge in full screen
- [ ] Tab groups by hand: dragging with a real mouse or touchpad across the address field and at the edges, letting go outside the window, and scaling of 125% and 150%
- [ ] Home after the PC was asleep over midnight
- [ ] Screen reader, also for the name, count and state of groups
- [ ] Windows contrast themes
- [ ] Reduced motion in the real window
- [ ] How a blocked download looks
- [ ] More extensions that many people use. Dark Reader works. Of Bitwarden only adding it and opening its window were tried, not signing in or filling in passwords.
- [ ] Showing a password with Windows Hello (it works with the Windows password), and copying one
- [ ] Permission questions with a real camera, microphone and location

## Before anyone else gets it

- [ ] The one feature that makes it worth using over Brave
- [ ] Sign the installer, as Windows warns about it until then
- [ ] An update waits until all windows are closed: offer to restart
- [ ] As the default browser, every link from another program opens a window of its own
- [ ] A plan of Open-Meteo or another source for the weather: it is only free for non-commercial use, and asks to be named
- [ ] Draw with the GPU of the screen: the fast one is always used now, which costs a laptop battery ([why](PLAN.md#known-hard-parts))
- [ ] Compare speed and memory with Brave and Edge ([how](PLAN.md#how-speed-gets-measured))
