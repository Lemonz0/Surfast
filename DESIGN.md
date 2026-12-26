# Surfast · Compact Unified Bar

The selected tab becomes the address field. Its center stays fixed as neighboring tabs move. The webpage starts at y = 44 and never shifts during focus, tab switching or autocomplete.

This document describes the intended Windows application. The interactive design preview uses sample pages and local state. Browser services, native windows, file operations and identity prompts are visual references only. The preview controls outside the window do not ship.

## Geometry and rust-glass widgets

Use Windows logical pixels at 100% scale. Snap hairlines to one physical pixel after scaling. All sizes below include padding. Use Segoe UI Variable Text at 13 px (9.75 pt), 18 px line height, weight 400. Use 500 for the domain and 12 px (9 pt) for background titles. Draw icons from a 24 × 24 optical grid.

| Region | Widget | Dimensions and alignment |
|---|---|---|
| Title surface | panel | Full width × 44, square, no visible divider. Vertical center y = 22. Empty space and top inset remain draggable. |
| Navigation | button_group with three buttons | x = 8, y = 7, 100 × 30, radius 15. Two 2 px end insets, three adjacent 32 × 30 targets. Center 16 px chevrons and reload or 14 px stop. |
| New tab and menu | Two icon buttons | At 600 px and wider, place + and horizontal ••• just before the native captions. Each target is 30 × 30 at y = 7 with radius 15. Right insets are 174 and 142 px respectively. Center a 16 px plus and 17 px ellipsis. Use plain ink until hover and a filled lens while the menu is open. Keep both controls outside the scroll areas. |
| Extensions | Icon button | From 760 px, between plus and menu with the same target size, at a right inset of 174 px; plus moves to 206 px. Center a 15 px puzzle piece. A small accent dot shows that the page in view is about an extension that can be added. It opens a list like the menu, and the window of an extension opens in its place. Below 760 px it is a row of the menu. |
| Caption | Native Windows nonclient controls | Reserve rightmost 138 × 44 at reference scale. Three nominal 46 px slots, no internal padding or custom rounding. Actual OS bounds take precedence. Preserve maximize hover, restore and system close feedback. |
| Tab strip | tab_bar with clipped scroll_area on each side | Single row between navigation and caption with 8 px clearance at both ends. Leave 6 px between either side and the centered lens. Use the adaptive spacing below between background tabs. One logical tab order across both sides. |
| Background tab | tab_bar item with button | y = 8, height 28, radius 14, width 30–160. Favicon 16. Show a title and hover close when space permits. See the sizing rules below. |
| Active tab | selected tab_bar item containing text_field | Center on window, y = 7, height 30, radius 15. Idle width 30% of window bounded to 240–432. Center shield 14, gap 6 and domain as a unit. Reserve 24 at each end for hover close and symmetry. Same close target as background, hidden during editing. |
| Focused field | text_field | Grow by 32 on each side, y = 6, height 32, radius 16. Inset 12, shield 14, gap 8, full URL left aligned, right inset 12. Draw 2 logical px accent focus outline outside, no glow. |
| Load line | progress_bar | One physical pixel inside the lower edge, inset 15 each end, round ends. Grow left to right with available progress. Use neutral ink at 60%. Fade over 120 ms on completion, clear on stop. |
| Suggestions | floating panel with navigation_list and scroll_area | Same outer width and center as focused field. Top y = 44, radius 12, padding 4. Up to 3 pages, as on Home, each with the icon of its site or a globe, then one row to search or clear. Rows of 32 with no gaps. Each row radius 8, horizontal padding 10, icon 16, gap 8, single-line text. Short lists fit contents. |
| Page | WebView2 viewport | x = 0, y = 44, full remaining client area, square corners and no inset. The suggestions panel must composite above the page and receive pointer input inside its bounds. |

### Fitting the row

At 1440 px the lens spans x = 504–936. Earlier tabs sit left and later tabs right, nearest neighbors against the lens. Unused space stays at the outer ends. Keep the sequence stable even when one side is empty. A single tab leaves both sides clear.

Measure each side independently. The left group starts at x = 116 and ends 6 px before the idle lens. The right group starts 6 px after it and ends 210 px before the right edge. From 480 to 599 px, move + to x = 112 after navigation and keep ••• beside the captions. In this range the left group starts at 148 and the right group ends 178 px from the trailing edge. Calculate the width W of the group and the number N of tabs it contains. An empty side has no track.

1. Count only visible background tabs in N. Reserve the measured widths of the G visible group headers on that side, leaving A px for tabs and gaps. If N is zero, lay out the headers alone. Otherwise divide (A − 6G + 6) by N. If the result is 90 or greater, use a 6 px gap. Use 4 px from 58 to below 90, otherwise 2 px.
2. Subtract the N + G − 1 gaps from A, divide by N, and clamp to 30–160 px. Round cumulative boundaries to physical pixels to avoid drift. Scroll the headers and tabs together when they overflow.
3. At 88–160 px, use 10 px insets, 16 px favicon, 6 px gap and 12 px ellipsized title. At 64–87 px, reduce insets to 6 and gap to 4. In both states, hover reveals a 12 px × inside a 20 px circle inset 4 from the right. Clip the title locally.
4. Below 64 px, center the favicon alone. Use the faster tab preview described below. Keep the full title and host in the accessible name. Never substitute × for the only identifying mark. Middle-click or use the tab context menu to close.
5. Once the minimum width is reached, allow independent horizontal scrolling. Translate vertical wheel input over a group into horizontal movement. Pass horizontal trackpad input through directly. Draw a draggable 3 px thumb at y = 39 inside a 7 px hit strip at y = 37. Use primary ink at 28%, 60% on hover. Minimum thumb length is 14 px. Hide it on sides that fit.
6. Selecting a tab immediately reveals the nearest neighbors on both sides. Closing a background tab preserves scroll offsets as far as the remaining content permits. On address focus the tabs make room for the expanding lens as if it had that width at rest, so none is cut off, and scroll thumbs hide. They keep their order, and stay in place while a mouse button is down.

