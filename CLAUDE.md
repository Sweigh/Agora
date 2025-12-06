- always publish new builds to "C:\Users\user\projects\New folder\Agora\publish"
- Document the known bug so we can avoid replicating it in the future.

## UI Architecture

**Active Development: `Agora.UI.Blazor`** (WPF + Blazor WebView2)
- This is the current UI implementation being actively developed
- Uses WPF window hosting Blazor components via WebView2
- All new features and bug fixes go here

**Legacy: `Agora.UI` (Avalonia)**
- No longer being developed
- Remaining functionality is being migrated to the Blazor UI
- Keep as reference until migration is complete

## Fixed Issues

### API Rate Limit Lockup (Fixed)
**Issue:** The app would lock up when running continuous searches that hit the API rate limit, requiring forceful process termination and restart.

**Root Causes:**
1. **Blocking .Result call:** `MainCommand.OpenSearchTask()` used `.Result` on async operations, causing thread blocking
2. **Thread.Sleep in UI context:** `PoeApiService.ApplyCooldown()` used `Thread.Sleep()`, freezing the UI
3. **No cancellation support:** Rate limiter didn't support cancellation tokens, preventing request abort
4. **Race conditions:** Multiple concurrent requests could overwhelm the rate limiter

**Fix Applied:**
1. **Async/Await Pattern:** Replaced `.Result` with proper `await` in `MainCommand.OpenSearchTask()`
2. **Cancellation Support:** Added `CancellationToken` parameter throughout the request pipeline:
   - `RateLimiterService.ReserveRequestSlotAsync()` now accepts cancellation token
   - `NetService.SendHTTP()` propagates cancellation token
   - All `Task.Delay()` calls use cancellation tokens
3. **Request Serialization:** Added `_requestQueueSemaphore` to serialize requests and prevent race conditions
4. **Global Cancellation:** Emergency stop now cancels all pending requests via `_globalCancellationSource`
5. **Async Cooldown:** Replaced `Thread.Sleep()` with `await Task.Delay()` in `PoeApiService`

**Prevention:**
- Always use async/await properly, never `.Result` or `.Wait()`
- Always support cancellation tokens in async operations
- Never use `Thread.Sleep()` in UI applications
- Serialize concurrent API requests to prevent overwhelming rate limits

### JSON Serialization Error for Specific Items (Fixed)
**Issue:** App crashes with "JSON serialization error" when searching for certain items like "Sorrow Pace Vaal Greaves". Error shows problem with `System.Collections.Generic.List<System.Int32>` at line 32 in serialization process.

**Root Causes:**
1. **Missing Array Type Registration:** Source generator didn't have explicit registrations for `Stats[]` and `StatsFilters[]` array types
2. **Empty Array Initialization:** Using C# 12 collection expression `Stats[] stats = []` wasn't properly handled by source generator
3. **Null Elements in Arrays:** When filter lookup failed, null elements were left in arrays causing serialization issues

**Fix Applied:**
1. **Array Type Registration:** Added explicit `[JsonSerializable(typeof(Stats[]))]` and `[JsonSerializable(typeof(StatsFilters[]))]` to SourceGenerationContext
2. **Proper Array Initialization:** Replaced `Stats[] stats = []` with `Array.Empty<Stats>()` for better type inference
3. **Null-Safe Filter Processing:** Refactored to collect only valid filters in a List first, then create array from valid elements only

**Prevention:**
- Always register array types explicitly in source generation contexts
- Use `Array.Empty<T>()` instead of collection expressions for empty arrays when using source generation
- Process and validate collection elements before creating arrays for serialization

### PoE1 Item Search 400 Bad Request (Fixed)
**Issue:** Searching ANY PoE1 item with CTRL+D gets a 400 Bad Request error from the trade API if any mod can't be found in the filter database.

**Root Cause:** Two issues:
1. In `JsonData.cs` (PoE1), the code created a fixed-size `StatsFilters[]` array upfront, then created objects BEFORE checking validity
2. Game detection wasn't fully working - `Json.GetSerialized()` used `Config.Options.GameVersion` instead of the runtime `Strings.GetIsPoe2()` flag, so even when PoE1 was detected, PoE2 JSON was generated