For example, at 1,024 px the lens is 307.2 px wide. With tab 6 of 12 selected, five earlier tabs measure about 46 px each and the six later tabs use 30 px each and scroll on the right. With tab 12 of 24 selected, both groups scroll at 30 px per tab. There is never a second row.

Allow at least 480 px window width. Keep the field centered by limiting its width to the space remaining after reserving 210 px on both sides at 600 px and above, or 178 px per side below 600 px. This cap overrides minimum width and focus growth. Hide a side when even one complete tab cannot fit. Keep keyboard switching available. For a long host preserve the registrable domain and truncate subdomains from the left. Editing scrolls the complete URL horizontally.

## Surfaces

Composite tints over a blurred sample of the upper page edge. Keep page lettering unrecognizable. If no page sample is available use the opaque fallback. Blur values are visual targets in logical pixels. Rim values apply to a single physical pixel at the lit bevel, tapering toward the bottom.

| Tier | Dark tint | Light tint | Blur / rim | Opaque dark / light |
|---|---|---|---|---|
| Base bar | #14171A 86% | #F5F7F9 88% | 24 / 8% | #171A1D / #F5F7F9 |
| Resting tabs | #FFFFFF 4% | #151B21 4% | 8 / 8% | #22262A / #E9EDF0 |
| Navigation and active lens | #FFFFFF 9% | #FFFFFF 64% | 14 / 14% | #2C3136 / #FFFFFF |
| Suggestion panel | #171B20 92% | #FAFBFC 94% | 28 / 12% | #1C2025 / #FAFBFC |

Use white rim light on dark surfaces and graphite edge contrast on light surfaces. Refract only within the outer 2 px bevel, with chromatic separation below 0.25 px. Keep text and icons on a clear plane. Only the popover casts a shadow, black at 12%, offset 0 × 3, blur 12. With reduced transparency remove blur, refraction and shadow and use opaque colors above.

| Ink or state | Dark | Light |
|---|---|---|
| Primary | #F3F5F7 | #16191D |
| Background title | #D9DDE1 | #343A41 |
| Suspended title | #A6ADB6 | #5D646D |
| Disabled navigation | Primary at 38% | Primary at 38% |
| Neutral hover | White at 6% | Black at 5% |

Dusk is the dark theme in warm charcoal and ivory. It replaces only the neutral colors below, each with one about as bright. Tint, blur, rims, hover, group colors, the focus accent and the opaque fallback stay those of Dark. Sites are told that the theme is dark.

| Dusk | Color |
|---|---|
| Base bar and internal pages | #1D1916 |
| Resting tabs | #2A2521 |
| Navigation, active lens and controls on pages | #373029 |
| Suggestion panel, menus and dialogs | #241F1B |
| Primary ink | #FAF5EE |
| Background title | #E3DCD3 |
| Suspended title | #B5ABA0 |
| Secondary text on pages | #BFB3A7 |
| Scroll bars on pages, thumb and track | #A99D92 on #2A2521 |

Five more themes work like Dusk. Evergreen, Atlantic and Burgundy are built on Dark, Sandstone and Sage on Light, and sites are told that. Background titles are the primary ink with 40% of the secondary one. Burgundy was first called Merlot and is still saved as `merlot`, so that nobody loses that choice.

| Tinted theme | Evergreen | Atlantic | Burgundy | Sandstone | Sage |
|---|---|---|---|---|---|
| Base bar and internal pages | #11231D | #102338 | #2B171F | #F1E5D6 | #DEEAE3 |
| Resting tabs | #1C332B | #1B334A | #40242D | #EADACA | #D3E1DA |
| Navigation, active lens and controls on pages | #294438 | #2C4761 | #51313B | #FFF8EF | #F6FCF7 |
| Suggestion panel, menus and dialogs | #172B24 | #162D43 | #351F28 | #FAF1E6 | #EEF6F0 |
| Primary ink | #EDF8EF | #EDF6FF | #FFF0EF | #32251C | #142D25 |
| Secondary text and suspended title | #B1CBBB | #AFC7DF | #DCBABC | #6D5545 | #435F54 |
| Home base | #081612 | #081421 | #1B0E14 | #F6EEE1 | #EAF0EA |
| Home, upper-left tint | #112D24 | #142D49 | #361822 | #FBEFD8 | #F4F7EC |
| Home, lower-center tint | #1D4033 | #21445E | #512833 | #E4C9B6 | #BBD2C5 |
| Weather clouds and scroll bar thumb | #8FAF9E | #91AFC9 | #BE929C | #846854 | #5E7B70 |

Use one Windows accent for focus and selection only. User-chosen group colors identify membership and never replace the focus indicator. Use system selection foreground and background for selected text, and 20% accent behind the highlighted suggestion. Maintain 4.5:1 text contrast and 3:1 focus contrast by adjusting the backing tint. In Windows contrast themes defer to system colors and use solid surfaces.

## Interaction

- **Idle.** Show only the host and a shield for a secure page. Give the active tab its full page title as its accessible name. Back and Forward disable at history boundaries. Reload becomes Stop while navigating and returns on completion, cancellation or failure.
- **Ctrl+L.** Expand the active lens, select the entire URL and open history immediately. Typing replaces the selection and filters history and search suggestions. The start of a site’s name is completed in the field with the rest selected, from the most visited page or else a list of popular sites. The icon of the site shows at the left of the field, or a globe before the first visit. Enter opens that site, typing on replaces the rest, and Backspace removes it without completing again. Up and Down move the highlighted row while focus stays in the field. Enter accepts an explicitly selected row or submits the typed address or query. Pointer clicks on suggestions commit before focus returns to the page.
- **Esc.** During editing discard the draft, close the panel, restore the domain and return focus to the prior page. A click on the page also dismisses without submitting. Outside editing, Esc stops an in-progress load.
- **Ctrl+T.** Insert immediately after the current tab or after the last pinned tab if the current tab is pinned. Select the new lens and focus an empty field. The Home view remains below the lens. Esc dismisses suggestions and leaves Home visible.
- **Ctrl+W.** Close the active tab. Select its right neighbor, otherwise its left. Closing the final tab closes the window. Hover × closes only its own tab and never activates a background tab.
- **Ctrl+Tab / Ctrl+Shift+Tab.** Advance or reverse in strip order with wraparound. Close autocomplete, preserve the old tab’s committed URL and focus the destination page. Commit selection in the same frame and cancel any address transition.
- **Suspended.** Desaturate the favicon fully and draw at 55% opacity. Use suspended ink at full opacity. Keep title, position and target size unchanged. Restore ordinary ink on hover. On activation restore the active lens immediately and use the standard load line while resuming. No status badge.
- **Keyboard access.** F6 cycles page, navigation, tab strip and address. Include + and ••• in the navigation group. Within each group arrows move focus and Enter activates. Keep focus visible independently of selection. Expose selected, suspended and disabled states to assistive technology. The close shortcut remains available without hover.

### Background tab previews

Hover or keyboard-focus a background tab to identify its page without activating it. Use one noninteractive tooltip panel per window. Replace the plain title tooltip. The active address lens, close target alone, navigation and window controls need no separate tab preview. Keep the bar at 44 px and leave tab widths and page origin unchanged.

| Region | Layout and behavior |
|---|---|
| Anchor | Place the top edge at y = 44. Center the preview on the visible portion of the hovered pill, including partially clipped tabs. Keep 8 px clear at either window edge. Re-anchor directly when changing targets. |
| Panel | 248 px wide, 12 px radius, 5 px padding. Use the suggestion panel material and opaque fallback. Suppress shadow and blur with reduced transparency. |
| Thumbnail | 238 × 134 px, radius 8. Scale the last available page viewport proportionally. Crop excess height from the bottom. Exclude toolbar, cursor, selection popups and other tabs. |
| Caption | Below the image, leave 8 px above, 7 px side insets and 5 px below. Use a 16 px favicon, 9 px gap, title at 13 px semibold on 17 px lines, then domain at 12 px on 17 px in secondary ink. Limit the title to two lines. Truncate a long hostname from the left to preserve its registrable domain. Use the internal address for built-in pages. |

Use the most recent cached thumbnail for a suspended tab. Hover must never wake a tab, navigate, play media or start a network request. Invalidate stale captures after navigation and discard them on close. Private and password pages show a shield in place of page content. If no capture is available, show the site icon on a neutral surface and retain the caption. The design preview uses scaled versions of its local sample pages.

Never take focus or intercept clicks. Associate the caption with the tab for assistive technology. Cancel pending previews when the pointer leaves or keyboard focus moves. Esc dismisses the preview. A pointer press, drag, scroll, resize, window blur, tab switch, address edit or menu opening removes it immediately. Only one preview can be visible. Touch taps continue to select tabs.

### Tab groups

Groups are contiguous runs of ordinary tabs in the same logical order. A group has a stable identifier, a user-supplied name, a palette choice and a collapsed state. Derive the count from membership, including the active tab. Headers occupy space in the existing row. Preserve the 44 px height, page origin, centered lens, new-tab button, menu and native captions.

**Create and edit.** Right-click a regular tab or the idle lens and choose New tab group. Focus the name field, accept 1–32 characters after trimming and show six named color choices. Enter or Create group commits. Cancel, outside click or Esc leaves the tab untouched. Right-click a header to rename, recolor, expand, collapse or ungroup. Ungroup preserves all pages and their order. A grouped tab also offers Edit group, Collapse or Expand group, and Remove from group. An ungrouped tab offers Add to group when groups exist.