**Fix Applied:**
1. Refactored `JsonData.cs` to use the same `List<StatsFilters>` pattern as `JsonDataTwo.cs` (PoE2)
2. Fixed `Json.cs` to use `Strings.GetIsPoe2()` for runtime game detection instead of config value
3. Fixed `HotKeyService.cs` to update `Config.Options.GameVersion` in memory when game switches (so other code paths work)

**Prevention:**
- When building arrays for API requests, always collect valid items in a List first, then convert to array
- Use `Strings.GetIsPoe2()` for runtime game detection, `Config.Options.GameVersion` for saved user preference
- When game auto-switching occurs, update both `Strings.IsPoe2` AND `Config.Options.GameVersion` in memory

### UI Thread Deadlock on Rapid Hotkey Presses (Fixed)
**Issue:** Rapid CTRL+D lookups caused complete UI freeze - can't close window, can't right-click taskbar, requires killing process. No errors in event viewer.

**Root Cause:** Cross-thread deadlock when UI thread blocks waiting for background tasks:
- UI thread blocked (e.g., `.Wait()`, `.Result`, `.GetAwaiter().GetResult()`) waiting for background tasks
- Background tasks blocked on `SynchronizationContext.Send()` waiting for UI thread
- Circular wait = deadlock

**Deadlock Chain:**
1. User presses CTRL+D → hotkey handler runs on UI thread
2. Task cancellation waits for previous tasks → UI THREAD BLOCKS
3. Background task (from previous lookup) tries to update QuickList/DetailList
4. `AsyncObservableCollection.InsertItem()` calls `SynchronizationContext.Send()` → BACKGROUND BLOCKS
5. DEADLOCK: UI waits for background, background waits for UI

**Fix Applied:**
1. **TaskManager:** Added `CancelPreviousTasksFireAndForget()` method that cancels but doesn't wait
2. **GetItemInfoFeature:** Uses fire-and-forget cancellation - UI thread never blocks
3. **AsyncObservableCollection:** Keeps `SynchronizationContext.Send()` for collection integrity (safe because UI thread no longer blocks)
4. **NavigationService:** Changed `Dispatcher.Invoke()` to `InvokeAsync().Result` (cooperates better with dispatcher)

**Important:** Do NOT change `AsyncObservableCollection` to use `Post()` instead of `Send()` - this causes race conditions and crashes because collection operations become non-blocking and can interleave.

**Prevention:**
- NEVER block UI thread waiting for background tasks (no `.Wait()`, `.Result`, `.GetAwaiter().GetResult()`)
- Use fire-and-forget pattern when cancelling tasks from UI thread
- Keep `SynchronizationContext.Send()` in AsyncObservableCollection for proper ordering
- `Dispatcher.Invoke()` is safe from background threads as long as UI thread isn't blocked

### BlazorWebView Content Scaling NOT Supported (Limitation Documented)
**Issue:** ALL UI content scaling approaches completely break window interactivity - can't click buttons, drag window, or interact with any UI elements.

**Approaches Tested (ALL FAILED):**
1. **WebView2.ZoomFactor** - Breaks hit-testing. Clicks go to wrong coordinates (mouse position not transformed with visuals)
2. **WPF LayoutTransform on BlazorWebView** - Completely breaks WebView2's internal input routing. Nothing is clickable.
3. **CSS `transform: scale()` with size compensation** - The `#app { overflow: hidden }` clips the clickable area to the pre-transform DOM size. At scale 2.0, only 50% of the window (460x600 pixels) is interactive even though it visually appears full size.

**Root Cause Analysis:**
- WebView2.ZoomFactor: Doesn't adjust mouse coordinate translation between WPF and WebView2
- LayoutTransform: Disrupts the input pipeline between WPF input events and WebView2's internal handling
- CSS Transform: The `overflow: hidden` creates a clipping region that is NOT transformed by CSS transforms. The clipping region stays at the original DOM element size, while only the visual rendering is scaled.