| Element | Rust-glass widget and geometry |
|---|---|
| Header | A button inside the tab_bar scroll_area. Height 26, y = 9, radius 13, horizontal padding 10 before the name and 8 after the chevron, gap 4. Fit to contents up to 118 px. Keep a 12 px medium ellipsized name, an 11 px count and a 12 px disclosure chevron. Preserve the full name and count in the tooltip and accessible label. |
| Placement | Insert one header before the first member, even if the group crosses the centered lens. If the first member is active, place the header immediately to the lens’s left. Compress the name before allowing horizontal overflow. Do not duplicate the header. |
| Member | Draw a 2 px rounded underline in the chosen color across 68% of a background pill. Keep the favicon and any muted mark identifiable. Center a 26 × 2 px line at the lower edge of the active lens. Hide that line during editing to keep the progress and focus indicators clear. |
| Editor | Floating panel at y = 44, width 252, radius 12, padding 13. Clamp to 6 px from each edge. Use a labeled text_field, six 27 px color buttons with a checkmark and selection ring, and Cancel plus Create group or Save. Editing also exposes Ungroup tabs. |
| Drop feedback | Use a 2 px insertion line and an inset outline on a valid group target. A temporary Remove from group target appears only while dragging a member, centered at y = 48 below the bar. It overlays content and takes no layout space. |

Use neutral text. Show the color only as the tint and rim of the header and the lines of its members, never as a dot. Tint the header with 16% group color over the opaque base, 32% on hover or drag target. Use a 1 px inner rim at 32%. The name, count, chevron and accessible state must remain useful without color.

| Group color | Dark | Light |
|---|---|---|
| Blue | #87B8EF | #2664A8 |
| Green | #86C7A6 | #237451 |
| Amber | #E2B974 | #945D07 |
| Rose | #E398AD | #AA395C |
| Clay | #EC9E7A | #A14623 |
| Slate | #ABB6C6 | #51647B |

**Collapse and expand.** Click the header or press Enter or Space on it. Hide background members on both sides while keeping the count, header and current page. The selected lens never disappears. No page is closed, suspended, reloaded or selected by collapsing. Expand in the original order. Ctrl+Tab, reverse traversal and Open tabs include hidden pages. Selecting a hidden page reveals its group immediately. Include headers in F6 strip navigation and skip them in tab switching.

**Membership and movement.** Drop on a header to append, including when collapsed. Keep a collapsed destination closed and update its count. Drop over a member to insert before or after its midpoint. Drop on an ordinary tab outside the group to detach and reorder, or use Remove from group to place the tab just after its previous group. Keep the source intact until release. Esc cancels movement and membership changes. Moving the last member out removes the header. Moving between groups updates both counts in one frame.

**Lifecycle.** New tabs opened from a grouped lens and duplicates of members inherit the group. Pinning removes membership. A pinned tab must be unpinned before joining, with explicit wording in the menu. Preserve per-tab history, mute, suspension and selection through group changes. Restoring a closed member rejoins its group at the end. Store group state with regular session restoration. Never persist private groups to a regular window.

### Moving an entire group

The header is the drag handle. A press released within the 5 px threshold toggles disclosure. Once movement reaches 5 px, capture the pointer, suppress the click and preserve the original order until release. Show one floating 26 px pill with the name and count. Dim the original header and visible background members to 28%. The selected lens and page stay stationary. A collapsed group stays collapsed.

Treat the group as a single block of ordered tab IDs. Over an ungrouped tab, use its midpoint to choose before or after. Over another header or one of its members, snap to the beginning or end of that entire group. The insertion line uses the source color. Never merge groups or strand individual members. Respect pinned boundaries, allow crossing the lens and use the existing 16 px edge-scroll zones. A drop in the source block is a no-op. Dragging a header never shows the single-tab removal target.

On release, remove the source range, adjust the destination for that removal and insert the range once. Recompute the selected index from the selected tab ID. Reveal the moved header without shifting the lens. Preserve member history, mute, suspension, name, color and collapse state. Esc, lost capture, an invalid drop or window blur restores both scroll offsets. Do not select, reload or recreate a page during the move.

### Closing and restoring a group

Right-click a group header to show Collapse or Expand, Edit name and color, Ungroup tabs and **Close all tabs**. Place the close action last with a count at the right and destructive ink. Ungroup keeps every tab open. Close all tabs affects only that group, including hidden members. Do not activate a background group when opening this menu.

Honor native unsaved-work prompts before committing the batch. If canceled, retain the group. When the active tab survives, preserve its document and focus. When the active tab closes, select the first remaining tab to the right of the former block, otherwise the last to its left. Closing the final regular tab follows normal window behavior. Closing the last private tab discards that private session.

Store one restoration record containing ordered members, group metadata, original neighbors and the active member if it was closed. Offer Undo for six seconds in a bottom-centered panel, 15 px above the viewport edge. Ctrl+Shift+T or the reopen command restores the same batch after the notice expires. Insert beside a surviving original neighbor, falling back to the nearest legal boundary. Restore the selected member when applicable. Keep regular and private undo history separate.

### Dragging and reordering

The two scrolling groups and the centered lens represent one ordered list. Keep selection, history, scroll position, mute and suspension attached to the tab identity. The lens stays centered and the page starts at y = 44 throughout a drag.

1. A primary press on a tab, favicon or idle lens prepares a drag. Exclude the close target and editable URL text. Below 5 logical pixels of travel, release performs the normal click. Empty chrome continues to move the window.
2. At 5 px, capture the pointer and suppress the click. Keep the original slot at 28% opacity. Draw a 28 px high floating copy, up to 132 px wide, centered horizontally on the pointer. Retain the favicon alone below 64 px. The real lens stays in place even when dragging the active tab.
3. Use each neighbor’s midpoint to choose before or after. The left half of the lens means immediately before the active tab, the right half immediately after. Show a 2 × 28 px accent insertion line at y = 8. Keep the order unchanged until release.
4. Within 16 px of either visible edge of a scrollable group, scroll that group toward the edge while the pointer remains there. Target 240 logical px/s at 60 Hz. Recalculate the insertion slot as tabs pass underneath. Clamp the marker to the permitted pinned or regular range.
5. On release, move the original tab once. Keep the selected page and bring the moved tab into view. Dragging the active tab changes which neighbors flank the fixed lens. Ctrl+Tab immediately follows the new order.
6. Escape, capture loss, window blur or dropping outside the bar’s tolerance cancels the gesture and restores both scroll offsets. Allow 10 px above and 20 px below the bar. Do not trigger navigation, open the editor or detach a window on cancel.

### Tab context menu

Right-click a background tab, its favicon or the idle lens. Keep the current selection. While editing, retain the native text context menu. Use a rust-glass context_menu anchored below the target at y = 44, 216 px wide, clamped within the window. Use the suggestion material, radius 12, padding 5 and 33 px command rows. Show the favicon and truncated title above the actions. Escape or an outside click dismisses it. Arrow keys move focus and Enter applies a command to the original target.

| Action | Behavior |
|---|---|
| Pin tab / Unpin tab | Place the tab at the end of the pinned group or the start of the regular group. Preserve selection. Pinned tabs lead the logical order and may be reordered among themselves. Dragging across the boundary never changes pin state. Pinned tabs participate in normal overflow. |
| Mute tab / Unmute tab | Toggle only this tab’s audio. Keep mute state across navigation, movement and suspension. Apply it to the tab’s WebView2 instance on resume. The preview changes the visual state only. |
| Duplicate tab | Open an independent, awake, unpinned copy immediately after the source or after the pinned group. Copy the committed history and mute setting. Select the copy instantly. |
| Close tab | Close only the target, including a pinned tab. Keep the current page if closing a background tab. Use normal neighbor selection for the active tab. Reopening retains pin and mute state within the session. |

Use a 9 × 2 px neutral underline below the favicon for pinned tabs and an 11 px muted speaker at its lower edge for muted tabs. In the active lens, use the reserved leading inset and hide the marks during URL editing. Include state names in the tooltip, accessible name and Open tabs list. Never change the width of a tab to show these states.

## Motion

| Change | Timing and behavior |
|---|---|
| Switch tabs | 0 ms. Replace the domain, page and neighboring tabs in one frame. No lift, scale, spring, crossfade or smooth scrolling. A resumed tab may show load progress. |
| Group editor | Translate down 3 px and fade from 0 to 100% in 110 ms, easing out. Dismiss immediately on commit or cancellation. Show color selection immediately. |
| Create, rename or recolor | Fade in new header content over 140 ms from 4 px left. Existing header feedback goes from 65% to full opacity in 100 ms. Apply the new label, count and color on commit. |
| Collapse or expand | Commit visibility at once. Rotate the disclosure chevron 90° in 140 ms, easing out. Translate nearby surviving pills from their previous x positions over 140 ms. Newly revealed members fade in from 4 px left during the same interval. Skip translations of 180 px or more. Never animate the lens or page. |
| Group drop | Tint a hovered header over 90 ms. Update outline, marker and removal target immediately. Use the existing 140 ms drop and 120 ms neighbor motion on release. No automatic expansion on hover. |
| Whole-group pickup | After the 5 px threshold, lift the floating header 1 px and scale from 0.98 to 1 over 90 ms. Dim the source in place. Track the pointer and update the insertion marker without delay. |
| Whole-group drop | Commit once. Settle visible pills and headers from their previous x positions over 140 ms, easing out. Skip displacements of 180 px or more. Fade the moved header from 65% to full opacity over 100 ms. Cancel immediately without a return flight. |
| Close group and Undo | Remove the batch immediately. Settle nearby survivors over 140 ms. Reveal Undo over 120 ms with an opacity fade and 4 px upward movement. On restore, fade returning pills in from 4 px left over 140 ms. No page or lens transition. |
| Home clock | Render immediately. Replace the time on each local minute boundary in one frame, with no ticking colon, digit motion or layout shift. |
| Home favorites | Lift the icon 2 px over 130 ms on hover, easing out, and scale it to 97% while pressed. Everything else on Home stays still: numbers, graph, weather and Show more change in place, at once. |
| Reduced-motion Home | No lift and no scaling. |
| Reduced-motion groups | No rotation, scaling or displacement. Update membership, disclosure and layout immediately, with optional opacity feedback up to 60 ms. Do not delay keyboard input. |
| Preview delay | Wait 160 ms on favicon-only tabs and 300 ms on tabs with a visible title. Cancel the timer on departure. |
| Preview entry | Fade from 0 to 100% and move from 3 px above the final position over 120 ms, easing out. No scale or bounce. |
| Scan adjacent tabs | For 350 ms after leaving an open preview, wait only 55 ms on a new tab. Replace the thumbnail and caption together at the new anchor. Fade in over 65 ms without sliding across the bar. |
| Preview exit | On ordinary pointer or focus departure, fade out and rise 2 px over 85 ms, easing out. On explicit dismissal or conflicting interaction, hide in the same frame. |
| Reduced-motion previews | Keep dwell delays. Omit translation and use 45 ms opacity fades. Immediate dismissal stays instant. |
| Drag pickup | 90 ms. Move the floating copy up 1 px and scale from 0.98 to 1. Keep input live from the first frame. |
| Drag tracking | Follow the pointer directly, with no spring lag. Move the insertion line immediately. Edge scrolling continues only while needed. |
| Drop, pin or unpin | Commit order immediately. Settle the moved background pill from 1.025 scale and 55% opacity to normal over 140 ms, easing out. Nearby displaced pills translate to their new slots over 120 ms, easing out. Skip travel of 180 px or more. The centered lens stays fixed. |
| Cancel drag | Remove the copy and marker and restore the original appearance and scroll positions immediately. |
| Context menu | Open from 3 px above its final position and fade from 0 to 100% in 110 ms, easing out. Dismiss immediately on command, Escape or outside click. |
| Mute, duplicate and close | Update the mute mark or tab list immediately. No tab-switch motion, including when a duplicate becomes active. |
| Address focus | Expand symmetrically in 155 ms, critically damped. Show focus and selection immediately. Collapse in 130 ms. |
| Suggestions | Open from 4 px above final position in 135 ms with an 85 ms opacity fade. Close upward by 2 px over 95 ms. No bounce. |