**Current Solution:**
Only resize the window - do NOT attempt any content scaling:
```csharp
// In MainWindow.xaml.cs
public void SetUIScale(double scale)
{
    scale = Math.Clamp(scale, 0.5, 2.0);
    Dispatcher.BeginInvoke(() =>
    {
        // Only resize window - do NOT attempt to scale content
        Width = 460 * scale;
        Height = 600 * scale;
    });
}
```
Content stays at native size. The scale setting effectively becomes a window size setting.

**Key Files:**
- `MainWindow.xaml.cs` - `SetUIScale()` only resizes window
- `wwwroot/index.html` - `setUIScale` JS function is intentionally empty with comments explaining why

**Prevention:**
- NEVER use `WebView2.ZoomFactor` for UI scaling
- NEVER use WPF `LayoutTransform` or `RenderTransform` on BlazorWebView
- NEVER use CSS transform for scaling when parent has `overflow: hidden`
- Content scaling in BlazorWebView is fundamentally broken - only window resizing works
- Future investigation: CSS `zoom` property or root font-size scaling might work but untested

### Pinned Popup Window Positioning (Fixed)
**Issue:** Pinned item detail popups appeared at wrong positions:
1. First pin after moving Agora window used STALE coordinates (previous window location)
2. Popup position offset grew proportionally with distance from screen origin (0,0)

**Root Causes:**
1. **Stale JavaScript Coordinates:** WebView2 caches `window.screenX/screenY` values. They don't update immediately when the WPF window moves. First JS call after moving reads stale values.
2. **DPI Scaling Mismatch:** WPF's `PointToScreen()` returns DEVICE PIXELS, but `Window.Left/Top` expects LOGICAL PIXELS (DIUs). At 150% DPI, device pixels = logical × 1.5. Without conversion, position error grows with distance from (0,0).

**Fix Applied:**
1. **ScreenPositionService:** Created new service (`Services/ScreenPositionService.cs`) that:
   - Uses WPF's `PointToScreen()` instead of JavaScript (always fresh coordinates)
   - Converts device pixels → logical pixels via `PresentationSource.CompositionTarget.TransformFromDevice`
2. **Service Registration:** Registered in `App.xaml.cs`, initialized in `MainWindow.xaml.cs`
3. **ItemPopupService:** Uses `ScreenPositionService.GetScreenPosition()` when pinning popups

**Key Files:**
- `Services/ScreenPositionService.cs` - Core coordinate conversion with DPI handling
- `Services/ItemPopupService.cs` - Uses ScreenPositionService in `PinPopup()`
- `MainWindow.xaml.cs` - Initializes ScreenPositionService with MainWindow reference

**Prevention:**
- NEVER use JavaScript's `window.screenX/screenY` for positioning WPF windows (WebView2 caches these)
- NEVER assign `PointToScreen()` results directly to `Window.Left/Top` without DPI conversion
- Always use `TransformFromDevice` when converting screen coordinates to WPF logical coordinates
- See detailed comments in `ScreenPositionService.cs` for full explanation

### Focus Stealing on Hotkey Lookups (Fixed)
**Issue:** Performing CTRL+D item lookups caused the Agora UI to steal focus from the game client, requiring the user to click back into the game before performing subsequent lookups.

**Root Cause:** Multiple places in the code activated windows when showing them:
1. `MainWindow.ShowAndActivate()` called `Activate()` after `Show()`
2. `BlazorNavigationService.ShowMainView()` used `ShowAndActivate()`
3. WPF's default behavior activates windows on `Show()` unless `ShowActivated="False"` is set

**Fix Applied:**
1. **XAML ShowActivated="False":** Added to all overlay windows:
   - `MainWindow.xaml`
   - `ItemHoverWindow.xaml`
   - `ItemPopupWindow.xaml`
2. **ShowWithoutFocus() Method:** Added to `MainWindow.xaml.cs` using Win32 API:
   ```csharp
   [DllImport("user32.dll")]
   private static extern bool SetWindowPos(IntPtr hWnd, IntPtr hWndInsertAfter, int X, int Y, int cx, int cy, uint uFlags);

   public void ShowWithoutFocus()
   {
       Show();
       Topmost = true;
       var hwnd = new WindowInteropHelper(this).Handle;
       SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
   }
   ```