Retarget address and suggestion transitions from the current state. Never queue transitions or delay input. Keep glyphs at native scale and stop rendering when settled. With reduced motion switch geometry immediately and limit fades to 60 ms.

## Home and new tabs

Home occupies the page viewport. The window stays at 44 px of chrome on Home, settings, library pages and ordinary sites. The active lens reads “New tab” on Home. Its editable address is empty. Alt+Home opens Home in the current tab. Back returns to the preceding page. Ctrl+T creates a separate Home tab.

Home is a single scrolling column of min(1096 px, 88% of the page), 36 px below the bar and 20 px above the end. Keep it free of branding, a greeting, a date, a second toolbar and a search field: the lens is the only place to search. Nothing divides it from the bar.

The base has two static elliptical gradients, each opaque at its center and sized to the farthest corner: the upper-left tint at (10%, 0%), transparent at 62%, and above it the lower tint at (48%, 95%), transparent at 58%. They stay in place while the page scrolls. Dusk uses #12100F, #211C18 and #30251F, Dark #0A0B10, #101623 and #1B1D28, the tinted themes the colors in their table. Light has the base #F7F9FB and only the lower tint, #E9EDF3 at (50%, 90%), transparent at 65%. Windows contrast themes show none of this.

| Surface on Home | Dark themes | Light, Sandstone, Sage |
|---|---|---|
| Report, recent cards, Edit | 62% lens, 38% bar | 70% lens, 30% bar |
| Metrics | 68% bar, 32% black | 75% resting tab, 25% bar |
| Shield, Show more, bars | #8BDBB3 | #28765B |

Secondary text right on the background is mixed with 10% of the primary ink in Sandstone and Sage, as it would have less than 4.5:1 on their lower tint. The focus outline is 55% accent and 45% ink.

| Region | Layout and behavior |
|---|---|
| Heading row | Favorites on the left, 20/26 px semibold. On the right the local time as HH:mm, 20/24 px with tabular digits, a hairline, the weather icon at 26 × 22 px and the temperature at 15/20 px. The icon takes the secondary text color. Without a usable reading only the time is there. |
| Favorites | First six bookmarks in order, aligned left. Wells of 62 px with 16 px corners, gaps of 2% of the width between 12 and 22 px, 12 px labels on one line. The kept icon of the site, or the first letter of the name. No site is contacted for one. |
| Privacy Report | One card with 18 px corners, 1 to 1.15. Left a shield, on how many sites something was blocked, and Show more. Right ads, tracker requests, and the estimated data saved with one bar per day, today last. “Last 30 days” switches to 7 and back, and is remembered. Show more opens the details in the same card. |
| Recently Visited | The three latest pages as cards with icon, title on up to two lines and host. A long host loses its start. View history opens the full list. |
| Edit | Opens Settings → New tab. It stays when all sections are hidden. |

Up to 820 px wide the column is 92% and the gaps shrink. Up to 660 px the report and the recent cards stack. Up to 485 px favorites are in three columns. The page never scrolls sideways. The keyboard shows the full name, host or day in a small label, as the mouse does.

### What the report counts

- A request counts once, when the block lists stop it. If EasyPrivacy has a rule for it, it is a tracker, else an ad. Hidden boxes and what the page engine’s own tracking protection stops do not count.
- A site is the one that is visited, without `www.`. It is kept only as a salted hash.
- Saved data is an estimate: the median `Content-Length`, so compressed, of the last 99 files of the same type that were loaded in this window. Only the first 100 files of each page are measured, as measuring slows down loading. With less than five of them there is no estimate, and the details say how many requests have one. Nothing is loaded to measure it.
- Kept are only daily totals and these hashes, for 30 local days. Days without data differ from days with zero. Clearing the history deletes whole days. Private windows neither count nor show the report.

Read the time on opening Home, on each minute and when the PC wakes up. Never announce it. Round temperatures and include the unit in the accessible description. Never present sample values as real ones. Do not fetch a private window’s location. The place is chosen in Settings → New tab, and Open-Meteo provides the forecast.

A private window keeps the clock and replaces favorites, the report and recent visits with a concise explanation of what is retained. Use a shield and “Private” in the lens, plus an accessible window name. Keep the same palette. The private page must never imply anonymity.