3. **BlazorNavigationService:** Changed `ShowMainView()` to use `ShowWithoutFocus()` instead of `ShowAndActivate()`
4. **Duplicate Show() Fix:** Removed redundant `pinnedWindow.Show()` call in `ItemPopupService.PinPopup()`

**Key Files:**
- `MainWindow.xaml` - `ShowActivated="False"`
- `MainWindow.xaml.cs` - `ShowWithoutFocus()` method with Win32 API
- `ItemHoverWindow.xaml` - `ShowActivated="False"`
- `ItemPopupWindow.xaml` - `ShowActivated="False"`
- `Services/BlazorNavigationService.cs` - Uses `ShowWithoutFocus()` in `ShowMainView()`
- `Services/ItemPopupService.cs` - Fixed duplicate Show() call

**Prevention:**
- Always use `ShowActivated="False"` on overlay windows that shouldn't steal focus
- Use `ShowWithoutFocus()` for hotkey-triggered window displays
- Reserve `ShowAndActivate()` for user-initiated actions (like clicking a button to open a window)
- Never call `Activate()` on windows shown via hotkeys

### Map/Waystone Trade Search 400 Bad Request (Fixed)
**Issue:** Pressing CTRL+D on a map or waystone resulted in a 400 Bad Request error from the trade API. Additionally, some waystone mods (like "Players are periodically Cursed with Temporal Chains") weren't displayed at all.

**Root Cause (Multiple Issues):**
1. **Exception handling bug:** In `ResultViewModel.cs`, the code checked `ex.InnerException is HttpRequestException` but not `ex is HttpRequestException` directly. When the 400 error was thrown directly by NetService, it wasn't caught properly.
2. **Some mods not in filter database:** GGG's trade API filter database (`FiltersTwo.json`) doesn't include all waystone mods. These mods were silently dropped instead of being displayed.

**Fix Applied:**
1. **HttpRequestException handling (ResultViewModel.cs):** Added `ex is HttpRequestException ||` to catch blocks in `FetchWithApiAsync` (line 198) and `RunPriceTask` (line 355).
2. **Display unfetched mods (FormViewModel.cs):** Changed `GetModsFromData()` to create display-only `ModLineViewModel` entries for mods not found in the filter database, instead of skipping them.
3. **New constructor (ModLineViewModel.cs):** Added constructor for unfetched mods that displays the mod text but marks it as non-searchable (`AffixCanBeEnabled = false`).
4. **Guard clause (FormViewModel.cs):** Updated `ApplyModSelection()` to skip unfetched mods early (they have empty `Affix` collection).

**Key Changes:**
```csharp
// FormViewModel.cs - Don't skip unfetched mods, display them instead
ModLineViewModel mod;
if (!modFilter.IsFetched)
{
    // Mod not in trade API database - create a display-only entry
    mod = new ModLineViewModel(_dm, item, affix.ParsedData, affix, modDesc);
}
else
{
    mod = new ModLineViewModel(_dm, item, modFilter, affix, modDesc, _showMinMax);
}

// ModLineViewModel.cs - New constructor for unfetched mods
internal ModLineViewModel(DataManagerService dm, ItemData item, string modText,
    AffixFlag affix, ModDescription modDesc)
{
    // Display mod but mark as non-searchable
    AffixEnable = false;
    AffixCanBeEnabled = false;
    ModTooltip = modText + "\n\n(Not searchable - mod not in trade API database)";
    // ...
}
```

**Key Files:**
- `ViewModels/Main/Result/ResultViewModel.cs` - Fixed HttpRequestException handling
- `ViewModels/Main/Form/FormViewModel.cs` - Display unfetched mods, guard in `ApplyModSelection()`
- `ViewModels/Main/ModLineViewModel.cs` - New constructor for unfetched mods

**Behavior:**
- Mods in filter database: Displayed and searchable (checkbox enabled)
- Mods NOT in filter database: Displayed with tooltip "(Not searchable - mod not in trade API database)", checkbox disabled
- Dangerous mod highlighting only works for mods in filter database (enhancement for text-based matching could be added later)

**Prevention:**
- Never skip mods just because they're not in filter database - display them as non-searchable
- Always check both `ex is HttpRequestException` and `ex.InnerException is HttpRequestException`
- The filter database is incomplete - don't assume all mods will be found

### Waystone "Unscalable Value" Mod Matching (Fixed)
**Issue:** Waystone mods like "Players are periodically Cursed with Temporal Chains" weren't matching the filter database even though they existed, causing them to show as non-searchable.

**Root Cause:** The clipboard text includes a suffix like `— Unscalable Value` (with em-dash U+2014) but the `ParseUnscalableValue` method in ItemModifier.cs was looking for the wrong character - `'�'` (U+FFFD replacement character) instead of `'—'` (U+2014 em-dash).

Example:
- Clipboard: `Players are periodically Cursed with Temporal Chains — Unscalable Value`
- Database: `Players are periodically Cursed with Temporal Chains`
- The suffix wasn't being stripped, so the regex match failed.

**Fix Applied:**
Changed the separator character in `ItemModifier.ParseUnscalableValue()` from `'�'` to `'—'`:
```csharp
// Before (broken):
int separatorIndex = data.IndexOf('�');

// After (fixed):
int separatorIndex = data.IndexOf('—');
```

**Key File:**
- `Models/Parser/ItemModifier.cs` - Fixed `ParseUnscalableValue()` method (line 164)

**Prevention:**
- When dealing with special characters from game clipboard text, verify the actual Unicode codepoint
- Em-dash (—) is U+2014, not to be confused with hyphen (-) U+002D or replacement character (�) U+FFFD
- Debug logging in ModFilter.cs helps identify text mismatches: `[ModFilter] Input: '...'`

### Borderless Window Resize Grip Not Working (Fixed)
**Issue:** The 10px resize grip areas around the window edges weren't receiving mouse events, making it impossible to resize the window by dragging edges/corners.

**Root Cause:** Two issues combined:
1. **BlazorWebView captures all mouse events:** The WebView2 control fills the entire window and consumes all mouse input within its bounds, preventing WM_NCHITTEST from receiving resize drag events.
2. **Transparent pixels don't receive mouse events:** With `AllowsTransparency="True"`, fully transparent areas in WPF don't receive any mouse events - they pass through to windows below.

**Fix Applied:**
1. **Margin on Border:** Added `Margin="10"` to the Border element to create a gap between the content and the window edge
2. **Near-invisible Grid background:** Added `Background="#01000000"` (1/255 opacity black) to the Grid so the margin area receives mouse events
3. **WM_NCHITTEST hook:** Already implemented to return proper hit-test codes (HTLEFT, HTRIGHT, HTTOP, HTBOTTOM, and corners)

```xml
<!-- MainWindow.xaml -->
<Grid Background="#01000000">
    <Border Background="#0c0c0c" CornerRadius="8" BorderBrush="#3a3a3a" BorderThickness="1" Margin="10">
        <blazor:BlazorWebView ... />
    </Border>
</Grid>
```

**Key Files:**
- `MainWindow.xaml` - Grid background and Border margin
- `MainWindow.xaml.cs` - WM_NCHITTEST hook with GetHitTestResult()

**Prevention:**
- When creating borderless transparent windows with resize support, always add a near-invisible background to receive mouse events
- `#01000000` (1% opacity) is visually invisible but enables hit testing
- The resize grip area must be OUTSIDE the WebView2 control bounds (hence the margin on Border, not padding inside)
- NEVER use `Background="Transparent"` or no background on the container if you need mouse events

## Known Limitations

### PoE1 and PoE2 Now Use Same Dat Extension
Both PoE1 and PoE2 now use `.datc64` extension (as of PoE1 3.25+). The `GameStrings.GetDatExtension()` method was updated to return `.datc64` for both games.