## Navigation and overlays

Click ••• beside the native caption buttons to open the browser menu. Clicking again dismisses it. Alt+F and a right-click on unused chrome also open the menu. Click + to insert a tab and focus its empty lens, exactly like Ctrl+T. Include Close tab and Open tabs in the menu so narrow windows and icon-only tabs remain fully operable by mouse. On sites, preserve the native page context menu and provide a Browser submenu. Right-clicking a tab opens tab actions instead. The preview also provides external Home and Settings buttons for hosts that intercept shortcuts.

Use a menu or floating panel aligned to the trailing edge of ••• (142 px right inset, reduced to 8 px below 600 px), y = 44, width 274 px, radius 12, 5 px padding. Rows are 33 px with 10 px side insets, 16 px icons and right-aligned 12 px shortcut hints. Constrain height to the viewport and scroll inside it. Inset context menus from the pointer and flip them at window edges. Escape closes one level and restores the invoking control. Arrow keys move among enabled commands, Enter invokes, and Tab stays inside modal sheets.

| Entry | Shortcut | Result |
|---|---|---|
| New window / private window | Ctrl+N / Ctrl+Shift+N | Separate native window with normal or private session. |
| Open tabs / reopen closed | Ctrl+Shift+A / Ctrl+Shift+T | Search by title or host across both sides. Reopen the last closed regular tab. |
| Bookmark page / bookmarks | Ctrl+D / Ctrl+Shift+O | Save the current page or manage saved pages. |
| History / downloads | Ctrl+H / Ctrl+J | Search visits or inspect transfer progress. |
| Find / find next / previous | Ctrl+F / F3 / Shift+F3 | Inline find panel, active match and total. Escape removes highlights. |
| Zoom | Ctrl+Plus / Minus / 0 | Increase, decrease or restore site zoom. Show the percentage temporarily. |
| Save / print | Ctrl+S / Ctrl+P | Native Save As or print preview. |
| Full screen | F11 | Hide chrome until the pointer reaches the top or keyboard focus returns. F11 restores the previous window state. |
| Page tools | Alt+F → Page tools | Reader, print, save and page-specific tools. The preview also contains permission and offline test cases. |
| Settings | Alt+F → Settings | Open the last settings section in the current tab. |
| Developer tools | F12 / Ctrl+Shift+I | Open the platform inspector when available. Keep it outside normal chrome. |

### Context menus and page actions

- The tab menu retains the four base actions and adds the applicable group commands above. Reopen closed tab remains in the main menu.
- Links offer open in new tab, new window or private window, plus copy address. Images offer open, copy and save. Selection offers copy, search and print. Editable text retains native undo, redo, cut, copy, paste and select all.
- The shield opens site information with the full origin, connection details, per-site permissions and site data controls. Display an insecure state in words when relevant. Never infer identity from a favicon.
- A requesting origin appears in a small permission panel below the lens. Show the exact capability and clear Block and Allow once actions. Dismissal leaves the capability ungranted. Remembered choices are edited under Permissions.
- Reader view uses a centered 660 px column, 18 px serif body, 1.7 line height and an Exit reader action. Preserve page position on exit. Only offer it for eligible articles in production.
- Print preview places the document beside destination, orientation, pages, scaling and copies. Cancel leaves the source unchanged. Downloads and saving require a real completion event before showing success.

## Setup

Opens instead of Home when the browser starts, until it was finished or skipped once. So a profile from before there was a setup gets it too. Tabs from last time open as well, with the setup in front. Not in private windows, and not when the browser was started with an address. Settings → General opens it again. Every answer is kept at once, through the same settings as the settings page.

The steps are Welcome, bookmarks and passwords from other browsers, theme, search and blocking, new tab page, and startup with the default browser. One column of min(680 px, 88%), with the buttons in the same place in every step.

The wave of the app icon is the progress: it surfs from the left edge to the right one, and the tide rises from 9% to 20% of the height. The water has three layers in the colors of the icon, and colors of its own in each tinted theme. Windows contrast themes show no water.

| Change | Timing and behavior |
|---|---|
| Opening | The water rises and the wave surfs in over 1.9 s, the words follow. The buttons work from the start. |
| Next or Back | The old step leaves in 200 ms, the parts of the new one come in over 620 ms, 70 ms apart, from where the wave goes. Input is never delayed. |
| Theme | The new one spreads as a circle from its tile in 750 ms. |
| Finish | A wave covers the page and leaves the color of Home, in 1.3 s. Skip setup goes to Home at once. |
| Reduced motion | None of this. Steps, theme and water change at once and the water stands still. |

## Library and settings

Render internal pages as full viewport destinations. Use a scroll_area with a navigation_list and a detail panel. Maximum overall width 900 px, horizontal padding 4%, top padding 30 px, navigation width 167 px and gap 16–42 px. Below 670 px, replace the left column with wrapping text navigation above content. This navigation is local to internal pages.

Use 23 px semibold page titles on 30 px lines, 13 px semibold group headings and 12 px supporting text. List search is a 33 px text_field with 8 px corners. Settings groups have a 12 px radius, 13 px side padding, 49 px minimum rows and fine separators. Use a 34 × 19 switch or a native menu button. Selected navigation gets a 3 × 14 accent mark, medium text and a quiet filled surface. Use immediate apply for reversible preferences. Destructive changes require explicit confirmation or an undo action.

| Destination | Primary actions | Edge states |
|---|---|---|
| Open tabs | Search, switch, close, reopen. Keep logical order. | Show suspended state as secondary text here only. Offer a keyboard route to tabs hidden at narrow widths. |
| Bookmarks | Add, edit name and URL, search, reorder, organize in folders, remove. First six populate Home. | De-duplicate exact URLs. Empty list explains Ctrl+D. Provide import and export from the page menu. |
| History | Group by date, search, open, remove an entry, clear a chosen time range. | Distinguish no visits from no matches. Clearing updates Home and autocomplete. |
| Downloads | Show file, source, transfer progress, remaining size and status. Pause, resume, cancel, retry or open folder. | Removing an entry leaves the file on disk. Keep blocked files distinct from failed transfers. Closing the window or its last tab while a transfer runs or is paused asks first, with Keep open preselected. |
| Passwords and autofill | Search saved logins, inspect or remove records, manage saving and addresses. | Mask secrets. Require a native identity prompt before reveal or copy. No secret values in previews or logs. |
| Extensions | Add from the Chrome Web Store, Edge Add-ons, a file or a folder. Enable, disable, inspect permissions and site access, remove. Update automatically. | Explain unsupported or disabled items. An update that wants more permissions waits for an answer. One button in the bar lists all extensions; single extensions get no icon there. |
| Private browsing | Use independent temporary history, tabs and site data. | Clear temporary state on closing the last private window. Explain that downloaded files and deliberately saved bookmarks remain. |

### Settings sections

| Section | Contents |
|---|---|
| General | New tab or restore session on launch, default browser link, download folder, ask where to save, import browser data and links to password and extension managers. |
| Appearance | System, light, dark, Dusk, Evergreen, Atlantic, Burgundy, Sandstone or Sage theme, reduced transparency and default zoom. Keep tab switching instant under every preference. |
| New tab | Show favorites, the privacy report and recent visits independently, change bookmark order, choose the place of the weather and preview Home. |
| Search | Default engine, history suggestions and explicit opt-in for remote suggestions. Keep local history separate from network suggestions. |
| Privacy | Cookie policy, pop-ups, private window and clear browsing data. Separate history, cache, cookies and saved credentials. Explain sign-out before deleting site data. |
| Permissions | Defaults and per-origin exceptions for camera, microphone, location, notifications, clipboard and automatic downloads. Reset a site to defaults. |
| Performance | Tab suspension toggle and delay, site exclusions, and memory use. Preserve active media, unsaved forms and transfers. |
| Accessibility | Text scale, contrast, reduced motion, keyboard navigation and captions. Respect Windows preferences. |
| About | Installed version, update status, a button that looks for an update and restarts into it, licenses, help and shortcuts. Only show successful updates after confirmation from the updater. |

### Recovery and exceptional states

Use a centered error panel in the page viewport. Keep the original URL editable. Provide a plain-language title, the affected host, a short reason and one clear next action. Offline and DNS failures offer Retry. A crashed tab offers Reload. A certificate failure offers Back and technical details. Never automatically bypass a certificate warning. After an interrupted session, offer Restore tabs or Start fresh and exclude private windows. A blocked pop-up can be reviewed from site information.

Use sheets for save-login prompts, bookmark editing and clear-data choices. Use modal confirmation for actions that could lose work. Focus Cancel initially for destructive actions. Keep a single active overlay. Native file pickers, system authentication, snap layouts and caption controls remain owned by Windows.

## Preview coverage and review checks

The interactive design demonstrates the unified bar, Home, library, settings, tab overview, private-session layout, find, reader, print and example error and permission states. It uses local fixtures. It does not browse the web, install extensions, authenticate, print, change system preferences or write downloads. The sample reader can show the typography article when the source has no article body. Native commands and advanced management flows described above are implementation requirements, not claims about the preview.

- Check all themes at 100%, 125% and 150% scaling with 1, 5, 12 and 24 tabs. Include widths 480, 736, 1,024 and 1,440. Confirm that chrome stays 44 px tall, the lens stays centered and neither caption nor navigation is covered.
- Scroll each side separately, switch at both ends, close an off-center tab, open Ctrl+L and cancel. Confirm no tab animation, page movement or lost scroll position on cancel.
- Reorder within and across both groups. Drag the active lens, cancel with Escape, and hold at an overflow edge. Check pinned boundaries, mute and unmute, duplicate a pinned tab, close an inactive tab and repeat with reduced motion. Verify 0 ms selection in every case.
- Hover labeled and favicon-only tabs on both sides. Check rapid scanning, clipped edge tabs, long titles, private pages and suspended tabs. Verify that right-click, drag, scrolling and Esc dismiss the preview without activating the target or shifting the page.
- Create, rename, recolor, collapse and expand a group. Test one member, multiple groups, a group spanning the lens, a collapsed active group and overflow. Drag tabs into expanded and collapsed groups, between groups and out again. Test Esc, pinning, closing the last member, ungrouping and keyboard traversal. Confirm the page starts at y = 44 throughout.
- Check keyboard-only access, text scaling, high contrast, opaque mode, touchpad scrolling and hover targets at each tab density.
- Test empty histories, duplicate bookmarks, long hosts, a failed download, denied permissions, interrupted restore and private-window exit. Inspect suggestions over both light and dark WebView2 content.
